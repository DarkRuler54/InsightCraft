//! More local sources. No recursive directory walks, no archive extraction,
//! no formula evaluation and no external XML references.
use super::*;

pub(super) fn folder(path: &Path) -> Res<Vec<Table>> {
    let mut files = Vec::new();
    let mut size = 0u64;
    let err = |e: io::Error| e.to_string();
    for entry in fs::read_dir(path).map_err(err)? {
        worker::check()?;
        let entry = entry.map_err(err)?;
        let p = entry.path();
        let base = entry.file_name();
        let name = base.to_string_lossy();
        if name.starts_with('.')
            || name.starts_with("~$")
            || !EXTENSIONS.iter().any(|e| crate::extension(&p, e))
        {
            continue;
        }
        if !entry.file_type().map_err(err)?.is_file() {
            continue;
        }
        let info = entry.metadata().map_err(err)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            // Do not enter reparse points, hydrate offline files or read hidden/system entries.
            if info.file_attributes() & (0x400 | 0x1000 | 0x2 | 0x4) != 0 {
                continue;
            }
        }
        size = size.saturating_add(info.len());
        if files.len() >= 1024 || size > crate::workspace::LIMIT {
            return Err(too_large_message().into());
        }
        files.push(p);
    }
    files.sort();
    if files.is_empty() {
        return Err(tr(
            "Keine passenden lokalen Dateien im Ordner.",
            "No supported local files in this folder.",
        )
        .into());
    }
    let mut combined: Vec<Table> = Vec::new();
    let mut total = 0usize;
    for file in files {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let input = read(&file).map_err(|e| format!("{name} · {e}"))?;
        let schema = || {
            format!("{name} · {}",tr("Zum Kombinieren müssen die Spaltennamen und bei mehreren Blättern auch die Blattnamen übereinstimmen.","Column names must match. Multi-sheet files also need matching sheet names."))
        };
        for table in &input {
            total = total.saturating_add(table.rows.len().saturating_mul(table.columns.len()));
            if total > MAX_BOOK_CELLS {
                return Err(too_large_message().into());
            }
        }
        if combined.is_empty() {
            combined = input;
            if combined.len() == 1 {
                combined[0].name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or("Ordner")
                    .to_owned();
            } else if combined
                .iter()
                .map(|t| &t.name)
                .collect::<HashSet<_>>()
                .len()
                != combined.len()
            {
                return Err(schema());
            }
            continue;
        }
        let count = combined.len();
        if input.len() != count {
            return Err(schema());
        }
        let mut matched = HashSet::new();
        for mut source in input {
            let i = if count == 1 {
                0
            } else {
                combined
                    .iter()
                    .position(|t| t.name == source.name)
                    .ok_or_else(schema)?
            };
            if !matched.insert(i) {
                return Err(schema());
            }
            let target = &mut combined[i];
            if target.columns.len() != source.columns.len() {
                return Err(schema());
            }
            let n = target.rows.len() + source.rows.len();
            if n > MAX_ROWS || n.saturating_mul(target.columns.len()) > MAX_CELLS {
                return Err(limit_message().into());
            }
            align(&mut source, &target.columns).map_err(|_| schema())?;
            target.rows.append(&mut source.rows);
        }
    }
    Ok(combined)
}
fn invalid() -> String {
    tr(
        "Die Datei hat kein unterstütztes Tabellenformat oder ist beschädigt.",
        "The file is damaged or has no supported table structure.",
    )
    .into()
}

pub(super) fn bundle(bytes: &[u8]) -> Res<Vec<Table>> {
    let mut archive = Archive::open(bytes).map_err(|_| invalid())?;
    let mut members = archive.parts.keys().copied().collect::<Vec<_>>();
    members.sort_unstable();
    let mut tables = Vec::new();
    let mut labels = HashSet::new();
    let mut budget = MAX_BOOK_CELLS;
    for member in members {
        worker::check()?;
        if member.is_empty() || member.ends_with('/') {
            continue;
        }
        if member.contains(['\\', ':', '\0'])
            || member.split('/').any(|p| matches!(p, "" | "." | ".."))
        {
            return Err(invalid());
        }
        let Some((_, suffix)) = member.rsplit_once('.') else {
            continue;
        };
        let ext = suffix.to_ascii_lowercase();
        if ext == "zip" || !EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        let raw = archive.read_part(member).map_err(|_| invalid())?;
        let incoming = from_bytes(member, &ext, raw).map_err(|e| format!("{member} · {e}"))?;
        for mut table in incoming {
            if matches!(ext.as_str(), "xlsx" | "ods") {
                table.name = format!("{member} · {}", table.name);
            }
            if !labels.insert(table.name.clone()) || tables.len() >= 512 {
                return Err(invalid());
            }
            budget = budget
                .checked_sub(table.rows.len().saturating_mul(table.columns.len()))
                .ok_or(too_large_message())?;
            tables.push(table);
        }
    }
    if tables.is_empty() {
        return Err(tr(
            "Keine unterstützten Tabellen im ZIP-Archiv.",
            "No supported tables in the ZIP archive.",
        )
        .into());
    }
    Ok(tables)
}

// Grow narrow records one at a time. Avoid keeping a hash map per row in RAM.
#[derive(Default)]
pub(super) struct Records {
    indexes: HashMap<String, usize>,
    rows: Vec<Vec<String>>,
}
impl Records {
    pub(super) fn push(&mut self, values: HashMap<String, String>) -> Res<()> {
        let n = self.rows.len();
        if n.is_multiple_of(8192) {
            worker::advance(n)?;
        }
        let mut row = vec![String::new(); self.indexes.len()];
        for (k, v) in values {
            if k.len() > 4096 || v.len() > MIB || k.contains('\0') || v.contains('\0') {
                return Err(limit_message().into());
            }
            let col = self.indexes.len();
            let index = *self.indexes.entry(k).or_insert(col);
            if index >= MAX_COLS {
                return Err(limit_message().into());
            }
            if index >= row.len() {
                row.push(v)
            } else {
                row[index] = v
            }
        }
        if n >= MAX_ROWS || (n + 1) * self.indexes.len() > MAX_CELLS {
            return Err(limit_message().into());
        }
        self.rows.push(row);
        Ok(())
    }
    pub(super) fn grid(self) -> Res<Grid> {
        let width = self.indexes.len();
        if width == 0 {
            return Err(empty_message().into());
        }
        let mut order = self.indexes.into_iter().collect::<Vec<_>>();
        order.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let same = order.iter().enumerate().all(|(i, (_, j))| i == *j);
        let mut rows = self.rows;
        if !same {
            for (i, row) in rows.iter_mut().enumerate() {
                if i.is_multiple_of(8192) {
                    worker::check()?;
                }
                *row = order
                    .iter()
                    .map(|(_, j)| row.get_mut(*j).map(mem::take).unwrap_or_default())
                    .collect();
            }
        }
        rows.insert(0, order.into_iter().map(|(k, _)| k).collect());
        Ok(Grid { width, rows })
    }
}
pub(super) fn json_lines(name: &str, text: &str) -> Res<Table> {
    let mut records = Records::default();
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let row: JsonRecord = serde_json::from_str(line).map_err(|_| {
            format!(
                "{} {}",
                tr("Ungültiges JSON in Zeile", "Invalid JSON in row"),
                i + 1
            )
        })?;
        records.push(row.0)?;
    }
    records.grid()?.finish(name)
}

// Root > repeated record > fields. Nested field names become paths.
// Reject duplicate paths to avoid silently discarding data.
pub(super) fn xml_table(name: &str, bytes: &[u8]) -> Res<Table> {
    let mut stack: Vec<String> = Vec::new();
    let mut record = HashMap::new();
    let mut rows = Records::default();
    let mut entity = None;
    let mut content = String::new();
    let mut leaf = false;
    events(bytes, |event| {
        match event {
            XmlEvent::StartElement {
                name, attributes, ..
            } => {
                if !content.trim().is_empty() {
                    return Err(invalid());
                }
                content.clear();
                stack.push(name.local_name);
                if stack.len() == 2 {
                    let tag = stack[1].clone();
                    if entity.get_or_insert(tag.clone()) != &tag {
                        return Err(invalid());
                    }
                }
                if stack.len() >= 2 {
                    for attr in attributes {
                        let key = format!("{}@{}", stack[2..].join("."), attr.name.local_name);
                        if record.len() >= MAX_COLS || record.insert(key, attr.value).is_some() {
                            return Err(invalid());
                        }
                    }
                }
                leaf = true;
            }
            XmlEvent::Characters(text) => {
                if text.len() + content.len() > MIB {
                    return Err(too_large_message().into());
                }
                content.push_str(&text)
            }
            XmlEvent::EndElement { .. } => {
                if leaf && stack.len() >= 2 {
                    let key = if stack.len() == 2 {
                        "#text".to_string()
                    } else {
                        stack[2..].join(".")
                    };
                    if record.len() >= MAX_COLS
                        || record.insert(key, content.trim().to_owned()).is_some()
                    {
                        return Err(invalid());
                    }
                } else if !content.trim().is_empty() {
                    return Err(invalid());
                }
                if stack.len() == 2 {
                    rows.push(mem::take(&mut record))?;
                }
                content.clear();
                leaf = false;
                stack.pop();
            }
            _ => {}
        }
        Ok(())
    })
    .map_err(|e| {
        if e == bad_xlsx_message() {
            invalid()
        } else {
            e
        }
    })?;
    rows.grid()?.finish(name)
}

fn repeats(attrs: &[OwnedAttribute], key: &str) -> Res<usize> {
    let s = attr(attrs, key);
    if s.is_empty() {
        return Ok(1);
    }
    s.parse::<usize>()
        .ok()
        .filter(|n| (1..=16_777_216).contains(n))
        .ok_or_else(invalid)
}
pub(super) fn ods(bytes: &[u8]) -> Res<Vec<Table>> {
    let mut archive = Archive::open(bytes).map_err(|_| invalid())?;
    if archive
        .parts
        .keys()
        .any(|n| n.starts_with("Scripts/") || n.starts_with("Basic/"))
    {
        return Err(invalid());
    }
    let data = archive.read_part("content.xml").map_err(|_| invalid())?;
    let mut tables = Vec::new();
    let mut sheet = None;
    let mut grid = Grid::default();
    let mut row = Vec::new();
    let (mut cols, mut rows, mut padding) = (0, 0, 0usize);
    let mut paragraph = false;
    let mut had_paragraph = false;
    let mut comment_depth = 0usize;
    let mut formula = false;
    let mut string_result = false;
    let mut text = String::new();
    let mut value = String::new();
    let mut remaining = MAX_BOOK_CELLS;
    let mut text_budget = 256 * MIB;
    events(&data, |event| {
        // ODF annotations may themselves contain paragraphs, tabs, or line
        // breaks. They must never become part of the imported cell value.
        match &event {
            XmlEvent::StartElement { name, .. } if comment_depth > 0 || name.local_name == "annotation" => {
                comment_depth += 1;
                return Ok(());
            }
            XmlEvent::EndElement { .. } if comment_depth > 0 => {
                comment_depth -= 1;
                return Ok(());
            }
            _ if comment_depth > 0 => return Ok(()),
            _ => {}
        }
        match event {
            XmlEvent::StartElement {
                name, attributes, ..
            } => match name.local_name.as_str() {
                "table" => {
                    if sheet.is_some() || tables.len() >= 512 {
                        return Err(invalid());
                    }
                    let title = attr(&attributes, "name").to_owned();
                    if title.trim().is_empty()
                        || title.len() > 4096
                        || tables.iter().any(|t: &Table| t.name == title)
                    {
                        return Err(invalid());
                    }
                    sheet = Some(title);
                }
                "table-row" if sheet.is_some() => {
                    if rows != 0 {
                        return Err(invalid());
                    }
                    rows = repeats(&attributes, "number-rows-repeated")?;
                    padding = 0;
                }
                "table-cell" | "covered-table-cell" if rows != 0 => {
                    if cols != 0 {
                        return Err(invalid());
                    }
                    cols = repeats(&attributes, "number-columns-repeated")?;
                    text.clear();
                    had_paragraph = false;
                    formula = !attr(&attributes,"formula").is_empty();
                    string_result = attr(&attributes,"value-type") == "string" ||
                        attributes.iter().any(|a| a.name.local_name == "string-value");
                    value = [
                        "value",
                        "date-value",
                        "time-value",
                        "boolean-value",
                        "string-value",
                    ]
                    .into_iter()
                    .map(|k| attr(&attributes, k))
                    .find(|v| !v.is_empty())
                    .unwrap_or_default()
                    .to_string();
                }
                "p" if cols != 0 => {
                    paragraph = true;
                    if had_paragraph {
                        text.push('\n');
                    }
                    had_paragraph = true;
                }
                "s" if paragraph => {
                    let n = repeats(&attributes, "c")?;
                    if text.len() + n > MIB {
                        return Err(too_large_message().into());
                    }
                    text.extend(std::iter::repeat_n(' ', n));
                }
                "tab" if paragraph => text.push('\t'),
                "line-break" if paragraph => text.push('\n'),
                _ => {}
            },
            XmlEvent::Characters(t) if paragraph => {
                if text.len() + t.len() > MIB {
                    return Err(too_large_message().into());
                }
                text.push_str(&t)
            }
            XmlEvent::EndElement { name } => match name.local_name.as_str() {
                "p" => paragraph = false,
                "table-cell" | "covered-table-cell" if cols != 0 => {
                    if value.is_empty() {
                        value = mem::take(&mut text);
                    }
                    if formula && !string_result && value.trim().is_empty() {
                        return Err(tr("Es fehlen berechnete Formelwerte. Bitte die ODS-Datei neu berechnen und speichern.","Missing cached formula results. Recalculate and save the ODS file.").into());
                    }
                    if value.is_empty() {
                        padding = padding.saturating_add(cols)
                    } else {
                        if row.len().saturating_add(padding).saturating_add(cols) > MAX_COLS {
                            return Err(limit_message().into());
                        }
                        row.resize_with(row.len() + padding, String::new);
                        padding = 0;
                        text_budget = text_budget
                            .checked_sub(value.len().saturating_mul(cols).saturating_mul(rows))
                            .ok_or(too_large_message())?;
                        row.extend(std::iter::repeat_n(mem::take(&mut value), cols));
                    }
                    cols = 0;
                }
                "table-row" if rows != 0 => {
                    if !row.is_empty() && row.iter().any(|s| !s.trim().is_empty()) {
                        let end = grid.rows.len() + rows;
                        if end > MAX_ROWS + 1
                            || (end - 1) * grid.width.max(row.len()) > MAX_CELLS.min(remaining)
                        {
                            return Err(limit_message().into());
                        }
                        for r in std::iter::repeat_n(mem::take(&mut row), rows) {
                            grid.push(r)?;
                        }
                    }
                    row.clear();
                    rows = 0;
                }
                "table" => {
                    let name = sheet.take().ok_or_else(invalid)?;
                    if !grid.rows.is_empty() {
                        let t = mem::take(&mut grid).finish(&name)?;
                        remaining = remaining
                            .checked_sub(t.columns.len() * t.rows.len())
                            .ok_or(too_large_message())?;
                        tables.push(t)
                    }
                }
                _ => {}
            },
            _ => {}
        }
        Ok(())
    })
    .map_err(|e| {
        if e == bad_xlsx_message() {
            invalid()
        } else {
            e
        }
    })?;
    if tables.is_empty() {
        return Err(empty_message().into());
    }
    Ok(tables)
}

/// Move cells to their original named columns when a newly added monthly file
/// sorts first. Never positionally reinterpret a renamed or missing column.
pub(crate) fn align(source: &mut Table, columns: &[String]) -> Res<()> {
    if source.columns == columns {
        return Ok(());
    }
    if source.columns.len() != columns.len()
        || columns.iter().collect::<HashSet<_>>().len() != columns.len()
    {
        return Err(invalid());
    }
    let order = columns
        .iter()
        .map(|key| {
            source
                .columns
                .iter()
                .position(|s| s == key)
                .ok_or_else(invalid)
        })
        .collect::<Res<Vec<_>>>()?;
    for (idx, row) in source.rows.iter_mut().enumerate() {
        if idx.is_multiple_of(8192) {
            worker::check()?;
        }
        *row = order.iter().map(|&j| mem::take(&mut row[j])).collect();
    }
    source.columns = columns.to_owned();
    Ok(())
}
