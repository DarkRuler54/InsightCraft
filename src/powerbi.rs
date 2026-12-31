//! Native structure reader plus an explicit optional local PBIX data adapter.
use crate::*;
use locale::tr;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

const BRIDGE: &str = include_str!("../bridge/import_pbix.py");
fn failure() -> String {
    tr("PBIX-Daten konnten nicht gelesen werden. Bitte eine eigene, ungeschützte Importdatei und die Python-Umgebung mit PBIXRay 0.15.6 prüfen. Bei unpassenden Feldern „Nur Tabellen“ versuchen.","Could not read PBIX data. Check the trusted, unprotected import model and your Python environment with PBIXRay 0.15.6. For incompatible fields try Tables only.").into()
}
const WRITER: &str = include_str!("../bridge/export_pbix.py");
pub(crate) fn adapter(python: &Path, script: &str) -> Result<Command, String> {
    if !python.is_absolute()
        || !local(python)
        || !python.is_file()
        || !python
            .file_name()
            .is_some_and(|p| p.eq_ignore_ascii_case("python.exe"))
    {
        return Err(failure());
    }
    let mut cmd = Command::new(python);
    cmd.args(["-I", "-B", "-c", script]);
    Ok(cmd)
}
pub(crate) fn run(
    python: &Path,
    mut command: Command,
    input: &[u8],
    limit: u64,
) -> Result<Vec<u8>, String> {
    // Only the user-chosen interpreter is launched. The script is compiled into InsightCraft.
    // No shell, report data on command lines or PATH lookup. The optional writer
    // uses temporary metadata files internally.
    let mut child = command
        .creation_flags(0x0800_0000)
        .current_dir(python.parent().ok_or_else(failure)?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failure())?;
    let mut data = Vec::new();
    let result = (|| -> Result<(), String> {
        child
            .stdin
            .take()
            .ok_or_else(failure)?
            .write_all(input)
            .map_err(|_| failure())?;
        child
            .stdout
            .take()
            .ok_or_else(failure)?
            .take(limit + 1)
            .read_to_end(&mut data)
            .map_err(|_| failure())?;
        if data.len() as u64 > limit {
            return Err(failure());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| failure())?;
    result?;
    if !status.success() {
        return Err(failure());
    }
    Ok(data)
}
pub fn export(book: &Book, python: &Path) -> Result<Vec<u8>, String> {
    let bad = || {
        tr("PBIX-Export fehlgeschlagen. Python mit requirements-export.txt einrichten und nichtleere Tabellen, Schlüssel und Werte prüfen. Alternativ PBIT verwenden.","PBIX export failed. Set up Python with requirements-export.txt and check for empty tables, keys and values. Alternatively use PBIT.").to_string()
    };
    let cmd = adapter(python, WRITER).map_err(|_| bad())?;
    let data = run(python, cmd, &project::package(book, None)?, 64 << 20).map_err(|_| bad())?;
    if !data.starts_with(b"PK\x03\x04") || !data.windows(9).any(|p| p == b"DataModel") {
        return Err(bad());
    }
    Ok(data)
}
pub fn convert(
    path: &Path,
    python: &Path,
    tables_only: bool,
    include_keys: bool,
) -> Result<Book, String> {
    if !local(path) || !extension(path, "pbix") || !path.is_absolute() {
        return Err(failure());
    }
    let mut cmd = adapter(python, BRIDGE)?;
    cmd.arg(if tables_only {
        "--desktop"
    } else if include_keys {
        "--desktop-keys"
    } else {
        "--desktop-model"
    })
    .arg(path);
    let input = if tables_only {
        b"{}".to_vec()
    } else {
        let (layout, _) = migration::import(path)?;
        workspace::encode(&layout, "")?
    };
    let data = run(python, cmd, &input, workspace::LIMIT)?;
    let mut b: Book = serde_json::from_slice(&data).map_err(|_| failure())?;
    b.validate()?;
    if !tables_only {
        #[derive(serde::Deserialize)]
        struct Metadata {
            pbix_measures: Vec<crate::model::ModelMeasure>,
            pbix_views: Option<serde_json::Value>,
        }
        let info: Metadata = serde_json::from_slice(&data).map_err(|_| failure())?;
        drop(data);
        apply_measures(&mut b, info.pbix_measures)?;
        if !b.measures.is_empty() {
            migration::rebind_pbix(path, &mut b)?;
        }
        if let Some(views) = info.pbix_views {
            crate::project::apply_views(&mut b, &views)?;
            b.validate()?;
        }
    }
    b.version = 3;
    Ok(b)
}
fn apply_measures(
    book: &mut Book,
    mut pending: Vec<crate::model::ModelMeasure>,
) -> Result<(), String> {
    if pending.len() > 256 || pending.iter().any(|m| m.table >= book.tables.len()) {
        return Err(failure());
    }
    let mut names = std::collections::HashSet::new();
    if pending
        .iter()
        .any(|m| !names.insert((m.table, m.name.trim().to_lowercase())))
    {
        return Err(failure());
    }
    for _ in 0..8 {
        let before = pending.len();
        pending.retain(|m| book.set_measure(m.table, &m.name, &m.expression).is_err());
        if pending.is_empty() || pending.len() == before {
            break;
        }
    }
    book.validate()
}

impl Studio {
    pub fn powerbi_ui(&mut self, ui: &mut Ui) -> Result<(), String> {
        ui.strong(tr(
            "Layout und Modellstruktur",
            "Layout and model structure",
        ));
        ui.label(tr("PBIX, PBIT, PBIP oder PBIR öffnen. Verfügbare Seiten, Visuals, Felder, Beziehungen und unterstützte Kennzahlen übernehmen. Tabellen bleiben leer.","Open PBIX, PBIT, PBIP or PBIR. Import available pages, visuals, fields, links and supported measures. Tables remain empty."));
        if ui
            .button(tr(
                "Vorabprüfung mit Migrationsbericht …",
                "Preflight and migration report …",
            ))
            .clicked()
        {
            self.hub.cancel();
            self.local_tools.text.clear();
            self.local_tools.tab = 4;
            self.hub.panel = workspace::Panel::LocalTools;
            return Ok(());
        }
        if primary(ui, tr("Struktur importieren …", "Import structure …")) {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Power BI", &["pbix", "pbit", "pbip", "pbir", "json"])
                .pick_file()
            {
                self.hub.cancel();
                self.request(Pending::Layout(path));
                return Ok(());
            }
        }
        ui.separator();
        ui.strong(tr(
            "Als Power-BI-Projekt exportieren",
            "Export Power BI project",
        ));
        ui.label(tr("Alle Seiten und berechneten Ergebnisse als unverschlüsseltes PBIP. Erstellt einen neuen Unterordner InsightCraft-PBIP. In Power BI Desktop Daten aktualisieren. Spezialvisuals werden als Tabellen übertragen.","All pages and calculated results as unencrypted PBIP. Creates a new InsightCraft-PBIP subfolder. Refresh data in Power BI Desktop. Specialized visuals are converted to tables."));
        ui.checkbox(
            &mut self.hub.export_model,
            tr(
                "Modellexport mit allen Datenzeilen",
                "Model export with all rows",
            ),
        );
        if self.hub.export_model {
            ui.small(tr("Auch ausgefilterte Werte, Titel, Filter, Lesezeichen und Kennzahlen werden im Klartext gespeichert. Keine Zugriffsrechte. Nur für vertrauenswürdige Empfänger.","Includes filtered-out data, titles, filters, bookmarks and measures in plain text. No permissions. Trusted recipients only."));
        }
        if primary(ui, tr("Projektordner wählen …", "Choose project folder …")) {
            if let Some(parent) = rfd::FileDialog::new().pick_folder() {
                let folder = parent.join("InsightCraft-PBIP");
                if !local(&folder) || folder.exists() {
                    return Err(tr(
                        "Lokalen Ordner ohne Unterordner InsightCraft-PBIP wählen.",
                        "Choose a local folder without an InsightCraft-PBIP subfolder.",
                    )
                    .into());
                }
                let b = self.book.clone();
                let model = self.hub.export_model;
                self.run_worker(ui.ctx(), move || {
                    let result = if model {
                        project::build_model(&b)
                    } else {
                        project::build(&b)
                    };
                    result.map(|p| workspace::Load::Project(folder, p))
                });
                return Ok(());
            }
        }
        ui.separator();
        ui.strong(tr(
            "Datenaustausch · experimentell",
            "Data exchange · experimental",
        ));
        ui.label(tr("Die PBIT-Vorlage enthält alle Tabellen im Klartext. Eine Thin-PBIX verwendet nur den Modellverweis einer eigenen Live-PBIX. Das Zielmodell muss die Felder und Kennzahlen bereitstellen. Öffnen in Power BI kann eine Verbindung zu Microsoft aufbauen.","PBIT includes all rows in plain text. Thin PBIX reuses the model reference of your own live PBIX. The target model must provide the fields and measures. Opening in Power BI can contact Microsoft."));
        if ui
            .button(tr(
                "Eingebettete Daten aus PBIP/PBIT öffnen …",
                "Open embedded data from PBIP/PBIT …",
            ))
            .on_hover_text(tr(
                "Nur Modelle aus InsightCraft ab 1.4",
                "Only models exported by InsightCraft 1.4 or newer",
            ))
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("InsightCraft", &["pbip", "pbit"])
                .pick_file()
            {
                self.run_worker(ui.ctx(), move || {
                    project::restore(&path).map(workspace::Load::Converted)
                });
                return Ok(());
            }
        }
        let template = ui
            .add_enabled(
                self.hub.export_model,
                Button::new(tr(
                    "PBIT mit Daten speichern …",
                    "Save PBIT including data …",
                )),
            )
            .clicked();
        let thin = ui
            .button(tr(
                "Thin-PBIX mit Liveverweis erstellen …",
                "Create thin PBIX with live reference …",
            ))
            .clicked();
        if template || thin {
            let reference = if thin {
                let Some(src) = rfd::FileDialog::new()
                    .set_title(tr(
                        "Eigene Thin-PBIX als Verbindungsquelle",
                        "Your own thin PBIX as a connection source",
                    ))
                    .add_filter("Power BI", &["pbix"])
                    .pick_file()
                else {
                    return Ok(());
                };
                Some(src)
            } else {
                None
            };
            let ext = if thin { "pbix" } else { "pbit" };
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name(format!("InsightCraft.{ext}"))
                .add_filter("Power BI", &[ext])
                .save_file()
            {
                if !local(&path) || !extension(&path, ext) || path.exists() {
                    return Err(
                        tr("Eine neue lokale Datei wählen.", "Choose a new local file.").into(),
                    );
                }
                let b = self.book.clone();
                self.run_worker(ui.ctx(), move || {
                    project::package(&b, reference.as_deref())
                        .map(|data| workspace::Load::PowerPackage(path, data))
                });
                return Ok(());
            }
        }
        ui.separator();
        ui.strong(tr("Optional · PBIX mit Daten", "Optional · PBIX with data"));
        ui.label(tr("Für eigene, vertrauenswürdige PBIX-Dateien mit eingebetteten Daten. Wählen Sie nach der PBIX-Datei die python.exe Ihrer lokalen Umgebung mit PBIXRay 0.15.6. Keine automatische Installation.","For your own trusted PBIX files with embedded data. After choosing the PBIX, select python.exe from a trusted local environment with PBIXRay 0.15.6. No automatic installation."));
        ui.small(tr("Sichtbare Felder, passende 1:n-Beziehungen und unterstützte Kennzahlen samt Formel. Klassifizierungen, Sicherheitsrollen und Berechtigungen werden nicht übertragen. Prüfen Sie Auswertungen und Daten vor jeder Weitergabe.","Visible fields, matching one-to-many relationships and supported measures including formulas. Classification labels, security roles and permissions are not transferred. Review results and data before sharing."));
        ui.checkbox(
            &mut self.hub.tables_only,
            tr("Nur Tabellen, ohne Layout", "Tables only, without layout"),
        );
        if !self.hub.tables_only {
            ui.checkbox(
                &mut self.hub.include_keys,
                tr(
                    "Auch ausgeblendete Beziehungsschlüssel einlesen",
                    "Include hidden relationship keys",
                ),
            );
            if self.hub.include_keys {
                ui.colored_label(Color32::from_rgb(182,86,14),tr("Nur für eigene, freigegebene Modelle. Die Schlüssel werden sichtbar und können vertrauliche Werte enthalten.","Only for your own permitted models. Keys become visible and may contain confidential values."));
            }
        }
        ui.checkbox(
            &mut self.hub.consent,
            tr(
                "Ausgewählte lokale Python-Umgebung ausführen",
                "Run the selected local Python environment",
            ),
        );
        ui.small(tr("Export mit eingebettetem Modell benötigt zusätzlich pbix-mcp 0.9.154. Enthält alle Datenzeilen, auch ausgefilterte. Für den Export oben den Modellexport aktivieren.","An embedded PBIX export also requires pbix-mcp 0.9.154. Includes all rows, even filtered ones. Enable model export above."));
        if ui
            .add_enabled(
                self.hub.consent && self.hub.export_model,
                Button::new(tr("PBIX mit Daten speichern …", "Save PBIX with data …")),
            )
            .clicked()
        {
            let Some(py) = rfd::FileDialog::new()
                .set_title(tr(
                    "Python mit PBIX-Export auswählen",
                    "Choose Python with PBIX export",
                ))
                .add_filter("python.exe", &["exe"])
                .pick_file()
            else {
                return Ok(());
            };
            let Some(path) = rfd::FileDialog::new()
                .set_file_name("InsightCraft.pbix")
                .add_filter("Power BI", &["pbix"])
                .save_file()
            else {
                return Ok(());
            };
            if !local(&path) || !extension(&path, "pbix") || path.exists() {
                return Err(
                    tr("Eine neue lokale Datei wählen.", "Choose a new local file.").into(),
                );
            }
            let b = self.book.clone();
            self.hub.cancel();
            self.run_worker(ui.ctx(), move || {
                export(&b, &py).map(|data| workspace::Load::PowerPackage(path, data))
            });
            return Ok(());
        }
        if ui
            .add_enabled(
                self.hub.consent,
                Button::new(tr(
                    "PBIX und Python auswählen …",
                    "Choose PBIX and Python …",
                )),
            )
            .clicked()
        {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("PBIX", &["pbix"])
                .pick_file()
            else {
                return Ok(());
            };
            let Some(python) = rfd::FileDialog::new()
                .set_title(tr(
                    "Vertrauenswürdige python.exe mit PBIXRay auswählen",
                    "Choose trusted python.exe with PBIXRay",
                ))
                .add_filter("python.exe", &["exe"])
                .pick_file()
            else {
                return Ok(());
            };
            let only = self.hub.tables_only;
            let keys = self.hub.include_keys && !only;
            self.hub.cancel();
            self.run_worker(ui.ctx(), move || {
                convert(&path, &python, only, keys).map(workspace::Load::Converted)
            });
        }
        Ok(())
    }
}
#[cfg(test)]
#[test]
fn desktop_import_refuses_unspecified_interpreter_or_report() {
    assert!(convert(Path::new("x.pbix"), Path::new("python.exe"), true, false).is_err());
    assert!(convert(Path::new("x.txt"), Path::new("example.bat"), true, false).is_err());
    assert!(BRIDGE.contains("--desktop"));
}

#[cfg(test)]
#[test]
fn adapter_resolves_dependencies_and_omits_inaccessible_expressions() {
    use crate::model::ModelMeasure;
    let mut b = Book::default();
    b.tables.push(std::sync::Arc::new(Table {
        name: "Fact".into(),
        columns: vec!["Revenue".into()],
        rows: vec![vec!["8".into()]],
    }));
    let m = |name: &str, expression: &str| ModelMeasure {
        table: 0,
        name: name.into(),
        expression: expression.into(),
        folder: String::new(),
    };
    apply_measures(
        &mut b,
        vec![
            m("Double", "[Sum Revenue] * 2"),
            m("Hidden", "SUM([Missing])"),
            m("Sum Revenue", "SUM([Revenue])"),
            m("Unsupported", "UNSUPPORTED([Revenue])"),
        ],
    )
    .unwrap();
    assert_eq!(
        b.measures
            .iter()
            .map(|m| m.name.as_str())
            .collect::<Vec<_>>(),
        ["Sum Revenue", "Double"]
    );
    assert!(apply_measures(&mut b, vec![m("X", "1"), m("x", "2")]).is_err());
}
