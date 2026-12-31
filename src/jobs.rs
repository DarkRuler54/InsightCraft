//! Explicit, offline batch plans. Outputs are isolated in a fresh directory per run.
use crate::*;
use serde::Deserialize;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    report: PathBuf,
    sources: Option<PathBuf>,
    formats: Vec<String>,
    table: Option<usize>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    output: PathBuf,
    reports: Vec<Task>,
}

pub(super) fn template(src: &Path, out: &Path, book: &Book) -> Result<(), String> {
    let report = std::path::absolute(src).map_err(|e| e.to_string())?;
    if !local(&report) || !extension(&report, "icraft") {
        return Err(locale::tr("Lokalen Bericht wählen.", "Choose a local report.").into());
    }
    let mut formats = Vec::new();
    if book
        .pages
        .iter()
        .any(|page| page.charts.iter().any(|c| !c.design.hidden))
    {
        formats.extend(["pdf", "html"]);
    }
    if !book.tables.is_empty() {
        formats.push("xlsx");
    }
    if formats.is_empty() {
        return Err(locale::tr(
            "Zuerst Daten oder ein sichtbares Visual hinzufügen.",
            "Add data or a visible visual first.",
        )
        .into());
    }
    let data = serde_json::json!({"output":"Exports","reports":[{"report":report,"formats":formats,"table":1}]});
    write_new(
        out,
        &serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
    )
}
// Only fixed error categories may be logged. Never log file names, queries or cell contents.
fn run(task: &Task, base: &Path, dir: &Path, i: usize) -> Result<(), &'static str> {
    let input = base.join(&task.report);
    if !local(&input) || !extension(&input, "icraft") {
        return Err("INPUT");
    }
    let allowed = ["pdf", "pptx", "svg", "png", "html", "xlsx", "icraft"];
    if task.formats.is_empty()
        || task.formats.len() > allowed.len()
        || task
            .formats
            .iter()
            .enumerate()
            .any(|(i, f)| !allowed.contains(&f.as_str()) || task.formats[..i].contains(f))
    {
        return Err("FORMAT");
    }
    let b = if let Some(source) = &task.sources {
        batch::refresh_book(&input, &base.join(source), true).map_err(|_| "REFRESH")?
    } else {
        let data = workspace::read_bounded(&input, workspace::LIMIT).map_err(|_| "INPUT")?;
        workspace::decode(&data, "").map_err(|_| "REPORT")?
    };
    let table = b.tables.get(task.table.unwrap_or(1).wrapping_sub(1));
    if table.is_none() && task.formats.iter().any(|f| f == "xlsx") {
        return Err("TABLE");
    }
    for fmt in &task.formats {
        let path = dir.join(format!("Report-{i}.{fmt}"));
        let data = match fmt.as_str() {
            "pdf" | "pptx" | "svg" | "png" => {
                print_studio::publish(b.clone(), 0, &path, &Default::default())
                    .map_err(|_| "PRINT")?
            }
            "html" => web::export(b.clone(), 0, "InsightCraft", web::Options::all_pages())
                .map_err(|_| "HTML")?,
            "xlsx" => xlsx::workbook(table.ok_or("TABLE")?).map_err(|_| "XLSX")?,
            "icraft" => workspace::encode(&b, "").map_err(|_| "REPORT")?,
            _ => return Err("FORMAT"),
        };
        write_new(&path, &data).map_err(|_| "WRITE")?;
    }
    Ok(())
}
pub(super) fn execute(path: &Path) -> Result<(), String> {
    if !extension(path, "json") || !local(path) {
        return Err("JSON".into());
    }
    let raw = workspace::read_bounded(path, 1 << 20)?;
    let plan: Plan = serde_json::from_slice(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw))
        .map_err(|_| "Invalid plan")?;
    let base = path.parent().ok_or("Path")?;
    let root = base.join(plan.output);
    if !local(&root) || plan.reports.is_empty() || plan.reports.len() > 128 {
        return Err("Invalid target or job count".into());
    }
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let dir = root.join(format!("{time}-{}", std::process::id()));
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let mut log = fs::File::create_new(dir.join("InsightCraft.log")).map_err(|e| e.to_string())?;
    let mut errors = 0;
    for (n, item) in plan.reports.iter().enumerate() {
        let start = std::time::Instant::now();
        let status = match run(item, base, &dir, n + 1) {
            Ok(()) => "OK".to_owned(),
            Err(category) => {
                errors += 1;
                format!("ERROR {category}")
            }
        };
        writeln!(
            log,
            "{}  {status}  {} ms",
            n + 1,
            start.elapsed().as_millis()
        )
        .map_err(|e| e.to_string())?;
    }
    if errors > 0 {
        return Err(format!("{errors} job(s) failed"));
    }
    Ok(())
}
