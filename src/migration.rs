//! Read-only Power BI layout and model metadata import. No connection, M code,
//! visual script, embedded resource, or URL is executed. No raw model rows.
//! https://learn.microsoft.com/power-bi/developer/projects/projects-report
//! https://github.com/microsoft/json-schemas/tree/main/fabric/item/report/definition
use crate::{
    locale::tr, Book, Chart, Kind, Page, Table, COMBO, GAUGE, GEO, KPI, MATRIX, SIZES, SLICER,
    STACKED, STACKED_PERCENT, WATERFALL,
};
use serde_json::Value;
#[path = "pb_archive.rs"]
mod archive;
#[cfg(test)]
#[path = "pb_tests.rs"]
mod package_tests;
#[path = "pb_schema.rs"]
mod schema;
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

type Result<T> = std::result::Result<T, String>;
fn invalid() -> &'static str {
    tr(
        "Berichtsdefinition fehlt oder ist ungültig. Bitte eine ungeschützte PBIX/PBIT-Datei oder ein lokales Power-BI-Projekt wählen.",
        "Missing or invalid report definition. Select an unprotected PBIX/PBIT file or a local Power BI project.",
    )
}
fn unsafe_path() -> &'static str {
    tr(
        "Nur lokale Projektdateien ohne Verknüpfungen und übergeordnete Pfade sind zulässig.",
        "Choose local project files without links or parent directory references.",
    )
}
fn limit() -> &'static str {
    tr(
        "Die Power-BI-Datei überschreitet die Importgrenzen.",
        "The Power BI file exceeds the import limits.",
    )
}

// All file access goes through checked components. Do not canonicalize a
// project-controlled path before checking it: that could follow a junction.
fn normal(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let numbered_device = (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.chars().count() == 4
        && stem.ends_with([
            '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
        ]);
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.contains([':', '/', '\\', '?', '*', '"', '|', '<', '>'])
        && !name.chars().any(char::is_control)
        && !matches!(
            stem.as_str(),
            "NUL" | "CON" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
        )
        && !numbered_device
}

fn check_entry(path: &Path) -> Result<Option<fs::Metadata>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(invalid().into()),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reparse points include junctions and cloud placeholders.
        if meta.file_attributes() & (0x400 | 0x1000) != 0 {
            return Err(unsafe_path().into());
        }
    }
    if meta.is_symlink() || !(meta.is_dir() || meta.is_file()) {
        return Err(unsafe_path().into());
    }
    Ok(Some(meta))
}

pub(crate) fn check_profile(path: &Path, new: bool) -> bool {
    path.file_name()
        .and_then(|v| v.to_str())
        .is_some_and(normal)
        && if new {
            path.parent().is_some_and(|p| check_selected(p).is_ok())
        } else {
            check_selected(path).is_ok()
        }
}

fn check_selected(path: &Path) -> Result<()> {
    if !path.is_absolute() {
        return Err(unsafe_path().into());
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return Err(unsafe_path().into());
        };
        let Prefix::Disk(letter) = prefix.kind() else {
            return Err(unsafe_path().into());
        };
        let drive = [letter as u16, b':' as u16, b'\\' as u16, 0];
        // Local removable, fixed, optical or RAM drives only.
        if !matches!(unsafe { GetDriveTypeW(drive.as_ptr()) }, 2 | 3 | 5 | 6) {
            return Err(unsafe_path().into());
        }
    }
    let mut here = PathBuf::new();
    for component in path.components() {
        here.push(component);
        match component {
            Component::Prefix(_) | Component::RootDir => {}
            Component::Normal(name) if normal(name.to_str().ok_or(unsafe_path())?) => {
                check_entry(&here)?.ok_or(invalid())?;
            }
            _ => return Err(unsafe_path().into()),
        }
    }
    Ok(())
}

fn directories(path: &Path, max: usize) -> Result<Vec<PathBuf>> {
    if !check_entry(path)?.is_some_and(|m| m.is_dir()) {
        return Ok(vec![]);
    }
    let mut dirs = Vec::new();
    for (i, entry) in fs::read_dir(path).map_err(|_| invalid())?.enumerate() {
        if i >= max + 16 {
            return Err(limit().into());
        }
        let e = entry.map_err(|_| invalid())?;
        let name = e.file_name();
        if !normal(name.to_str().ok_or(unsafe_path())?) {
            return Err(unsafe_path().into());
        }
        if check_entry(&e.path())?.is_some_and(|m| m.is_dir()) {
            dirs.push(e.path());
        }
    }
    if dirs.len() > max {
        return Err(limit().into());
    }
    dirs.sort();
    Ok(dirs)
}

#[derive(Default)]
struct Layout {
    bytes: usize,
    files: usize,
    imported: usize,
    skipped: usize,
    adjusted: usize,
    unbound: usize,
    hidden_pages: usize,
    ignored_fields: usize,
    measures: usize,
    skipped_links: usize,
    skipped_measures: usize,
    model: bool,
    binary: bool,
}

impl Layout {
    fn json(&mut self, path: &Path) -> Result<Value> {
        let max = if path.file_name().is_some_and(|s| s == "model.bim") {
            48 << 20
        } else {
            2 << 20
        };
        let max = (64usize << 20).saturating_sub(self.bytes).min(max);
        let meta = check_entry(path)?.ok_or(invalid())?;
        self.files += 1;
        if !meta.is_file() || meta.len() > max as u64 || self.files > 4096 {
            return Err(limit().into());
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .map_err(|_| invalid())?
            .take(max as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| invalid())?;
        if bytes.len() > max {
            return Err(limit().into());
        }
        self.bytes += bytes.len();
        let data =
            serde_json::from_slice::<Value>(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
                .map_err(|_| invalid())?;
        if !data.is_object() {
            return Err(invalid().into());
        }
        Ok(data)
    }

    fn root(&mut self, path: &Path) -> Result<PathBuf> {
        check_selected(path)?;
        let name = path.file_name().and_then(|s| s.to_str()).ok_or(invalid())?;
        let parent = path.parent().ok_or(invalid())?;
        if name.eq_ignore_ascii_case("report.json") {
            return Ok(parent.to_owned());
        }
        let mut root = parent.to_owned();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pbip"))
        {
            let shortcut = self.json(path)?;
            let mut reports = shortcut["artifacts"]
                .as_array()
                .ok_or(invalid())?
                .iter()
                .filter_map(|v| v.get("report"));
            let rel = reports
                .next()
                .and_then(|r| r["path"].as_str())
                .ok_or(invalid())?;
            if reports.next().is_some() {
                return Err(tr(
                    "Mehrere Berichte. Bitte die gewünschte definition.pbir öffnen.",
                    "Multiple reports. Select the desired definition.pbir.",
                )
                .into());
            }
            for (i, item) in rel.split(['/', '\\']).enumerate() {
                if i == 0 && item == "." {
                    continue;
                }
                if i > 12 || !normal(item) {
                    return Err(unsafe_path().into());
                }
                root.push(item);
                if !check_entry(&root)?.is_some_and(|m| m.is_dir()) {
                    return Err(invalid().into());
                }
            }
        } else if name.eq_ignore_ascii_case("definition.pbir") {
            self.json(path)?; // datasetReference is deliberately ignored.
        } else {
            return Err(invalid().into());
        }
        let definition = root.join("definition");
        if check_entry(&definition)?.is_some_and(|m| m.is_dir()) {
            Ok(definition)
        } else {
            Ok(root) // PBIR-Legacy has report.json directly in the report folder.
        }
    }

    fn page<T>(
        &mut self,
        book: &mut Book,
        data: &Value,
        parts: impl IntoIterator<Item = T>,
        mut read: impl FnMut(&mut Self, T) -> Result<Value>,
    ) -> Result<Page> {
        let name = label(&data["displayName"])
            .or_else(|| label(&data["name"]))
            .ok_or(invalid())?;
        let width = positive(&data["width"]).ok_or(invalid())?;
        let height = positive(&data["height"]).ok_or(invalid())?;
        // Choose the closest supported aspect ratio, then the closest width.
        let score = |(w, h): (f32, f32)| {
            ((w / h).ln() - (width / height).ln()).abs() * 100. + (w.ln() - width.ln()).abs()
        };
        let size = (0..SIZES.len())
            .min_by(|&a, &b| score(SIZES[a]).total_cmp(&score(SIZES[b])))
            .unwrap();
        if SIZES[size] != (width, height) {
            self.adjusted += 1;
        }
        let mut page = Page {
            name: name.into(),
            size,
            ..Default::default()
        };
        let mut visuals = Vec::new();
        for part in parts {
            let data = read(self, part)?;
            let z = data["position"]["z"].as_f64().unwrap_or_default();
            if let Some(chart) = self.chart(book, &data, width, height)? {
                visuals.push((z, chart));
                self.imported += 1;
            } else {
                self.skipped += 1;
            }
        }
        visuals.sort_by(|a, b| a.0.total_cmp(&b.0));
        page.charts = visuals.into_iter().map(|(_, chart)| chart).collect();
        Ok(page)
    }

    fn chart(&mut self, book: &mut Book, data: &Value, w: f32, h: f32) -> Result<Option<Chart>> {
        if data["isHidden"] == true || data.get("parentGroupName").is_some() {
            return Ok(None);
        }
        let v = &data["visual"];
        let ty = v["visualType"].as_str().unwrap_or_default();
        let Some((kind, mut mode)) = visual_type(ty) else {
            return Ok(None);
        };
        if matches!(
            ty.to_ascii_lowercase().as_str(),
            "columnchart" | "stackedcolumnchart"
        ) && v
            .pointer("/query/queryState/Series/projections/0")
            .is_some()
        {
            mode = STACKED;
        }
        let p = &data["position"];
        let Some((x, y)) = p["x"].as_f64().zip(p["y"].as_f64()) else {
            return Ok(None);
        };
        let Some((cw, ch)) = positive(&p["width"]).zip(positive(&p["height"])) else {
            return Ok(None);
        };
        let raw = [x as f32 / w, y as f32 / h, cw / w, ch / h];
        let width = raw[2].clamp(0.1, 1.);
        let height = raw[3].clamp(0.08, 1.);
        let mut c = Chart::new(kind, 0, None, 0);
        c.bounds = [
            raw[0].clamp(0., 1. - width),
            raw[1].clamp(0., 1. - height),
            width,
            height,
        ];
        if raw != c.bounds {
            self.adjusted += 1;
        }
        c.title = title(v);
        c.options.mode = mode;
        if kind == Kind::Text {
            let lines = textbox(v);
            if !lines.is_empty() {
                c.title = lines;
            }
            return Ok((!c.title.is_empty()).then_some(c));
        }

        let mut axis = None;
        let mut value = None;
        let mut detail = None;
        let mut missing = String::new();
        let mut named = None;
        let mut projections = 0;
        if let Some(state) = v.pointer("/query/queryState").and_then(Value::as_object) {
            for (role, bucket) in state {
                let r = role.to_ascii_lowercase();
                for projection in bucket["projections"].as_array().into_iter().flatten() {
                    projections += 1;
                    if projections > 512 {
                        return Err(limit().into());
                    }
                    let f = &projection["field"];
                    if let Some(measure) = label(&f["Measure"]["Property"]) {
                        let entity = label(&f["Measure"]["Expression"]["SourceRef"]["Entity"]);
                        if named.is_none()
                            && value.is_none()
                            && mode != GEO
                            && mode != SLICER
                            && matches!(
                                r.as_str(),
                                "y" | "values"
                                    | "data"
                                    | "indicator"
                                    | "size"
                                    | "columny"
                                    | "value"
                            )
                        {
                            if let Some(m) = book.measures.iter().find(|m| {
                                m.name == measure
                                    && book
                                        .tables
                                        .get(m.table)
                                        .is_some_and(|t| Some(t.name.as_str()) == entity)
                            }) {
                                named = Some(m.table);
                                c.options.measure = format!("[{}]", m.name.replace(']', "]]"));
                                continue;
                            }
                        }
                        self.measures += 1;
                        if missing.is_empty() {
                            missing = measure.to_owned();
                        }
                        continue;
                    }
                    let Some(field) = field(book, f)? else {
                        self.ignored_fields += 1;
                        continue;
                    };
                    let raw = field.agg.is_none();
                    let target = match (mode, r.as_str()) {
                        (GEO, "longitude") | (SLICER, "values") | (MATRIX, "rows") if raw => {
                            &mut axis
                        }
                        (GEO, "latitude") if raw => &mut value,
                        // Never treat a place name or bubble size as a coordinate.
                        (GEO, _) => {
                            self.ignored_fields += 1;
                            continue;
                        }
                        (STACKED | STACKED_PERCENT, "series" | "legend") if raw => &mut detail,
                        (KPI, "trendline" | "trendaxis") if raw => &mut axis,
                        (MATRIX, "columns") if raw => &mut detail,
                        (COMBO, "y2" | "liney") if !raw => &mut detail,
                        (_, "category" | "axis" | "group" | "x") if raw => &mut axis,
                        (0, "values") if kind == Kind::Table && raw => &mut axis,
                        (_, "y") if kind == Kind::Scatter && raw => &mut value,
                        (
                            _,
                            "y" | "values" | "data" | "indicator" | "size" | "columny" | "value",
                        ) if !raw && named.is_none() => &mut value,
                        _ => {
                            self.ignored_fields += 1;
                            continue;
                        }
                    };
                    if target.is_none() {
                        *target = Some(field);
                    } else {
                        self.ignored_fields += 1;
                    }
                }
            }
        }
        c.table = named
            .or_else(|| value.or(axis).map(|f| f.table))
            .unwrap_or_default();
        if let Some(a) = axis {
            c.x = Some(a.index);
            if a.table != c.table {
                c.options.dimension = Some(a.table);
            }
        }
        if let Some(v) = value {
            c.y = Some(v.index);
            c.agg = v.agg.unwrap_or_default();
            c.options.raw_points = kind == Kind::Scatter && v.agg.is_none();
        }
        if let Some(d) = detail {
            if d.table == c.table {
                c.options.detail = Some(d.index);
                c.options.agg2 = d.agg.unwrap_or_default();
            } else {
                self.ignored_fields += 1;
            }
        }
        if value.is_none() && named.is_none() && mode != SLICER {
            c.options.needs_value = true;
            if !missing.is_empty() {
                if !c.title.is_empty() {
                    c.title.push_str(" · ");
                }
                c.title.push_str(&format!(
                    "{} [{missing}]",
                    tr("Kennzahl fehlt", "Missing measure")
                ));
            }
        }
        if c.options.needs_value
            || (kind != Kind::Card && axis.is_none())
            || (matches!(mode, COMBO | MATRIX | STACKED | STACKED_PERCENT)
                && c.options.detail.is_none())
        {
            self.unbound += 1;
        }
        Ok(Some(c))
    }
}

fn label(v: &Value) -> Option<&str> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 4096 && !s.contains('\0'))
}
fn positive(v: &Value) -> Option<f32> {
    v.as_f64()
        .map(|n| n as f32)
        .filter(|&n| (0.01..=1_000_000.).contains(&n))
}

fn visual_type(name: &str) -> Option<(Kind, usize)> {
    use Kind::*;
    Some(match name.to_ascii_lowercase().as_str() {
        "clusteredcolumnchart" | "columnchart" | "stackedcolumnchart" => (Column, 0),
        "clusteredbarchart" | "barchart" | "stackedbarchart" => (Bar, 0),
        "waterfallchart" => (Column, WATERFALL),
        "gauge" => (Card, GAUGE),
        "kpi" => (Line, KPI),
        "hundredpercentstackedcolumnchart" => (Column, STACKED_PERCENT),
        "linechart" => (Line, 0),
        "areachart" | "stackedareachart" => (Area, 0),
        "piechart" => (Pie, 0),
        "donutchart" => (Ring, 0),
        "treemap" => (Treemap, 0),
        "funnel" | "funnelchart" => (Funnel, 0),
        "card" | "cardvisual" | "multirowcard" => (Card, 0),
        "scatterchart" => (Scatter, 0),
        "tableex" | "table" => (Table, 0),
        "pivottable" | "matrix" => (Table, MATRIX),
        "lineclusteredcolumncombochart" | "linestackedcolumncombochart" => (Column, COMBO),
        "slicer" => (Table, SLICER),
        "map" | "azuremap" => (Scatter, GEO),
        "textbox" => (Text, 0),
        _ => return None,
    })
}
fn title(v: &Value) -> String {
    let Some(s) = v
        .pointer("/visualContainerObjects/title/0/properties/text/expr/Literal/Value")
        .and_then(label)
    else {
        return String::new();
    };
    s.strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .unwrap_or(s)
        .replace("''", "'")
}
fn textbox(v: &Value) -> String {
    let mut text = String::new();
    for line in v
        .pointer("/objects/general/0/properties/paragraphs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if !text.is_empty() {
            text.push('\n');
        }
        for run in line["textRuns"].as_array().into_iter().flatten() {
            if let Some(s) = run["value"].as_str() {
                if text.len() + s.len() > 16_384 {
                    return String::new();
                }
                text.push_str(s);
            }
        }
    }
    text.trim().to_owned()
}

#[derive(Clone, Copy)]
struct Field {
    table: usize,
    index: usize,
    agg: Option<usize>,
}

fn field(book: &mut Book, f: &Value) -> Result<Option<Field>> {
    let (column, agg) = if let Some(a) = f.get("Aggregation") {
        let agg = match a["Function"].as_u64() {
            Some(2) => 9, // distinct count
            Some(n @ (0 | 1 | 3..=8)) => n as usize,
            _ => return Ok(None),
        };
        (&a["Expression"]["Column"], Some(agg))
    } else {
        (&f["Column"], None)
    };
    let Some((entity, name)) =
        label(&column["Expression"]["SourceRef"]["Entity"]).zip(label(&column["Property"]))
    else {
        return Ok(None);
    };
    let table = if let Some(t) = book.tables.iter().position(|t| t.name == entity) {
        t
    } else {
        if book.tables.len() >= 256 {
            return Err(limit().into());
        }
        book.tables.push(Arc::new(Table {
            name: entity.into(),
            ..Default::default()
        }));
        book.tables.len() - 1
    };
    let columns = &mut Arc::make_mut(&mut book.tables[table]).columns;
    let index = if let Some(i) = columns.iter().position(|col| col == name) {
        i
    } else {
        if columns.len() >= 512 {
            return Err(limit().into());
        }
        columns.push(name.into());
        columns.len() - 1
    };
    Ok(Some(Field { table, index, agg }))
}

pub fn embedded(path: &Path, thin: bool) -> Result<Value> {
    check_selected(path)?;
    if thin || crate::extension(path, "pbit") {
        return archive::extract_json(path, thin);
    }
    let base = path.parent().ok_or(unsafe_path())?;
    let dir = base.join("Results.SemanticModel");
    if !check_entry(&dir)?.is_some_and(|m| m.is_dir()) {
        return Err(invalid().into());
    }
    Layout::default().json(&dir.join("model.bim"))
}
/// Bind projections again after the adapter has identified actual measures.
/// Never let a layout extend or replace the verified visible data schema.
pub fn rebind_pbix(path: &Path, book: &mut Book) -> Result<()> {
    check_selected(path)?;
    let widths: Vec<_> = book.tables.iter().map(|t| t.columns.len()).collect();
    book.pages.clear();
    archive::load(path, &mut Layout::default(), book)?;
    if book.tables.iter().map(|t| t.columns.len()).ne(widths) {
        return Err(invalid().into());
    }
    book.validate()
}

pub fn import(path: &Path) -> Result<(Book, String)> {
    let mut layout = Layout::default();
    let mut book = Book::default();
    book.pages.clear();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "pbix" | "pbit") {
        check_selected(path)?;
        archive::load(path, &mut layout, &mut book)?;
        return finish(layout, book, if ext == "pbix" { "PBIX" } else { "PBIT" });
    }
    let root = layout.root(path)?;
    let report = layout.json(&root.join("report.json"))?;
    if ext == "pbip" {
        schema::from_project(path, &root, &mut book, &mut layout)?;
    }
    if report.get("sections").is_some() {
        archive::legacy(&report, &mut layout, &mut book)?;
        return finish(layout, book, "PBIR-Legacy");
    }
    if !root
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("definition"))
    {
        return Err(invalid().into());
    }
    let pages = root.join("pages");
    let dirs = directories(&pages, 256)?;
    if dirs.is_empty() {
        return Err(invalid().into());
    }
    let metadata = pages.join("pages.json");
    let meta = if check_entry(&metadata)?.is_some() {
        layout.json(&metadata)?
    } else {
        Value::Null
    };
    let order = meta["pageOrder"].as_array();
    if order.is_some_and(|items| items.len() > 256) {
        return Err(limit().into());
    }
    let mut pending = Vec::new();
    for dir in dirs {
        let data = layout.json(&dir.join("page.json"))?;
        if data["visibility"] == "HiddenInViewMode" || data["isHidden"] == true {
            layout.hidden_pages += 1;
            continue;
        }
        let rank = order
            .and_then(|items| items.iter().position(|item| item == &data["name"]))
            .unwrap_or(usize::MAX);
        pending.push((rank, dir, data));
    }
    pending.sort_by_key(|item| item.0);
    for (_, dir, data) in pending {
        let dirs = directories(&dir.join("visuals"), 512)?;
        let page = layout.page(&mut book, &data, dirs, |l, dir| {
            l.json(&dir.join("visual.json"))
        })?;
        book.pages.push(page);
    }
    finish(layout, book, "PBIR")
}
fn finish(layout: Layout, mut book: Book, source: &str) -> Result<(Book, String)> {
    if book.pages.is_empty() {
        return Err(tr(
            "Keine sichtbaren Berichtsseiten.",
            "No visible report pages.",
        )
        .into());
    }
    crate::query::project_fields(&mut book);
    book.validate()?;
    let mut summary = format!(
        "{source} · {} {} · {} {} · {} {}\n{} {} · {} {} · {} {} · {} {}\n{} {} · {} {} · {} {}",
        book.pages.len(),
        tr("Seiten", "pages"),
        layout.imported,
        tr("Visuals", "visuals"),
        book.tables.len(),
        tr("leere Tabellen", "empty tables"),
        layout.skipped,
        tr("Visuals ausgelassen", "visuals skipped"),
        layout.hidden_pages,
        tr("ausgeblendete Seiten ausgelassen", "hidden pages skipped"),
        layout.unbound,
        tr("Zuordnungen offen", "visuals need mapping"),
        layout.adjusted,
        tr("Größen angepasst", "sizes adjusted"),
        layout.measures,
        tr("Kennzahlverweise offen", "unmapped measure references"),
        layout.ignored_fields,
        tr("Feldrollen ausgelassen", "field roles omitted"),
        book.tables.iter().map(|t| t.columns.len()).sum::<usize>(),
        tr("Spalten", "columns")
    );
    if layout.model {
        summary.push_str(&format!(
            "\n{} {} · {} {} · {} {} · {} {}",
            book.links.len(),
            tr("Beziehungen", "relationships"),
            book.measures.len(),
            tr("Kennzahlen", "measures"),
            layout.skipped_links,
            tr("Beziehungen ausgelassen", "relationships omitted"),
            layout.skipped_measures,
            tr("Kennzahlen ausgelassen", "measures omitted")
        ));
    } else {
        summary.push_str(tr(
            "\nNur Layout. Keine lesbare Modelldefinition.",
            "\nLayout only. No readable model metadata.",
        ));
    }
    if layout.binary {
        summary.push_str(tr(
            "\nDie binäre VertiPaq-Datenbank wurde nicht eingelesen.",
            "\nThe binary VertiPaq database was not imported.",
        ));
    }
    summary.push_str(tr("\nKeine Datenzeilen. Tabellen per CSV/XLSX aktualisieren. Filter und Zugriffsregeln neu einrichten. Berechnungen und Layout prüfen.",
                        "\nNo data rows. Refresh tables using CSV/XLSX. Recreate filters and access rules. Verify calculations and layout."));
    Ok((book, summary))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Project(PathBuf);
    impl Project {
        fn new(tag: &str) -> Self {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join(format!("pbir-{tag}-{}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn write(&self, file: &str, data: Value) -> PathBuf {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
            path
        }
    }
    impl Drop for Project {
        fn drop(&mut self) {
            // Only our new, initially empty fixture below target is owned here.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn column(entity: &str, name: &str) -> Value {
        json!({"Column":{"Expression":{"SourceRef":{"Entity":entity}},"Property":name}})
    }

    fn visual(kind: &str, state: Value) -> Value {
        json!({
            "name":"Test","position":{"x":128,"y":72,"width":640,"height":360,"z":1},
            "visual":{"visualType":kind,"query":{"queryState":state}}
        })
    }

    #[test]
    fn shortcut_pbir_and_report_import_the_same_layout_and_refresh_by_name() {
        let p = Project::new("paths");
        let project = p.write(
            "Start.pbip",
            json!({"version":"1.0","artifacts":[{"report":{"path":"Vertrieb.Report"}}]}),
        );
        let original = fs::read(&project).unwrap();
        let pointer=p.write("Vertrieb.Report/definition.pbir",json!({"version":"4.0","datasetReference":{"byPath":{"path":"../Ignored.SemanticModel"}}}));
        let report = p.write(
            "Vertrieb.Report/definition/report.json",
            json!({"filterConfig":{"filters":[{"value":"no data from filters"}]}}),
        );
        p.write(
            "Vertrieb.Report/definition/pages/pages.json",
            json!({"pageOrder":["sales","other"]}),
        );
        for (dir, key, name, w, h) in [
            ("A", "other", "Details", 960, 720),
            ("B", "sales", "März", 1280, 720),
        ] {
            p.write(
                &format!("Vertrieb.Report/definition/pages/{dir}/page.json"),
                json!({"name":key,"displayName":name,"width":w,"height":h}),
            );
        }
        p.write(
            "Vertrieb.Report/definition/pages/C/page.json",
            json!({"visibility":"HiddenInViewMode","name":"Secret"}),
        );
        let mut v = visual(
            "clusteredColumnChart",
            json!({
                "Category":{"projections":[{"field":column("Umsatz","Ort"),"queryRef":"Umsatz.Ort"}]},
                "Y":{"projections":[{"field":{"Aggregation":{"Expression":column("Umsatz","Wert"),"Function":0}}}]}
            }),
        );
        v["visual"]["visualContainerObjects"] = json!({"title":[{"properties":{"text":{"expr":{"Literal":{"Value":"'Umsatz ''26'"}}}}}]});
        p.write(
            "Vertrieb.Report/definition/pages/B/visuals/a/visual.json",
            v,
        );
        let mut text = visual("textbox", json!({}));
        text["position"]["z"] = json!(0);
        text["visual"]["objects"] = json!({"general":[{"properties":{"paragraphs":[{"textRuns":[{"value":"Quartal "},{"value":"1"}]}]}}]});
        p.write(
            "Vertrieb.Report/definition/pages/B/visuals/z/visual.json",
            text,
        );
        p.write(
            "Vertrieb.Report/definition/pages/B/visuals/no/visual.json",
            visual("unknownCustom", json!({})),
        );
        for entry in [&project, &pointer, &report] {
            let (mut b, info) = import(entry).unwrap();
            assert!(info.contains("PBIR"));
            assert_eq!(b.pages.len(), 2);
            assert_eq!(b.pages[0].name, "März");
            assert_eq!(b.pages[1].size, 2);
            assert_eq!(b.pages[0].charts.len(), 2);
            assert_eq!(b.pages[0].charts[0].title, "Quartal 1");
            let c = &b.pages[0].charts[1];
            assert_eq!(c.kind, Kind::Column);
            assert_eq!(c.title, "Umsatz '26");
            assert_eq!(c.bounds, [0.1, 0.1, 0.5, 0.5]);
            assert_eq!((c.x, c.y, c.agg), (Some(0), Some(1), 0));
            assert_eq!(b.tables.len(), 1);
            assert_eq!(b.tables[0].name, "Umsatz");
            assert_eq!(b.tables[0].columns, ["Ort", "Wert"]);
            assert!(b.tables[0].rows.is_empty() && b.bindings.is_empty() && b.links.is_empty());
            let bytes = serde_json::to_vec(&b).unwrap();
            let serialized = String::from_utf8(bytes.clone()).unwrap();
            assert!(
                !serialized.contains("no data from filters")
                    && !serialized.contains("Ignored.SemanticModel")
            );
            b = serde_json::from_slice(&bytes).unwrap();
            let fresh = crate::import::parse("T", "Zeit;Wert;Ort\n1;2;Köln\n2;4;Köln").unwrap();
            crate::query::refresh(&mut b, 0, fresh).unwrap();
            let (rows, analysis) = b.analyse(&b.pages[0].charts[1], &b.masks(0));
            assert!(analysis.error.is_none());
            assert_eq!(rows, vec![("Köln".to_owned(), 6.)]);
        }
        assert_eq!(fs::read(&project).unwrap(), original);
    }

    #[test]
    fn unsafe_shortcut_targets_are_refused_without_loading_their_paths() {
        let p = Project::new("invalid");
        for bad in [
            "../escape",
            "..\\outside",
            "C:\\temp",
            r"\\example\share",
            "//example/share",
            "https://example.invalid",
            "nul.Report",
            "COM1",
            "folder:stream",
            "",
        ] {
            let path = p.write("bad.pbip", json!({"artifacts":[{"report":{"path":bad}}]}));
            assert_eq!(import(&path).unwrap_err(), unsafe_path());
        }
        let legacy = p.write("report.json", json!({"sections":[]}));
        assert!(import(&legacy).is_err());
        let ambiguous = p.write(
            "several.pbip",
            json!({"artifacts":[{"report":{"path":"a.Report"}},{"report":{"path":"b.Report"}}]}),
        );
        assert!(import(&ambiguous).is_err());
        let damaged = p.write("bad.pbip", json!({}));
        fs::write(&damaged, b"{").unwrap();
        assert!(import(&damaged).is_err());
        fs::write(&damaged, vec![b' '; (2 << 20) + 1]).unwrap();
        assert_eq!(import(&damaged).unwrap_err(), limit());
    }

    #[test]
    fn unresolved_dax_stays_unbound_hidden_and_unknown_visuals_are_skipped() {
        let mut b = Book::default();
        let mut importer = Layout::default();
        let mut v = visual(
            "card",
            json!({"Values":{"projections":[{"field":{"Measure":{"Property":"Net revenue","Expression":{"SourceRef":{"Entity":"Sales"}}}}}]}}),
        );
        v["position"] = json!({"x":-4,"y":719,"width":1,"height":1});
        let c = importer.chart(&mut b, &v, 1280., 720.).unwrap().unwrap();
        assert!(c.options.needs_value && c.title.contains("Net revenue"));
        assert!(b.tables.is_empty() && c.y.is_none());
        assert_eq!(importer.measures, 1);
        assert_eq!(importer.unbound, 1);
        assert_eq!(importer.adjusted, 1);
        b.pages[0].charts.push(c);
        b.validate().unwrap();
        v["isHidden"] = json!(true);
        assert!(importer.chart(&mut b, &v, 1280., 720.).unwrap().is_none());
        assert!(importer
            .chart(&mut b, &visual("pythonVisual", json!({})), 1280., 720.)
            .unwrap()
            .is_none());
    }

    #[test]
    fn matrix_combo_slicer_and_map_use_specific_field_roles() {
        let mut b = Book::default();
        let mut importer = Layout::default();
        let role = |name: &str| json!({"projections":[{"field":column("Data",name)}]});
        let measure = |name: &str| json!({"projections":[{"field":{"Aggregation":{"Function":1,"Expression":column("Data",name)}}}]});
        let visuals = [
            (
                "pivotTable",
                MATRIX,
                json!({"Rows":role("City"),"Columns":role("Year"),"Values":measure("Revenue")}),
            ),
            (
                "lineClusteredColumnComboChart",
                COMBO,
                json!({"Category":role("City"),"Y":measure("Revenue"),"Y2":measure("Sales")}),
            ),
            ("slicer", SLICER, json!({"Values":role("City")})),
            (
                "map",
                GEO,
                json!({"Category":role("City"),"Longitude":role("Lon"),"Latitude":role("Lat"),"Size":measure("Revenue")}),
            ),
        ];
        for (kind, mode, state) in visuals {
            let chart = importer
                .chart(&mut b, &visual(kind, state), 1280., 720.)
                .unwrap()
                .unwrap();
            let columns = &b.tables[chart.table].columns;
            assert_eq!(chart.options.mode, mode);
            assert_eq!(
                columns[chart.x.unwrap()],
                if mode == GEO { "Lon" } else { "City" }
            );
            if mode == GEO {
                assert_eq!(columns[chart.y.unwrap()], "Lat");
            }
            if mode == MATRIX || mode == COMBO {
                assert_eq!(
                    columns[chart.options.detail.unwrap()],
                    if mode == MATRIX { "Year" } else { "Sales" }
                );
                assert_eq!(chart.agg, 1);
            }
            b.pages[0].charts.push(chart);
        }
        b.validate().unwrap();
        assert_eq!(importer.ignored_fields, 2);
        assert_eq!(importer.unbound, 0);
    }

    #[test]
    fn relationship_fields_and_aggregations_preserve_distinct_roles() {
        let mut b = Book::default();
        let mut importer = Layout::default();
        for (func, expected) in [
            (0, 0),
            (1, 1),
            (2, 9),
            (3, 3),
            (4, 4),
            (5, 5),
            (6, 6),
            (7, 7),
            (8, 8),
        ] {
            let v = visual(
                "lineChart",
                json!({
                    "Category":{"projections":[{"field":column("Store","City")}]},
                    "Y":{"projections":[{"field":{"Aggregation":{"Expression":column("Order","Value"),"Function":func}}}]}
                }),
            );
            let c = importer.chart(&mut b, &v, 1280., 720.).unwrap().unwrap();
            assert_eq!(c.agg, expected);
            assert_eq!(b.tables[c.axis_table()].name, "Store");
            assert_eq!(b.tables[c.table].name, "Order");
            assert_eq!(b.tables.len(), 2);
            assert!(b.links.is_empty());
        }
    }
}
