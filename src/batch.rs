//! Unattended refresh. Only the operator's separate manifest can specify inputs.
//! Never resolve file names, commands or connection strings from report content.
use crate::*;
use serde::Deserialize;
use std::collections::BTreeSet;
use workspace::Source;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    table: String,
    path: Option<PathBuf>,
    sheet: Option<String>,
    sqlite: Option<PathBuf>,
    odbc_env: Option<String>,
    sql: Option<String>,
}
fn source_path(base: &Path, path: PathBuf) -> Result<PathBuf, String> {
    if !local(&path) || path.as_os_str().is_empty() {
        return Err("Expected a local source path.".into());
    }
    let path = base.join(path);
    if !path.is_file() {
        return Err("Local data file not found.".into());
    }
    Ok(path)
}
impl Input {
    fn source(self, base: &Path) -> Result<Source, String> {
        match (self.path, self.sheet, self.sqlite, self.odbc_env, self.sql) {
            (Some(p), sheet, None, None, None) => {
                if !local(&p) {
                    return Err("Expected a local source.".into());
                }
                let file = base.join(p);
                if !local(&file) {
                    return Err("Expected a local source.".into());
                }
                if !file.is_dir()
                    && (!file.is_file()
                        || ["xlsx", "ods", "zip"].iter().any(|e| extension(&file, e))
                            != sheet.is_some()
                        || !import::EXTENSIONS.iter().any(|e| extension(&file, e)))
                {
                    return Err("Supply a sheet for XLSX, ODS or ZIP, or choose another local data file or folder.".into());
                }
                Ok(Source::File(file, sheet.unwrap_or_default()))
            }
            (None, None, Some(db), None, Some(query)) => {
                Ok(Source::Sqlite(source_path(base, db)?, query))
            }
            (None, None, None, Some(key), Some(query))
                if key.starts_with("ICRAFT_ODBC_")
                    && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
            {
                let connection =
                    std::env::var(key).map_err(|_| "Missing ICRAFT_ODBC_ environment variable.")?;
                Ok(Source::Odbc(connection, query))
            }
            _ => Err("Expected exactly one explicit file, SQLite or ODBC source.".into()),
        }
    }
}
pub fn refresh(input: &Path, manifest: &Path, output: &Path) -> Result<(), String> {
    if ![input, manifest, output].iter().all(|p| local(p))
        || !(extension(input, "icraft") || extension(input, "ictemplate"))
        || !extension(manifest, "json")
        || !extension(output, "icraft")
        || output.exists()
    {
        return Err("Usage: --refresh-report REPORT.icraft SOURCES.json NEW.icraft".into());
    }
    let b = refresh_book(input, manifest, false)?;
    write_new(output, &workspace::encode(&b, "")?)
}
pub fn refresh_book(input: &Path, manifest: &Path, offline: bool) -> Result<Book, String> {
    if !local(input) || !local(manifest) || !extension(manifest, "json") {
        return Err("Local manifest required".into());
    }
    let raw = workspace::read_bounded(manifest, 1024 * 1024)?;
    let plan: Vec<Input> =
        serde_json::from_slice(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw))
            .map_err(|_| "Invalid refresh manifest.")?;
    if plan.is_empty() || plan.len() > 256 {
        return Err("Supply 1 to 256 source definitions.".into());
    }
    let mut s = Studio::new(None);
    s.load_path(input.to_owned(), false, String::new())?;
    if s.hub.panel != workspace::Panel::None {
        return Err("Use the desktop for protected files.".into());
    }
    let mut selected = BTreeSet::new();
    let mut pending = Vec::new();
    for spec in plan {
        if offline && spec.odbc_env.is_some() {
            return Err("Local sources only".into());
        }
        let mut matches = s
            .book
            .tables
            .iter()
            .enumerate()
            .filter(|(_, t)| t.name == spec.table);
        let (index, _) = matches.next().ok_or("Unknown table.")?;
        if matches.next().is_some() || !selected.insert(index) {
            return Err("Ambiguous table or duplicate assignment.".into());
        }
        pending.push((
            index,
            spec.source(manifest.parent().unwrap_or(Path::new("")))?,
        ));
    }
    let mut updates = Vec::new();
    for (index, src) in pending {
        updates.push((
            index,
            src.load_bound(&s.book, index)
                .map_err(|_| format!("Source {} could not be loaded.", index + 1))?,
        ));
    }
    query::refresh_many(&mut s.book, updates)?;
    Ok(s.book)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_is_atomic_with_local_file_and_database_inputs() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("batch-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let (input, plan, out) = (
            dir.join("old.icraft"),
            dir.join("sources.json"),
            dir.join("new.icraft"),
        );
        let mut b = Book::default();
        for table in ["Sales", "Costs"] {
            b.add(import::parse(table, "Name;Amount\nA;10").unwrap());
        }
        let original = workspace::encode(&b, "").unwrap();
        write_new(&input, &original).unwrap();
        write_new(&dir.join("sales.csv"), b"Name;Amount\nB;100").unwrap();
        write_new(&dir.join("costs.db"), b"").unwrap();
        for bad in [
            r#"[]"#,
            r#"[{"table":"Sales","path":"sales.csv","foo":1}]"#,
            r#"[{"table":"Sales","path":"sales.csv"},{"table":"Sales","path":"sales.csv"}]"#,
            r#"[{"table":"Sales","path":"sales.csv"},{"table":"Costs","sqlite":"costs.db","sql":"SELECT 1 AS Wrong"}]"#,
            r#"[{"table":"Sales","odbc_env":"PATH","sql":"SELECT 1"}]"#,
        ] {
            fs::write(&plan, bad).unwrap();
            assert!(refresh(&input, &plan, &out).is_err());
            assert!(!out.exists());
        }
        let valid = r#"[{"table":"Sales","path":"sales.csv"},{"table":"Costs","sqlite":"costs.db","sql":"SELECT 'B' AS Name, 25 AS Amount"}]"#;
        fs::write(&plan, valid).unwrap();
        refresh(&input, &plan, &out).unwrap();
        let bytes = fs::read_to_string(&out).unwrap();
        let result: Book = serde_json::from_str(&bytes).unwrap();
        assert_eq!(result.tables[0].rows[0][1], "100");
        assert_eq!(result.tables[1].rows[0][1], "25");
        assert!(
            !bytes.contains("costs.db")
                && !bytes.contains("SELECT")
                && !bytes.contains("sales.csv")
        );
        assert!(refresh(&input, &plan, &out).is_err());
        assert_eq!(fs::read(input).unwrap(), original);
        fs::remove_dir_all(dir).unwrap();
    }
}
