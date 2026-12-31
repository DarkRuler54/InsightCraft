//! Write PBIR and a local TMSL model. Only evaluated series enter the project.
//! Microsoft schemas: https://github.com/microsoft/json-schemas/tree/main/fabric
use crate::*;
#[path = "exchange.rs"]
mod exchange;
pub use exchange::{apply_views, model as build_model, package, restore};
use locale::tr;
use serde_json::{json, Value};

const ROOT: &str = "https://developer.microsoft.com/json-schemas/fabric";
const DEF: &str = "item/report/definition";

fn limit() -> String {
    tr("Projekt zu groß oder ohne Datenvisual. Bis zu 256 Seiten, 1.024 Visuals und 64 MiB je Projekt.",
       "Project too large or no data visual. Up to 256 pages, 1,024 visuals and 64 MiB per project.").into()
}
fn base64(bytes: &[u8]) -> String {
    const SET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i > chunk.len() {
                '='
            } else {
                SET[((n >> (18 - i * 6)) & 63) as usize] as char
            });
        }
    }
    out
}
fn data_model(t: &Table, entity: &str) -> Result<Value, String> {
    if t.columns.len() > 128 || t.rows.len() > 250_000 {
        return Err(limit());
    }
    let mut columns = Vec::new();
    let mut names = Vec::new();
    let mut types = Vec::new();
    for i in 0..t.columns.len() {
        let (name, ty, m) = if i == 0 {
            ("Category".to_string(), "string", "text")
        } else {
            (format!("Metric{i}"), "double", "number")
        };
        columns.push(json!({"name":name,"dataType":ty,"sourceColumn":name,"summarizeBy":if i==0 {"none"}else{"sum"}}));
        names.push(format!("\"{name}\""));
        types.push(format!("{{\"{name}\", type {m}}}"));
    }
    // Never interpolate a title, field name, expression or raw cell into an M expression.
    let mut rows = Vec::new();
    for r in &t.rows {
        if r.len() != columns.len() {
            return Err(limit());
        }
        let mut row = vec![Value::String(r[0].clone())];
        for v in &r[1..] {
            row.push(if v.is_empty() {
                Value::Null
            } else {
                Value::Number(
                    serde_json::Number::from_f64(
                        v.replace(',', ".").parse::<f64>().map_err(|_| limit())?,
                    )
                    .ok_or_else(limit)?,
                )
            });
        }
        rows.push(row);
    }
    let bytes = serde_json::to_vec(&rows).map_err(|e| e.to_string())?;
    if bytes.len() > 48 * 1024 * 1024 {
        return Err(limit());
    }
    let data = base64(&bytes);
    let expression = vec![
        "let".to_string(),
        format!("    Rows = Json.Document(Binary.FromText(\"{data}\", BinaryEncoding.Base64)),"),
        format!("    Data = Table.FromRows(Rows, {{{}}})", names.join(", ")),
        "in".into(),
        format!(
            "    Table.TransformColumnTypes(Data, {{{}}}, \"en-US\")",
            types.join(", ")
        ),
    ];
    Ok(
        json!({"name":entity,"columns":columns,"partitions":[{"name":entity,"mode":"import","source":{"type":"m","expression":expression}}]}),
    )
}
fn visual(t: &Table, c: &Chart, entity: &str) -> Value {
    let mut fields = Vec::new();
    for (i, label) in t.columns.iter().enumerate() {
        let key = if i == 0 {
            "Category".into()
        } else {
            format!("Metric{i}")
        };
        let col = json!({"Column":{"Expression":{"SourceRef":{"Entity":entity}},"Property":key}});
        let binding = format!("{entity}.{key}");
        fields.push(if i==0{
            json!({"field":col,"queryRef":binding,"displayName":label})
        }else{
            json!({"field":{"Aggregation":{"Expression":col,"Function":0}},"queryRef":format!("Sum({binding})"),"displayName":label})
        });
    }
    let mut state = json!({});
    let kind = match (c.options.mode, c.kind) {
        (COMBO, _) if fields.len() == 3 => "lineClusteredColumnComboChart",
        (WATERFALL, _) => "waterfallChart",
        (GAUGE, _) => "gauge",
        (KPI, _) => "lineChart",
        (0, Kind::Bar) => "clusteredBarChart",
        (0, Kind::Column) => "clusteredColumnChart",
        (0, Kind::Line) => "lineChart",
        (0, Kind::Area) => "areaChart",
        (0, Kind::Ring) => "donutChart",
        (0, Kind::Pie) => "pieChart",
        (0, Kind::Funnel) => "funnel",
        (0, Kind::Treemap) => "treemap",
        (0, Kind::Card) => "card",
        _ => "tableEx",
    };
    if kind == "tableEx" {
        state["Values"] = json!({"projections":fields});
    } else if kind == "gauge" {
        state["Y"] = json!({"projections":[fields[1]]});
    } else if kind == "card" {
        state["Values"] = json!({"projections":[fields[1]]});
    } else {
        let (category, value) = match kind {
            "pieChart" | "donutChart" => ("Category", "Y"),
            "treemap" => ("Group", "Values"),
            _ => ("Category", "Y"),
        };
        state[category] = json!({"projections":[fields[0]]});
        state[value] = json!({"projections":[fields[1]]});
        if kind == "lineClusteredColumnComboChart" {
            state["Y2"] = json!({"projections":[fields[2]]});
        }
    }
    let title = format!("'{}'", t.name.replace('\'', "''"));
    json!({"visualType":kind,"query":{"queryState":state},
    "visualContainerObjects":{"title":[{"properties":{
     "show":{"expr":{"Literal":{"Value":"true"}}},"text":{"expr":{"Literal":{"Value":title}}}
    }}]}})
}
#[derive(Default)]
pub struct Project {
    files: Vec<(PathBuf, Vec<u8>)>,
    bytes: usize,
}
// A file watcher may briefly hold a new directory without FILE_SHARE_DELETE.
// Never clear or replace a competing destination during retries.
fn publish_project(temp: &Path, out: &Path) -> Result<(), String> {
    let mut delays = [10, 20, 40, 80, 160, 240].into_iter();
    loop {
        if out.try_exists().map_err(|e| e.to_string())? {
            return Err(tr(
                "Der Projektordner existiert bereits.",
                "Project folder already exists.",
            )
            .into());
        }
        match fs::rename(temp, out) {
            Ok(()) => return Ok(()),
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                let Some(ms) = delays.next() else {
                    return Err(e.to_string());
                };
                std::thread::sleep(std::time::Duration::from_millis(ms));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

impl Project {
    fn add(
        &mut self,
        path: impl AsRef<Path>,
        schema: &str,
        mut value: Value,
    ) -> Result<(), String> {
        if !schema.is_empty() {
            value["$schema"] = json!(format!("{ROOT}/{schema}/schema.json"))
        }
        let data = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        self.bytes += data.len();
        if self.bytes > 64 * 1024 * 1024 {
            return Err(limit());
        }
        self.files.push((path.as_ref().to_owned(), data));
        Ok(())
    }
    pub fn save(self, out: &Path) -> Result<(), String> {
        if !local(out) || out.file_name().is_none() {
            return Err("Invalid project folder".into());
        }
        if out.try_exists().map_err(|e| e.to_string())? {
            return Err(tr(
                "Der Projektordner existiert bereits.",
                "Project folder already exists.",
            )
            .into());
        }
        // Only publish the directory after every file is durable. No input-controlled member paths.
        let temp = out.with_file_name(format!(
            ".icraft-pbip-{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir(&temp).map_err(|e| e.to_string())?;
        let write = || {
            for (rel, data) in self.files {
                let path = temp.join(rel);
                fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
                write_new(&path, &data)?;
            }
            publish_project(&temp, out)
        };
        let result = write();
        if result.is_err() {
            let _ = fs::remove_dir_all(&temp);
        }
        result
    }
}
pub fn build(book: &Book) -> Result<Project, String> {
    build_inner(&book.visible_report(), None)
}
fn build_inner(book: &Book, mut data: Option<exchange::Native>) -> Result<Project, String> {
    book.validate()?;
    if book.pages.len() > 256 || book.pages.iter().map(|p| p.charts.len()).sum::<usize>() > 1024 {
        return Err(limit());
    }
    let mut out = Project::default();
    let report = "InsightCraft.Report";
    let model = "Results.SemanticModel";
    let def = format!("{report}/definition");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    for (i, (folder, ty, name)) in [
        (report, "Report", "InsightCraft"),
        (model, "SemanticModel", "Results"),
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!(
            "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
            stamp >> 32,
            stamp & 65535,
            (stamp >> 16) & 4095,
            (stamp >> 20) & 4095,
            (stamp & 0x0fff_ffff_ffff) * 2 + i as u128
        );
        out.add(format!("{folder}/.platform"),"gitIntegration/platformProperties/2.0.0",json!({"metadata":{"type":ty,"displayName":name},"config":{"version":"2.0","logicalId":id}}))?;
    }
    out.add(
        format!("{report}/definition.pbir"),
        "item/report/definitionProperties/2.0.0",
        json!({"version":"4.0","datasetReference":{"byPath":{"path":format!("../{model}")}}}),
    )?;
    out.add(
        format!("{model}/definition.pbism"),
        "item/semanticModel/definitionProperties/1.0.0",
        json!({"version":"1.0","settings":{}}),
    )?;
    out.add(
        format!("{def}/version.json"),
        &format!("{DEF}/versionMetadata/1.0.0"),
        json!({"version":"2.0.0"}),
    )?;
    out.add(
        format!("{def}/report.json"),
        &format!("{DEF}/report/2.0.0"),
        json!({"themeCollection":{}}),
    )?;
    let mut pages = Vec::new();
    let mut tables = Vec::new();
    let mut size = 0;
    for (i, p) in book.pages.iter().enumerate() {
        let id = format!("{:020x}", i + 1);
        let path = format!("{def}/pages/{id}");
        let (w, h) = p.dimensions();
        let mut page = json!({"name":id,"displayName":p.name,"displayOption":"FitToPage","width":w,"height":h});
        if let Some(model) = &data {
            if !model.filters[i].is_empty() {
                page["filterConfig"] = json!({"filters":model.filters[i]});
            }
        }
        out.add(
            format!("{path}/page.json"),
            &format!("{DEF}/page/2.0.0"),
            page,
        )?;
        let masks = if data.is_none() {
            book.masks(i)
        } else {
            Vec::new()
        };
        for (n, c) in p.charts.iter().enumerate() {
            let name = format!("{:010x}{:010x}", i + 1, n + 1);
            let [x, y, a, b] = c.bounds;
            let v = if let Some(native) = &mut data {
                native.visuals[i][n].take()
            } else if c.kind == Kind::Text {
                let paragraphs: Vec<_> = c
                    .title
                    .lines()
                    .map(|s| json!({"textRuns":[{"value":s}]}))
                    .collect();
                json!({"visualType":"textbox","objects":{"general":[{"properties":{"paragraphs":paragraphs}}]}})
            } else {
                let mut t = book.result_table_page(c, &masks, Some(i))?;
                t.name = c.published_heading(book);
                let entity = format!("IC_{}_{}", i + 1, n + 1);
                let table = data_model(&t, &entity)?;
                size += table.to_string().len();
                if size > 64 * 1024 * 1024 {
                    return Err(limit());
                }
                tables.push(table);
                visual(&t, c, &entity)
            };
            out.add(format!("{path}/visuals/{name}/visual.json"),&format!("{DEF}/visualContainer/2.0.0"),json!({"name":name,"position":{"x":x*w,"y":y*h,"width":a*w,"height":b*h,"z":n*1000,"tabOrder":n*1000},"visual":v}))?;
        }
        pages.push(id);
    }
    if tables.is_empty() && data.is_none() {
        return Err(limit());
    }
    out.add(
        format!("{def}/pages/pages.json"),
        &format!("{DEF}/pagesMetadata/1.0.0"),
        json!({"pageOrder":pages,"activePageName":pages[0]}),
    )?;
    let schema = if let Some(model) = data {
        model.schema
    } else {
        json!({"name":"Results","compatibilityLevel":1567,"model":{"culture":"en-US","tables":tables,"defaultPowerBIDataSourceVersion":"powerBI_V3","sourceQueryCulture":"en-US"}})
    };
    out.add(format!("{model}/model.bim"), "", schema)?;
    out.add("InsightCraft.pbip","pbip/pbipProperties/1.0.0",json!({"version":"1.0","artifacts":[{"report":{"path":report}}],"settings":{"enableAutoRecovery":true}}))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_commit_retries_transient_directory_locks_without_overwriting() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("commit-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let temp = root.join("staging");
        let out = root.join("result");
        fs::create_dir(&temp).unwrap();
        fs::write(temp.join("sample"), b"data").unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .custom_flags(0x02000000)
            .open(&temp)
            .unwrap();
        assert!(fs::rename(&temp, &out).is_err());
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(45));
            drop(held);
        });
        publish_project(&temp, &out).unwrap();
        release.join().unwrap();
        fs::create_dir(&temp).unwrap();
        assert!(publish_project(&temp, &out).is_err());
        assert_eq!(fs::read(out.join("sample")).unwrap(), b"data");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn embedded_data_and_metadata_are_separate() {
        for (src, want) in [
            ("", ""),
            ("A", "QQ=="),
            ("Ab", "QWI="),
            ("Abc", "QWJj"),
            ("Ü°", "w5zCsA=="),
        ] {
            assert_eq!(base64(src.as_bytes()), want);
        }
        let t = Table {
            name: "Data".into(),
            columns: vec!["#(cr)".into(), "Value".into()],
            rows: vec![vec!["\" & Web.Contents(".into(), "10,75".into()]],
        };
        let m = data_model(&t, "IC_1").unwrap();
        let expression = m["partitions"][0]["source"]["expression"].to_string();
        assert!(!expression.contains("Contents") && !expression.contains("#(cr)"));
        assert!(expression.contains(&base64(r#"[["\" & Web.Contents(",10.75]]"#.as_bytes())));
    }
    #[test]
    fn exported_project_reopens_and_does_not_overwrite() {
        let mut b = Book::default();
        b.add(
            import::parse(
                "Sales",
                "Region;Value;Private\nNorth;2;NO_SHARE\nSouth;99771;Hidden",
            )
            .unwrap(),
        );
        b.bindings = vec![Some(workspace::Source::Odbc(
            "secret dsn".into(),
            "SELECT hidden".into(),
        ))];
        let mut c = Chart::new(Kind::Bar, 0, Some(&b.tables[0]), 0);
        c.x = Some(0);
        c.y = Some(1);
        c.title = "Ana's total".into();
        b.pages[0].charts.push(c);
        b.pages[0].filters.push(Filter {
            table: 0,
            col: 0,
            op: 0,
            term: "North".into(),
        });
        let mut note = Chart::new(Kind::Text, 0, None, 1);
        note.title = "Welcome\nBack".into();
        b.pages.push(Page {
            name: "Page B".into(),
            charts: vec![note],
            ..Default::default()
        });
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("project-{}", std::process::id()));
        let project = build(&b).unwrap();
        for (_, bytes) in &project.files {
            let text = std::str::from_utf8(bytes).unwrap();
            assert!(!text.contains("NO_SHARE") && !text.contains("secret dsn"));
        }
        let bim = project
            .files
            .iter()
            .find(|(p, _)| p.ends_with("model.bim"))
            .unwrap();
        let data = String::from_utf8_lossy(&bim.1);
        assert!(data.contains(&base64(br#"[["North",2.0]]"#)));
        project.save(&path).unwrap();
        assert!(build(&b).unwrap().save(&path).is_err());
        let (again, _) = migration::import(&path.join("InsightCraft.pbip")).unwrap();
        assert_eq!(again.pages.len(), 2);
        assert_eq!(again.pages[0].charts[0].title, "Ana's total");
        assert_eq!(again.pages[1].charts[0].title, "Welcome\nBack");
        assert_eq!(again.tables.len(), 1);
        fs::remove_dir_all(path).unwrap();
    }
}
