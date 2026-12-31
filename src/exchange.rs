//! Native Power BI interchange. The default exporter remains results-only.
//! Model export is an explicit opt-in because it contains all imported rows.
use super::*;
use std::collections::{BTreeMap, HashSet};
use std::io::Write;

fn incompatible() -> String {
    tr("Modell nicht übertragbar. Bitte eindeutige Namen und Schlüssel sowie die Feldbelegung prüfen. Alternativ die Ergebnisausgabe wählen.",
    "This model cannot be transferred. Check unique names, lookup keys and field bindings, or use the results export.").into()
}
fn no_data() -> String {
    tr("Keine unterstützten eingebetteten InsightCraft-Daten. Für fremde Projekte den Strukturimport verwenden.",
       "No supported embedded InsightCraft data. Use structure import for third-party projects.").into()
}
fn valid_name(s: &str) -> bool {
    !s.trim().is_empty()
        && s.trim() == s
        && s.chars().count() <= 100
        && !s
            .chars()
            .any(|c| c.is_control() || "[]{}\\/:*?\"<>|".contains(c))
}
fn normal_dax(expr: &str) -> String {
    // Convert argument delimiters, leaving string literals and quoted identifiers intact.
    let mut scope = None;
    let mut result = String::new();
    for c in expr.trim().trim_start_matches('=').chars() {
        if scope == Some(c) {
            scope = None
        } else if scope.is_none() {
            match c {
                '[' => scope = Some(']'),
                '\'' | '"' => scope = Some(c),
                ';' => {
                    result.push(',');
                    continue;
                }
                _ => {}
            }
        }
        result.push(c)
    }
    result
}
fn from_base64(data: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::with_capacity(data.len() / 4 * 3);
    if !data.len().is_multiple_of(4) {
        return Err(no_data());
    }
    for group in data.as_bytes().as_chunks::<4>().0 {
        let mut bits = 0_u32;
        for &c in group {
            bits = bits * 64
                + u32::from(match c {
                    b'A'..=b'Z' => c - b'A',
                    b'a'..=b'z' => c - b'a' + 26,
                    b'0'..=b'9' => c - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    b'=' => 0,
                    _ => return Err(no_data()),
                });
        }
        bytes.push((bits >> 16) as u8);
        if group[2] != b'=' {
            bytes.push((bits >> 8) as u8);
        }
        if group[3] != b'=' {
            bytes.push(bits as u8);
        }
    }
    if base64(&bytes) != data {
        return Err(no_data());
    }
    Ok(bytes)
}
const PREFIX: &str = "    IC = Json.Document(Binary.FromText(\"";
const SUFFIX: &str = "\", BinaryEncoding.Base64)),";
fn expression(encoded: &str) -> Vec<String> {
    vec!["let".into(),format!("{PREFIX}{encoded}{SUFFIX}"),
        "    Convert = (r) => List.Transform(List.Positions(IC{0}), (i) => if IC{2}{i} then (if r{i} = \"\" then null else Number.FromText(Text.Replace(Text.Trim(r{i}), \",\", \".\"), \"en-US\")) else r{i}),".into(),
        "    Source = Table.FromRows(List.Transform(IC{1}, Convert), IC{0}),".into(),
        "    Types = List.Transform(List.Positions(IC{0}), (i) => { IC{0}{i}, if IC{2}{i} then type number else type text })".into(),
        "in".into(),
        "    Table.TransformColumnTypes(Source, Types, \"en-US\")".into()]
}
fn as_number(v: &str) -> bool {
    let t = v.trim().trim_start_matches(['-', '+']);
    !t.is_empty()
        && !(t.starts_with('0') && t.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
        && v.chars().filter(char::is_ascii_digit).count() <= 15
        && v.trim()
            .replace(',', ".")
            .parse::<f64>()
            .is_ok_and(f64::is_finite)
}
fn model_table(book: &Book, index: usize) -> Result<Value, String> {
    let t = &book.tables[index];
    if t.rows.len() > 250_000 || t.rows.len().saturating_mul(t.columns.len()) > 4_000_000 {
        return Err(limit());
    }
    let mut numbers = Vec::new();
    let mut columns = Vec::new();
    let mut names = HashSet::new();
    for (i, name) in t.columns.iter().enumerate() {
        if !valid_name(name) || !names.insert(name.to_lowercase()) {
            return Err(incompatible());
        }
        let mut numeric = !book
            .links
            .iter()
            .any(|l| (l.from == index && l.key == i) || (l.to == index && l.foreign == i));
        let mut populated = false;
        if numeric {
            for row in &t.rows {
                let v = &row[i];
                if v.is_empty() {
                    continue;
                }
                populated = true;
                if !as_number(v) {
                    numeric = false;
                    break;
                }
            }
        }
        numeric &= populated;
        numbers.push(numeric);
        columns.push(
            json!({"name":name,"sourceColumn":name,"dataType":if numeric{"double"}else{"string"},
            "summarizeBy":if numeric{"sum"}else{"none"}}),
        );
    }
    // Values, including column names, never become executable M syntax.
    let raw = serde_json::to_vec(&(&t.columns, &t.rows, &numbers)).map_err(|e| e.to_string())?;
    if raw.len() > 32 << 20 {
        return Err(limit());
    }
    let code = expression(&base64(&raw));
    let measures = book
        .measures
        .iter()
        .filter(|m| m.table == index)
        .map(|m| json!({"name":m.name,"expression":normal_dax(&m.expression)}))
        .collect::<Vec<_>>();
    Ok(
        json!({"name":t.name,"columns":columns,"measures":measures,"partitions":[
            {"name":t.name,"mode":"import","source":{"type":"m","expression":code}}
        ]}),
    )
}
fn validate_names(book: &Book) -> Result<(), String> {
    if book.links.iter().any(|l| l.inactive || l.both || l.many) {
        return Err(tr("Der externe Modellexport unterstützt aktive, einseitige 1:n-Beziehungen. Das lokale Modell als .icraft sichern.","External model export supports active, one-way 1:n relationships. Save the local model as .icraft.").into());
    }
    if book.tables.is_empty() || book.tables.len() > 256 || book.links.len() > 2048 {
        return Err(incompatible());
    }
    let mut names = HashSet::new();
    for t in &book.tables {
        if !valid_name(&t.name)
            || t.name.starts_with("LocalDateTable_")
            || t.name.starts_with("DateTableTemplate_")
            || !names.insert(t.name.to_lowercase())
            || t.columns.len() > 512
        {
            return Err(incompatible());
        }
    }
    names.clear();
    for m in &book.measures {
        if !valid_name(&m.name) || !names.insert(m.name.to_lowercase()) {
            return Err(incompatible());
        }
    }
    Ok(())
}
fn col(table: &str, field: &str) -> Value {
    json!({"Column":{"Expression":{"SourceRef":{"Entity":table}},"Property":field}})
}
fn field(book: &Book, t: usize, k: Option<usize>, agg: Option<usize>) -> Result<Value, String> {
    let table = &book.tables[t];
    let label = table
        .columns
        .get(k.ok_or_else(incompatible)?)
        .ok_or_else(incompatible)?;
    let c = col(&table.name, label);
    let name = format!("{}.{label}", table.name);
    Ok(if let Some(a) = agg {
        // The Power BI function 2 is a distinct count. Row counts require
        // COUNTROWS, which the secondary axis cannot currently restore.
        if a == 2 {
            return Err(tr(
                "Für die zweite Achse eine andere Aggregation als Zeilenanzahl wählen.",
                "Select a different aggregation than row count for the secondary axis.",
            )
            .into());
        }
        let f = if a == 9 { 2 } else { a };
        let prefix = [
            "Sum",
            "Avg",
            "Count",
            "Min",
            "Max",
            "CountNonNull",
            "Median",
            "StandardDeviation",
            "Variance",
        ][f];
        json!({"field":{"Aggregation":{"Expression":c,"Function":f}},"queryRef":format!("{prefix}({name})")})
    } else {
        json!({"field":c,"queryRef":name})
    })
}
fn metric(
    book: &Book,
    c: &Chart,
    tables: &mut [Value],
    thin: bool,
    tag: &str,
) -> Result<Value, String> {
    if c.options.measure.trim().is_empty() && c.agg != 2 {
        return field(book, c.table, c.y, Some(c.agg));
    }
    let table = &book.tables[c.table];
    let expression = c.options.measure.trim();
    let name = if let Some(m) = book.measures.iter().find(|m| {
        m.table == c.table
            && format!("[{}]", m.name.replace(']', "]]")).eq_ignore_ascii_case(expression)
    }) {
        m.name.clone()
    } else {
        if thin {
            return Err(tr("Für die Live-PBIX nur benannte Kennzahlen des Zielmodells oder aggregierte Spalten verwenden.","Use only existing target measures or aggregated columns for a live PBIX.").into());
        }
        let expr = if expression.is_empty() {
            format!("COUNTROWS('{}')", table.name.replace('\'', "''"))
        } else {
            normal_dax(expression)
        };
        let name = format!("IC_Metric_{tag}");
        if book
            .measures
            .iter()
            .any(|m| m.name.eq_ignore_ascii_case(&name))
        {
            return Err(incompatible());
        }
        let mut check = book.clone();
        check.set_measure(c.table, &name, &expr)?;
        tables[c.table]["measures"]
            .as_array_mut()
            .ok_or_else(incompatible)?
            .push(json!({"name":name,"expression":expr}));
        name
    };
    Ok(
        json!({"field":{"Measure":{"Expression":{"SourceRef":{"Entity":table.name}},"Property":name}},
        "queryRef":format!("{}.{name}",table.name)}),
    )
}
fn set(state: &mut Value, role: &str, fields: Vec<Value>) {
    state[role] = json!({"projections":fields});
}
fn binding(
    book: &Book,
    c: &Chart,
    tables: &mut [Value],
    thin: bool,
    tag: &str,
) -> Result<Value, String> {
    if c.kind == Kind::Text {
        if c.title.trim().is_empty() || c.title.len() > 16_384 {
            return Err(incompatible());
        }
        let lines: Vec<_> = c
            .title
            .lines()
            .map(|t| json!({"textRuns":[{"value":t}]}))
            .collect();
        return Ok(
            json!({"visualType":"textbox","objects":{"general":[{"properties":{"paragraphs":lines}}]}}),
        );
    }
    if c.options.period != 0 || c.options.needs_value || book.tables.get(c.table).is_none() {
        return Err(tr("Für den Modelltransfer die Original-Datumsebene und vollständig belegte Visuals wählen.","Select original date granularity and fully bound visuals for model transfer.").into());
    }
    let mut q = json!({});
    let category = || field(book, c.axis_table(), c.x, None);
    let ty = match c.options.mode {
        WATERFALL | STACKED | STACKED_PERCENT => {
            set(&mut q, "Category", vec![category()?]);
            set(&mut q, "Y", vec![metric(book, c, tables, thin, tag)?]);
            if c.options.mode == WATERFALL {
                "waterfallChart"
            } else {
                set(
                    &mut q,
                    "Series",
                    vec![field(book, c.table, c.options.detail, None)?],
                );
                if c.options.mode == STACKED {
                    "columnChart"
                } else {
                    "hundredPercentStackedColumnChart"
                }
            }
        }
        GAUGE | KPI => {
            let kpi = c.options.mode == KPI;
            if kpi {
                set(&mut q, "TrendLine", vec![category()?]);
            }
            set(
                &mut q,
                if kpi { "Indicator" } else { "Y" },
                vec![metric(book, c, tables, thin, tag)?],
            );
            if let Some(target) = c.options.target.filter(|_| !thin) {
                let name = format!("IC_Target_{tag}");
                if book
                    .measures
                    .iter()
                    .any(|m| m.name.eq_ignore_ascii_case(&name))
                {
                    return Err(incompatible());
                }
                let table = &book.tables[c.table].name;
                tables[c.table]["measures"]
                    .as_array_mut()
                    .ok_or_else(incompatible)?
                    .push(json!({"name":name,"expression":target.to_string()}));
                let goal = json!({"field":{"Measure":{"Expression":{"SourceRef":{"Entity":table}},"Property":name}},
                               "queryRef":format!("{table}.{name}")});
                set(
                    &mut q,
                    if kpi { "Goals" } else { "TargetValue" },
                    vec![goal],
                );
            }
            if kpi {
                "kpi"
            } else {
                "gauge"
            }
        }
        SLICER => {
            set(&mut q, "Values", vec![category()?]);
            "slicer"
        }
        GEO => {
            set(&mut q, "Longitude", vec![category()?]);
            set(&mut q, "Latitude", vec![field(book, c.table, c.y, None)?]);
            "map"
        }
        MATRIX => {
            set(&mut q, "Rows", vec![category()?]);
            set(
                &mut q,
                "Columns",
                vec![field(book, c.table, c.options.detail, None)?],
            );
            set(&mut q, "Values", vec![metric(book, c, tables, thin, tag)?]);
            "pivotTable"
        }
        COMBO => {
            set(&mut q, "Category", vec![category()?]);
            set(&mut q, "Y", vec![metric(book, c, tables, thin, tag)?]);
            set(
                &mut q,
                "Y2",
                vec![field(
                    book,
                    c.table,
                    c.options.detail,
                    Some(c.options.agg2),
                )?],
            );
            "lineClusteredColumnComboChart"
        }
        _ if c.kind == Kind::Scatter && c.options.raw_points => {
            set(&mut q, "X", vec![category()?]);
            set(&mut q, "Y", vec![field(book, c.table, c.y, None)?]);
            "scatterChart"
        }
        _ => {
            let value = metric(book, c, tables, thin, tag)?;
            match c.kind {
                Kind::Table => {
                    let mut values = Vec::new();
                    if c.x.is_some() {
                        values.push(category()?)
                    }
                    values.push(value);
                    set(&mut q, "Values", values);
                    "tableEx"
                }
                Kind::Card => {
                    set(&mut q, "Values", vec![value]);
                    "card"
                }
                Kind::Treemap => {
                    set(&mut q, "Group", vec![category()?]);
                    set(&mut q, "Values", vec![value]);
                    "treemap"
                }
                _ => {
                    if c.x.is_some() {
                        set(
                            &mut q,
                            if c.kind == Kind::Scatter {
                                "X"
                            } else {
                                "Category"
                            },
                            vec![category()?],
                        )
                    }
                    set(&mut q, "Y", vec![value]);
                    match c.kind {
                        Kind::Bar => "clusteredBarChart",
                        Kind::Column => "clusteredColumnChart",
                        Kind::Area => "areaChart",
                        Kind::Line => "lineChart",
                        Kind::Pie => "pieChart",
                        Kind::Ring => "donutChart",
                        Kind::Funnel => "funnel",
                        Kind::Scatter => "scatterChart",
                        _ => return Err(incompatible()),
                    }
                }
            }
        }
    };
    let title = format!("'{}'", c.heading(book).replace('\'', "''"));
    Ok(json!({"visualType":ty,"query":{"queryState":q},
        "visualContainerObjects":{"title":[{"properties":{"show":{"expr":{"Literal":{"Value":"true"}}},"text":{"expr":{"Literal":{"Value":title}}}}}]}}))
}

pub(super) struct Native {
    pub schema: Value,
    pub visuals: Vec<Vec<Value>>,
    pub filters: Vec<Vec<Value>>,
}
fn filters(book: &Book, p: &Page, tables: &[Value]) -> Result<Vec<Value>, String> {
    let mut result = Vec::new();
    for (i, filter) in p.filters.iter().enumerate() {
        let t = &book.tables[filter.table];
        let field = &t.columns[filter.col];
        let numeric = tables
            .get(filter.table)
            .is_some_and(|v| v["columns"][filter.col]["dataType"] == "double");
        let text = if numeric {
            format!("{}D", number(&filter.term).ok_or_else(incompatible)?)
        } else {
            format!("'{}'", filter.term.replace('\'', "''"))
        };
        let op=match filter.op {0=>0,2 if numeric=>1,3 if numeric=>3,11 if numeric=>0,
            _=>return Err(tr("Modelltransfer unterstützt Gleichheit und numerische Größer-/Kleiner-Filter. Für andere Filter den Ergebnisexport wählen.",
                "Model transfer supports equality and numeric above/below filters. Use results export for other filters.").into())};
        let condition = json!({"Comparison":{"ComparisonKind":op,"Left":{"Column":{"Expression":{"SourceRef":{"Source":"s"}},"Property":field}},"Right":{"Literal":{"Value":text}}}});
        result.push(json!({"name":format!("{:020x}",i+1),"field":col(&t.name,field),"type":"Advanced",
            "filter":{"Version":2,"From":[{"Name":"s","Entity":t.name,"Type":0}],"Where":[{"Condition":condition}]}}));
    }
    Ok(result)
}
impl Native {
    fn new(book: &Book, thin: bool) -> Result<Self, String> {
        book.validate()?;
        validate_names(book)?;
        if book.pages.len() > 256
            || book.pages.iter().any(|p| p.charts.len() > 512)
            || book.pages.iter().map(|p| p.charts.len()).sum::<usize>() > 1024
        {
            return Err(limit());
        }
        if book.pages.iter().any(|p| {
            p.name.trim().is_empty()
                || p.name.trim() != p.name
                || p.name.contains('\0')
                || p.name.len() > 4096
        }) {
            return Err(incompatible());
        }
        let mut tables = Vec::new();
        let mut relationships = Vec::new();
        if !thin {
            let mut size = 0;
            for i in 0..book.tables.len() {
                let table = model_table(book, i)?;
                size += table.to_string().len();
                if size > 48 << 20 {
                    return Err(limit());
                }
                tables.push(table);
            }
            for (i, l) in book.links.iter().enumerate() {
                let (one, many) = (&book.tables[l.from], &book.tables[l.to]);
                let mut keys = HashSet::new();
                if one
                    .rows
                    .iter()
                    .any(|r| !keys.insert(r[l.key].to_lowercase()))
                {
                    return Err(incompatible());
                }
                relationships.push(json!({"name":format!("Relationship_{i}"),"fromTable":many.name,"fromColumn":many.columns[l.foreign],"toTable":one.name,"toColumn":one.columns[l.key],"crossFilteringBehavior":"oneDirection"}));
            }
        }
        let mut visuals = Vec::new();
        let mut conditions = Vec::new();
        for (i, p) in book.pages.iter().enumerate() {
            let mut items = Vec::new();
            for (j, c) in p.charts.iter().enumerate() {
                items.push(binding(
                    book,
                    c,
                    &mut tables,
                    thin,
                    &format!("{}_{}", i + 1, j + 1),
                )?);
            }
            conditions.push(filters(book, p, &tables)?);
            visuals.push(items);
        }
        // Include generated COUNTROWS and inline metrics in the model limit.
        if tables
            .iter()
            .filter_map(|t| t["measures"].as_array())
            .map(Vec::len)
            .sum::<usize>()
            > 256
        {
            return Err(incompatible());
        }
        let saved = book
            .pages
            .iter()
            .map(|p| (&p.name, &p.filters, &p.bookmarks))
            .collect::<Vec<_>>();
        let views = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
        let styles = book
            .pages
            .iter()
            .map(|page| {
                page.charts
                    .iter()
                    .map(|c| {
                        (
                            c.color,
                            c.labels,
                            c.order,
                            c.options.conditional,
                            c.options.threshold,
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let styles = serde_json::to_string(&styles).map_err(|e| e.to_string())?;
        let modes = book
            .pages
            .iter()
            .map(|p| {
                p.charts
                    .iter()
                    .map(|c| (c.options.mode, c.options.target))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let schema = json!({"name":"InsightCraft","compatibilityLevel":1567,"model":{"annotations":[
            {"name":"InsightCraft_VisualModes","value":serde_json::to_string(&modes).map_err(|_|limit())?},
            {"name":"InsightCraft_PageFilters","value":views},
            {"name":"InsightCraft_VisualStyles","value":styles}
        ],"culture":"en-US","sourceQueryCulture":"en-US","defaultPowerBIDataSourceVersion":"powerBI_V3","tables":tables,"relationships":relationships}});
        if serde_json::to_vec_pretty(&schema)
            .map_err(|_| limit())?
            .len()
            > 48 << 20
        {
            return Err(limit());
        }
        Ok(Self {
            schema,
            visuals,
            filters: conditions,
        })
    }
}
pub fn model(book: &Book) -> Result<Project, String> {
    let book = &book.visible_report();
    build_inner(book, Some(Native::new(book, false)?))
}

// Build a legacy prototype query from the same field bindings as the PBIR writer.
fn legacy_config(visual: &Value, name: &str, pos: &Value) -> Result<Value, String> {
    let mut projections = json!({});
    let mut select = Vec::new();
    let mut sources = BTreeMap::new();
    if let Some(state) = visual["query"]["queryState"].as_object() {
        for (role, bucket) in state {
            let mut fields = Vec::new();
            for entry in bucket["projections"].as_array().ok_or_else(incompatible)? {
                let mut field = entry["field"].clone();
                let base = if field.get("Aggregation").is_some() {
                    &mut field["Aggregation"]["Expression"]
                } else {
                    &mut field
                };
                let key = if base.get("Column").is_some() {
                    "Column"
                } else {
                    "Measure"
                };
                let reference = &mut base[key]["Expression"]["SourceRef"];
                let entity = reference["Entity"]
                    .as_str()
                    .ok_or_else(incompatible)?
                    .to_owned();
                let alias = format!("s{}", sources.len());
                let source = sources.entry(entity).or_insert(alias);
                *reference = json!({"Source":source});
                field["Name"] = entry["queryRef"].clone();
                if !select.contains(&field) {
                    select.push(field)
                }
                fields.push(json!({"queryRef":entry["queryRef"]}));
            }
            projections[role] = Value::Array(fields);
        }
    }
    let mut single = json!({"visualType":visual["visualType"]});
    if !select.is_empty() {
        let from: Vec<_> = sources
            .into_iter()
            .map(|(entity, name)| json!({"Name":name,"Entity":entity,"Type":0}))
            .collect();
        single["projections"] = projections;
        single["prototypeQuery"] = json!({"Version":2,"From":from,"Select":select});
    }
    for (old, new) in [
        ("objects", "objects"),
        ("visualContainerObjects", "vcObjects"),
    ] {
        if let Some(value) = visual.get(old) {
            single[new] = value.clone()
        }
    }
    Ok(json!({"name":name,"layouts":[{"id":0,"position":pos}],"singleVisual":single}))
}
fn legacy_layout(book: &Book, native: &Native) -> Result<Value, String> {
    let mut pages = Vec::new();
    for (i, p) in book.pages.iter().enumerate() {
        let (w, h) = p.dimensions();
        let mut visuals = Vec::new();
        for (n, c) in p.charts.iter().enumerate() {
            let name = format!("{:010x}{:010x}", i + 1, n + 1);
            let [x, y, a, b] = c.bounds;
            let mut pos =
                json!({"x":x*w,"y":y*h,"width":a*w,"height":b*h,"z":n*1000,"tabOrder":n*1000});
            let cfg = legacy_config(&native.visuals[i][n], &name, &pos)?;
            pos["config"] = json!(cfg.to_string());
            pos["filters"] = json!("[]");
            visuals.push(pos);
        }
        let mut filters = native.filters[i].clone();
        for item in &mut filters {
            item["expression"] = item.as_object_mut().unwrap().remove("field").unwrap();
        }
        pages.push(json!({"name":format!("ReportSection{:020x}",i+1),"displayName":p.name,"ordinal":i,"width":w,"height":h,"displayOption":1,"config":"{}","filters":json!(filters).to_string(),"visualContainers":visuals}));
    }
    Ok(
        json!({"id":0,"sections":pages,"pods":[],"config":json!({"version":"5.55","activeSectionIndex":0}).to_string(),"resourcePackages":[],"layoutOptimization":0}),
    )
}
fn utf16(value: &str) -> Vec<u8> {
    value.encode_utf16().flat_map(u16::to_le_bytes).collect()
}
fn part(zip: &mut xlsx::Archive, name: &str, bytes: &[u8]) -> Result<(), String> {
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(bytes).map_err(|e| e.to_string())?;
    let payload = encoder.finish().map_err(|e| e.to_string())?;
    zip.part(name, &payload, &crc, 8);
    Ok(())
}
fn live_error() -> String {
    tr("Eine eigene Thin-PBIX mit einer einzelnen unterstützten Power-BI-Liveverbindung ohne Anmeldedaten auswählen.",
       "Choose your own thin PBIX with one supported Power BI live connection and no stored credentials.").into()
}
fn guid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
fn live_connection(data: &Value) -> Result<Value, String> {
    // Build an allowlisted connection. Do not copy connection strings, report IDs,
    // service accounts, authentication tokens or arbitrary remote endpoints.
    let [item] = data["Connections"]
        .as_array()
        .ok_or_else(live_error)?
        .as_slice()
    else {
        return Err(live_error());
    };
    let catalog = item["PbiModelDatabaseName"]
        .as_str()
        .filter(|s| guid(s))
        .ok_or_else(live_error)?;
    let id = item["PbiServiceModelId"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or_else(live_error)?;
    let host = item["PbiModelVirtualServerName"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes()
                    .all(|x| x.is_ascii_alphanumeric() || b"_-.".contains(&x))
        })
        .ok_or_else(live_error)?;
    if item["ConnectionType"] != "pbiServiceLive" {
        return Err(live_error());
    }
    let mut out = json!({"Name":"EntityDataSource","ConnectionType":"pbiServiceLive","PbiServiceModelId":id,"PbiModelVirtualServerName":host,
        "PbiModelDatabaseName":catalog,"ConnectionString":format!("Data Source=pbiazure://api.powerbi.com;Initial Catalog={catalog};Identity Provider=\"https://login.microsoftonline.com/common, https://analysis.windows.net/powerbi/api, 7f67af8a-fedc-4b08-8b4e-37c4d127b6cf\"")});
    if let Some(group) = item["PbiServiceGroupId"].as_str().filter(|s| guid(s)) {
        out["PbiServiceGroupId"] = json!(group)
    }
    Ok(json!({"Version":1,"Connections":[out]}))
}
pub fn package(book: &Book, reference: Option<&Path>) -> Result<Vec<u8>, String> {
    let book = &book.visible_report();
    let thin = reference.is_some();
    let native = Native::new(book, thin)?;
    let mut zip = xlsx::Archive::default();
    let (name, payload) = if let Some(source) = reference {
        if !local(source) || !extension(source, "pbix") {
            return Err(live_error());
        }
        let connection = live_connection(
            &migration::embedded(
                &std::path::absolute(source).map_err(|_| live_error())?,
                true,
            )
            .map_err(|_| live_error())?,
        )?;
        ("Connections", connection.to_string().into_bytes())
    } else {
        ("DataModelSchema", utf16(&native.schema.to_string()))
    };
    let report = utf16(&legacy_layout(book, &native)?.to_string());
    if report.len() > 32 << 20
        || payload.len() > 48 << 20
        || report.len() + payload.len() > 64 << 20
    {
        return Err(limit());
    }
    let types = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/Version" ContentType=""/><Override PartName="/{name}" ContentType=""/><Override PartName="/Report/Layout" ContentType=""/><Override PartName="/Settings" ContentType="application/json"/><Override PartName="/Metadata" ContentType="application/json"/></Types>"#
    );
    part(&mut zip, "Version", &utf16("1.25"))?;
    part(&mut zip, "[Content_Types].xml", types.as_bytes())?;
    part(&mut zip, name, &payload)?;
    part(&mut zip, "Report/Layout", &report)?;
    part(&mut zip,"Settings",&utf16(&json!({"Version":1,"ReportSettings":{},"QueriesSettings":{"TypeDetectionEnabled":false,"RelationshipImportEnabled":false}}).to_string()))?;
    part(
        &mut zip,
        "Metadata",
        &utf16(&json!({"Version":5,"AutoCreatedRelationships":[]}).to_string()),
    )?;
    zip.finish().map_err(|_| limit())
}

type Cells = (Vec<String>, Vec<Vec<String>>, Vec<bool>);
fn decode_rows(table: &Value, columns: &[String]) -> Result<Vec<Vec<String>>, String> {
    let [part] = table["partitions"]
        .as_array()
        .ok_or_else(no_data)?
        .as_slice()
    else {
        return Err(no_data());
    };
    let code = &part["source"]["expression"];
    let data = code[1]
        .as_str()
        .and_then(|line| line.strip_prefix(PREFIX))
        .and_then(|s| s.strip_suffix(SUFFIX))
        .ok_or_else(no_data)?;
    // Only decode the fixed data literal emitted by this program. Never evaluate external M.
    if part["mode"] != "import" || part["source"]["type"] != "m" || *code != json!(expression(data))
    {
        return Err(no_data());
    }
    let (names, rows, types): Cells =
        serde_json::from_slice(&from_base64(data)?).map_err(|_| no_data())?;
    let fields = table["columns"].as_array().ok_or_else(no_data)?;
    if names != columns
        || types.len() != names.len()
        || fields.len() != names.len()
        || fields.iter().enumerate().any(|(i, f)| {
            f["name"] != names[i]
                || f["sourceColumn"] != names[i]
                || f["isHidden"] == true
                || f["dataType"] != if types[i] { "double" } else { "string" }
        })
        || rows.len() > 250_000
        || rows.len().saturating_mul(names.len()) > 4_000_000
        || rows.iter().any(|r| r.len() != names.len())
    {
        return Err(no_data());
    }
    Ok(rows)
}
pub fn restore(path: &Path) -> Result<Book, String> {
    if !local(path) || !(extension(path, "pbip") || extension(path, "pbit")) {
        return Err(no_data());
    }
    let path = std::path::absolute(path).map_err(|_| no_data())?;
    let (mut book, _) = migration::import(&path)?;
    let schema = migration::embedded(&path, false)?;
    restore_model(&mut book, &schema["model"])?;
    book.version = 3;
    book.validate()?;
    Ok(book)
}

fn restore_model(book: &mut Book, model: &Value) -> Result<(), String> {
    // The structure importer tolerates unsupported metadata. A data restore
    // must not silently lose a relationship, formula or active filter.
    let tables = model["tables"].as_array().ok_or_else(no_data)?;
    let links = model["relationships"].as_array().ok_or_else(no_data)?;
    if tables.is_empty()
        || tables.len() != book.tables.len()
        || links.len() != book.links.len()
        || model.get("roles").is_some()
        || book
            .pages
            .iter()
            .flat_map(|p| &p.charts)
            .any(|c| c.options.needs_value)
    {
        return Err(no_data());
    }
    validate_names(book)?;
    for (i, (t, table)) in book.tables.iter_mut().zip(tables).enumerate() {
        let measures = table["measures"].as_array().ok_or_else(no_data)?;
        if table["name"] != t.name
            || table["isHidden"] == true
            || measures.len() != book.measures.iter().filter(|m| m.table == i).count()
            || measures.iter().any(|v| {
                v["isHidden"] == true
                    || !book.measures.iter().any(|m| {
                        m.table == i
                            && v["name"] == m.name
                            && v["expression"].as_str().map(str::trim)
                                == Some(m.expression.as_str())
                    })
            })
        {
            return Err(no_data());
        }
        let rows = decode_rows(table, &t.columns)?;
        Arc::make_mut(t).rows = rows;
    }
    // A project may point to a different structural model. Match the fixed
    // embedded model to the parsed relationship endpoints before using it.
    let mut checked = HashSet::new();
    for (link, saved) in book.links.iter().zip(links) {
        let one = &book.tables[link.from];
        let many = &book.tables[link.to];
        if saved["toTable"] != one.name
            || saved["toColumn"] != one.columns[link.key]
            || saved["fromTable"] != many.name
            || saved["fromColumn"] != many.columns[link.foreign]
            || saved["crossFilteringBehavior"] != "oneDirection"
            || saved["isActive"] == false
        {
            return Err(no_data());
        }
        if checked.insert((link.from, link.key)) {
            let mut keys = HashSet::new();
            if one
                .rows
                .iter()
                .any(|r| !keys.insert(r[link.key].to_lowercase()))
            {
                return Err(no_data());
            }
        }
    }
    apply_views(book, &model["annotations"])
}
pub fn apply_views(book: &mut Book, annotations: &Value) -> Result<(), String> {
    let annotations = annotations.as_array().ok_or_else(no_data)?;
    let annotation = |name: &str| {
        annotations
            .iter()
            .find(|f| f["name"] == name)
            .and_then(|f| f["value"].as_str())
            .ok_or_else(no_data)
    };
    if let Ok(raw) = annotation("InsightCraft_VisualModes") {
        let modes: Vec<Vec<(usize, Option<f64>)>> =
            serde_json::from_str(raw).map_err(|_| no_data())?;
        if modes.len() != book.pages.len() {
            return Err(no_data());
        }
        for (page, extras) in book.pages.iter_mut().zip(modes) {
            if page.charts.len() != extras.len() {
                return Err(no_data());
            }
            for (c, (mode, target)) in page.charts.iter_mut().zip(extras) {
                if mode != c.options.mode || target.is_some_and(|x| !x.is_finite()) {
                    return Err(no_data());
                }
                c.options.target = target;
            }
        }
    }
    type Views = Vec<(String, Vec<Filter>, Vec<Bookmark>)>;
    let values: Views =
        serde_json::from_str(annotation("InsightCraft_PageFilters")?).map_err(|_| no_data())?;
    type Styles = Vec<Vec<([u8; 3], bool, usize, bool, f64)>>;
    let styles: Styles =
        serde_json::from_str(annotation("InsightCraft_VisualStyles")?).map_err(|_| no_data())?;
    if values.len() != book.pages.len() || styles.len() != book.pages.len() {
        return Err(no_data());
    }
    for ((name, filters, bookmarks), (page, styles)) in
        values.into_iter().zip(book.pages.iter_mut().zip(styles))
    {
        if page.name != name || page.charts.len() != styles.len() {
            return Err(no_data());
        }
        page.filters = filters;
        page.bookmarks = bookmarks;
        for (c, style) in page.charts.iter_mut().zip(styles) {
            (
                c.color,
                c.labels,
                c.order,
                c.options.conditional,
                c.options.threshold,
            ) = style;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report() -> Book {
        let mut book = Book::default();
        book.add(Table {
            name: "Sales".into(),
            columns: vec!["City".into(), "Amount".into()],
            rows: vec![vec!["Köln".into(), "42".into()]],
        });
        let mut c = Chart::new(Kind::Bar, 0, Some(&book.tables[0]), 0);
        c.color = [12, 24, 48];
        c.labels = false;
        c.order = 2;
        c.options.conditional = true;
        c.options.threshold = 79.5;
        book.pages[0].charts.push(c);
        book
    }

    #[test]
    fn embedded_styles_and_sort_order_survive_template_import() {
        let mut book = report();
        book.set_measure(0, "Total", "= SUM([Amount])").unwrap();
        let data = package(&book, None).unwrap();
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("exchange-{}.pbit", std::process::id()));
        std::fs::write(&path, data).unwrap();
        let result = restore(&path);
        std::fs::remove_file(&path).unwrap();
        let result = result.unwrap();
        assert_eq!(result.tables, book.tables);
        let c = &result.pages[0].charts[0];
        assert_eq!(c.color, [12, 24, 48]);
        assert!(!c.labels);
        assert_eq!(c.order, 2);
        assert!(c.options.conditional);
        assert_eq!(c.options.threshold, 79.5);
    }

    #[test]
    fn embedded_extended_visuals_preserve_types_series_and_targets() {
        let mut book = report();
        Arc::make_mut(&mut book.tables[0])
            .columns
            .push("Team".into());
        Arc::make_mut(&mut book.tables[0]).rows[0].push("East".into());
        for (kind, mode) in [
            (Kind::Column, WATERFALL),
            (Kind::Card, GAUGE),
            (Kind::Line, KPI),
            (Kind::Column, STACKED),
            (Kind::Column, STACKED_PERCENT),
        ] {
            let mut c = Chart::new(kind, 0, Some(&book.tables[0]), 0);
            c.options.mode = mode;
            c.x = Some(0);
            c.y = Some(1);
            if matches!(mode, KPI | GAUGE) {
                c.options.target = Some(51.5);
            }
            if matches!(mode, STACKED | STACKED_PERCENT) {
                c.options.detail = Some(2);
            }
            book.pages[0].charts.push(c);
        }
        let data = package(&book, None).unwrap();
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("types-{}.pbit", std::process::id()));
        std::fs::write(&path, data).unwrap();
        let result = restore(&path);
        std::fs::remove_file(&path).unwrap();
        let loaded = result.unwrap();
        for (left, right) in book.pages[0].charts.iter().zip(&loaded.pages[0].charts) {
            assert_eq!(left.options.mode, right.options.mode);
            assert_eq!(left.options.target, right.options.target);
            assert_eq!(left.options.detail, right.options.detail);
            assert_eq!(left.y, right.y);
        }
    }

    #[test]
    fn embedded_import_rejects_partial_or_protected_model() {
        let book = report();
        let model = Native::new(&book, false).unwrap().schema["model"].clone();
        restore_model(&mut book.clone(), &model).unwrap();
        for (path, value) in [
            ("/annotations", json!([])),
            ("/tables/0/measures", json!([{"name":"unavailable"}])),
            ("/relationships", json!([{"isActive":false}])),
            ("/tables/0/columns/0/dataType", json!("double")),
        ] {
            let mut changed = model.clone();
            *changed.pointer_mut(path).unwrap() = value;
            assert!(restore_model(&mut book.clone(), &changed).is_err());
        }
        let mut protected = model;
        protected["roles"] = json!([{"name":"restricted"}]);
        assert!(restore_model(&mut book.clone(), &protected).is_err());
    }

    #[test]
    fn distinct_and_row_count_do_not_share_aggregation_id() {
        let mut book = report();
        let c = &mut book.pages[0].charts[0];
        c.options.mode = COMBO;
        c.options.detail = Some(1);
        c.options.agg2 = 2;
        assert!(Native::new(&book, false).is_err());
        book.pages[0].charts[0].options.agg2 = 9;
        let model = Native::new(&book, false).unwrap();
        assert_eq!(
            model.visuals[0][0]["query"]["queryState"]["Y2"]["projections"][0]["field"]
                ["Aggregation"]["Function"],
            2
        );
    }
}
