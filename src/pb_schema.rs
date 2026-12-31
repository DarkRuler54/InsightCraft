//! Structural subset of TMSL and TMDL. No partitions, connection strings,
//! security roles, M scripts, hidden data caches or external models are read.
//! https://learn.microsoft.com/analysis-services/tmdl/tmdl-overview
//! https://learn.microsoft.com/analysis-services/tmsl/relationships-object-tmsl
use super::*;
use crate::model::Link;
use serde_json::json;
use std::collections::HashSet;

fn values(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn expression(v: &Value) -> Option<String> {
    if let Some(text) = label(v) {
        return Some(text.into());
    }
    let mut out = String::new();
    for line in values(v) {
        let line = line.as_str()?;
        if line.len() + out.len() + 1 > 4096 {
            return None;
        }
        out.push_str(line);
        out.push('\n');
    }
    (!out.trim().is_empty()).then_some(out)
}

fn relation(v: &Value, book: &Book) -> Option<Link> {
    // TMSL "from" is normally the many end. InsightCraft propagates a
    // dimension filter from the one end to the foreign key in the fact table.
    if !matches!(v["type"].as_str(), None | Some("singleColumn"))
        || !matches!(v["fromCardinality"].as_str(), None | Some("many"))
        || !matches!(v["toCardinality"].as_str(), None | Some("one" | "many"))
        || !matches!(
            v["crossFilteringBehavior"].as_str(),
            None | Some("oneDirection" | "bothDirections")
        )
    {
        return None;
    }
    let lookup = |t: &str, c: &str| {
        let i = book.tables.iter().position(|table| table.name == t)?;
        let j = book.tables[i].columns.iter().position(|col| col == c)?;
        Some((i, j))
    };
    let (to, foreign) = lookup(label(&v["fromTable"])?, label(&v["fromColumn"])?)?;
    let (from, key) = lookup(label(&v["toTable"])?, label(&v["toColumn"])?)?;
    let l = Link {
        from,
        key,
        to,
        foreign,
        inactive: v["isActive"] == false,
        both: v["crossFilteringBehavior"] == "bothDirections",
        many: v["toCardinality"] == "many",
    };
    (from != to && !book.links.iter().any(|known| known.same_columns(&l))).then_some(l)
}

pub(super) fn from_json(data: &Value, book: &mut Book, layout: &mut Layout) -> Result<()> {
    let model = data.get("model").unwrap_or(data);
    let tables = values(&model["tables"]);
    let relationships = values(&model["relationships"]);
    if tables.len() > 256 || relationships.len() > 2048 {
        return Err(limit().into());
    }
    let mut pending = Vec::new();
    let mut names = HashSet::new();
    for t in tables {
        let Some(name) = label(&t["name"]) else {
            continue;
        };
        if name.starts_with("LocalDateTable_")
            || name.starts_with("DateTableTemplate_")
            || t.get("calculationGroup").is_some()
        {
            continue;
        }
        if !names.insert(name.to_lowercase()) {
            return Err(invalid().into());
        }
        let mut columns = Vec::new();
        let mut seen = HashSet::new();
        for col in values(&t["columns"]) {
            if !matches!(col["type"].as_str(), None | Some("data"))
                || col.get("expression").is_some()
            {
                continue;
            }
            if let Some(name) = label(&col["name"]) {
                if seen.insert(name.to_lowercase()) {
                    columns.push(name.into());
                }
            }
            if columns.len() > 512 {
                return Err(limit().into());
            }
        }
        let measures = values(&t["measures"]);
        if columns.is_empty() {
            layout.skipped_measures += measures.len();
            continue;
        }
        let table = book.tables.len();
        book.tables.push(Arc::new(Table {
            name: name.to_string(),
            columns,
            rows: Vec::new(),
        }));
        for m in measures {
            let item = label(&m["name"]).zip(expression(&m["expression"]));
            if let Some((name, expr)) = item.filter(|_| pending.len() < 256) {
                pending.push((table, name, expr));
            } else {
                layout.skipped_measures += 1;
            }
        }
    }
    for r in relationships {
        if let Some(l) = relation(r, book) {
            book.links.push(l);
        } else {
            layout.skipped_links += 1;
        }
    }
    // Only the application's validated, local expression subset is accepted.
    // Retry earlier dependent measures after later definitions become known.
    for _ in 0..8 {
        let before = pending.len();
        pending.retain(|(table, name, expr)| book.set_measure(*table, name, expr).is_err());
        if pending.is_empty() || pending.len() == before {
            break;
        }
    }
    layout.skipped_measures += pending.len();
    layout.model = !book.tables.is_empty();
    Ok(())
}

fn tmdl(path: &Path, layout: &mut Layout) -> Result<String> {
    let meta = check_entry(path)?.ok_or(invalid())?;
    if !meta.is_file() || meta.len() > 2 << 20 {
        return Err(limit().into());
    }
    let mut data = String::new();
    fs::File::open(path)
        .map_err(|_| invalid())?
        .take((2 << 20) + 1)
        .read_to_string(&mut data)
        .map_err(|_| invalid())?;
    layout.bytes += data.len();
    layout.files += 1;
    if data.len() > 2 << 20 || layout.bytes > 32 << 20 || layout.files > 4096 {
        return Err(limit().into());
    }
    Ok(data)
}

// A quoted identifier may contain dots, whitespace or doubled apostrophes.
fn identifier(text: &str) -> Option<(String, &str)> {
    let text = text.trim_start();
    if let Some(mut tail) = text.strip_prefix('\'') {
        let mut name = String::new();
        loop {
            let (part, rest) = tail.split_once('\'')?;
            name.push_str(part);
            if let Some(next) = rest.strip_prefix('\'') {
                name.push('\'');
                tail = next;
            } else {
                return (!name.is_empty()).then_some((name, rest.trim_start()));
            }
        }
    }
    let n = text
        .find(|c: char| c.is_whitespace() || c == '.' || c == '=')
        .unwrap_or(text.len());
    (n > 0).then(|| (text[..n].to_string(), text[n..].trim_start()))
}
fn indentation(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn table_def(text: &str) -> Option<Value> {
    let mut lines = text.trim_start_matches('\u{feff}').lines().peekable();
    let header = lines.find_map(|s| s.strip_prefix("table "))?;
    let (name, rest) = identifier(header)?;
    if !rest.is_empty() {
        return None;
    }
    let mut columns = Vec::new();
    let mut measures = Vec::new();
    let mut child = None;
    while let Some(line) = lines.next() {
        let item = line.trim();
        if item.is_empty() || item.starts_with("//") {
            continue;
        }
        let depth = indentation(line);
        if depth == 0 {
            break;
        }
        if depth != *child.get_or_insert(depth) {
            continue;
        }
        if let Some(raw) = item.strip_prefix("column ") {
            if let Some((col, "")) = identifier(raw) {
                columns.push(json!({"name":col}));
            }
        } else if let Some(raw) = item.strip_prefix("measure ") {
            let Some((metric, tail)) = identifier(raw) else {
                continue;
            };
            let Some(first) = tail.strip_prefix('=') else {
                continue;
            };
            let mut formula = first.trim().to_owned();
            let mut depth_formula = None;
            // A multi-line expression is indented an extra level relative to
            // formatString/lineageTag. Stop at metadata, never append it.
            while let Some(next) = lines.peek() {
                let v = next.trim();
                if v.is_empty() {
                    lines.next();
                    continue;
                }
                let n = indentation(next);
                if n <= depth
                    || v.starts_with("annotation ")
                    || v.starts_with("isHidden")
                    || v.split_once(':')
                        .is_some_and(|(key, _)| key.chars().all(char::is_alphanumeric))
                    || n < *depth_formula.get_or_insert(n)
                {
                    break;
                }
                if formula.len() > 4096 {
                    break;
                }
                if v != "\u{60}\u{60}\u{60}" {
                    formula.push('\n');
                    formula.push_str(v);
                }
                lines.next();
            }
            measures.push(json!({"name":metric,"expression":formula.trim()}));
        }
        if columns.len() > 512 || measures.len() > 512 {
            return None;
        }
    }
    Some(json!({"name":name,"columns":columns,"measures":measures}))
}

fn link_defs(text: &str) -> Vec<Value> {
    let mut result = Vec::new();
    let mut current = Value::Null;
    for line in text.trim_start_matches('\u{feff}').lines() {
        if line.starts_with("relationship ") {
            if current.is_object() {
                result.push(current);
            }
            current = json!({});
            continue;
        }
        if !current.is_object() {
            continue;
        }
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key {
            "fromColumn" | "toColumn" => {
                let Some((table, tail)) = identifier(value) else {
                    continue;
                };
                let Some((col, "")) = tail.strip_prefix('.').and_then(identifier) else {
                    continue;
                };
                current[if key == "fromColumn" {
                    "fromTable"
                } else {
                    "toTable"
                }] = Value::String(table);
                current[key] = Value::String(col);
            }
            "isActive" => current[key] = Value::Bool(value.eq_ignore_ascii_case("true")),
            "fromCardinality" | "toCardinality" | "crossFilteringBehavior" => {
                current[key] = Value::String(value.into())
            }
            _ => {}
        }
        if result.len() > 2048 {
            break;
        }
    }
    if current.is_object() {
        result.push(current);
    }
    result
}

pub(super) fn from_project(
    shortcut: &Path,
    root: &Path,
    book: &mut Book,
    layout: &mut Layout,
) -> Result<()> {
    let base = shortcut.parent().ok_or(unsafe_path())?;
    let report = if root
        .file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case("definition"))
    {
        root.parent().ok_or(unsafe_path())?
    } else {
        root
    };
    let pointer = report.join("definition.pbir");
    if check_entry(&pointer)?.is_none() {
        return Ok(());
    }
    let descriptor = layout.json(&pointer)?;
    let Some(relative) = descriptor
        .pointer("/datasetReference/byPath/path")
        .and_then(label)
    else {
        return Ok(()); // byConnection is never followed.
    };
    let mut target = report.to_owned();
    for (i, piece) in relative.split(['/', '\\']).enumerate() {
        if i >= 12 {
            return Ok(());
        }
        match piece {
            "." => {}
            ".." if target != base => {
                target.pop();
            }
            name if normal(name) => {
                target.push(name);
            }
            _ => return Ok(()),
        }
    }
    if !target.starts_with(base)
        || !target.extension().is_some_and(|e| {
            e.eq_ignore_ascii_case("semanticmodel") || e.eq_ignore_ascii_case("dataset")
        })
    {
        return Ok(());
    }
    // Inspect each component without following a reparse point. This is
    // restricted to a model folder beneath the selected .pbip's directory.
    let mut here = base.to_owned();
    for name in target.strip_prefix(base).map_err(|_| unsafe_path())? {
        here.push(name);
        if !check_entry(&here)?.is_some_and(|m| m.is_dir()) {
            return Ok(());
        }
    }
    let bim = target.join("model.bim");
    if check_entry(&bim)?.is_some() {
        return from_json(&layout.json(&bim)?, book, layout);
    }
    let definition = target.join("definition");
    if !check_entry(&definition)?.is_some_and(|m| m.is_dir()) {
        return Ok(());
    }
    let dir = definition.join("tables");
    if !check_entry(&dir)?.is_some_and(|m| m.is_dir()) {
        return Ok(());
    }
    let mut files = Vec::new();
    for (i, e) in fs::read_dir(dir).map_err(|_| invalid())?.enumerate() {
        if i >= 512 {
            return Err(limit().into());
        }
        let path = e.map_err(|_| invalid())?.path();
        if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("tmdl"))
        {
            files.push(path);
        }
    }
    files.sort();
    let mut tables = Vec::new();
    for file in files {
        if let Some(t) = table_def(&tmdl(&file, layout)?) {
            tables.push(t);
        }
    }
    let rel = definition.join("relationships.tmdl");
    let relationships = if check_entry(&rel)?.is_some() {
        link_defs(&tmdl(&rel, layout)?)
    } else {
        Vec::new()
    };
    from_json(
        &json!({"tables":tables,"relationships":relationships}),
        book,
        layout,
    )
}
