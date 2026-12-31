//! Local-only workflows. No input file is allowed to specify an executable.
use crate::*;
use locale::tr;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use workspace::Load;
#[path = "jobs.rs"]
mod jobs;

#[derive(Default)]
pub struct Tools {
    pub tab: usize,
    pub foreground: bool,
    pub resume: bool,
    pub original: Option<Vec<Page>>,
    pub print: print_studio::Options,
    pub text: String,
    pub search: String,
    pub step: usize,
    pub versions: Option<Vec<PathBuf>>,
    pub alternate_history: Option<PathBuf>,
    pub pending_refresh: bool,
}
fn store_for(path: &Path, kind: &str) -> Result<PathBuf, String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    if !local(&path) {
        return Err("Local path required".into());
    }
    let id = workspace::file_version(path.to_string_lossy().to_lowercase().as_bytes());
    #[cfg(test)]
    let root = path.parent().unwrap().join("test-userdata");
    #[cfg(not(test))]
    let root = folder()?.parent().unwrap().to_path_buf();
    Ok(root.join(kind).join(format!("{id:016x}")))
}
fn versions(dir: &Path) -> Vec<PathBuf> {
    let mut list = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()) && extension(&e.path(), "icversion"))
        .map(|e| e.path())
        .collect::<Vec<_>>();
    list.sort_unstable_by(|a, b| b.cmp(a));
    list
}
pub fn save_with_history(
    path: &Path,
    expected: Option<u64>,
    book: &Book,
    pass: &str,
) -> Result<u64, String> {
    let bytes = workspace::read_bounded(path, workspace::LIMIT + 65536)?;
    let previous = workspace::file_version(&bytes);
    if expected != Some(previous) {
        return Err(tr(
            "Datei geändert. Bitte separat speichern.",
            "File changed. Save a separate copy.",
        )
        .into());
    }
    // A repeated Save must not crowd actual edits out of the five history slots.
    // Compare plaintext for protected reports since their salt changes on each save.
    let plain = workspace::encode(book, "")?;
    let encoded = if pass.is_empty() {
        if plain == bytes {
            return Ok(previous);
        }
        plain
    } else {
        if secure::encrypted(&bytes) && secure::decrypt(&bytes, pass).is_ok_and(|old| old == plain)
        {
            return Ok(previous);
        }
        secure::encrypt(&plain, pass)?
    };
    let dir = store_for(path, "Versions")?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let backup = dir.join(format!("{time:024}.icversion"));
    write_new(&backup, &secure::protect(&bytes)?)?;
    drop(bytes);
    // Keep all old snapshots until the new report has been committed.
    if workspace::current_version(path).ok() != expected {
        let _ = fs::remove_file(backup);
        return Err(tr(
            "Datei geändert. Bitte separat speichern.",
            "File changed. Save a separate copy.",
        )
        .into());
    }
    if let Err(e) = workspace::atomic(path, &encoded) {
        let _ = fs::remove_file(backup);
        return Err(e);
    }
    for p in versions(&dir).into_iter().skip(5) {
        if p.file_stem()
            .and_then(|x| x.to_str())
            .is_some_and(|s| s.len() == 24 && s.bytes().all(|c| c.is_ascii_digit()))
        {
            let _ = fs::remove_file(p);
        }
    }
    Ok(workspace::file_version(&encoded))
}
fn repair(path: &Path) -> Result<Book, String> {
    if !extension(path, "icraft") {
        return Err("Expected .icraft".into());
    }
    let data = workspace::read_bounded(path, workspace::LIMIT)?;
    if secure::encrypted(&data) {
        return Err(tr(
            "Für geschützte Dateien eine Vorversion verwenden.",
            "Use version history for protected files.",
        )
        .into());
    }
    let mut book: Book = serde_json::from_slice(
        data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data),
    )
    .map_err(|_| {
        tr(
            "Unlesbare Datei. Bitte Vorversion verwenden.",
            "Unreadable file. Use version history.",
        )
    })?;
    if !(1..=3).contains(&book.version) {
        return Err("Version".into());
    }
    if book.validate().is_ok() {
        return Ok(book);
    }
    // Preserve the original and salvage intact tables, never invent a value.
    let mut out = Book::default();
    for table in book.tables.drain(..) {
        if table.name.trim().is_empty()
            || table.columns.is_empty()
            || table.rows.iter().any(|r| r.len() != table.columns.len())
        {
            continue;
        }
        out.add(Arc::unwrap_or_clone(table));
    }
    if out.tables.is_empty() {
        return Err(tr(
            "Keine vollständigen Tabellen gefunden.",
            "No complete tables found.",
        )
        .into());
    }
    out.validate()?;
    Ok(out)
}
pub fn via_python(p: &Path, python: &Path) -> Result<Vec<Table>, String> {
    let fail = || {
        tr("Datenadapter fehlgeschlagen. Lokale Umgebung, Dateityp, Treiber und Tabellengröße prüfen.","Data adapter failed. Check local environment, file type, drivers and table size.").to_string()
    };
    let path = std::path::absolute(p).map_err(|_| fail())?;
    if !local(&path)
        || !path.is_file()
        || !["pdf", "xls", "xlsb", "parquet", "duckdb", "accdb", "mdb"]
            .iter()
            .any(|ext| extension(p, ext))
    {
        return Err(fail());
    }
    let mut cmd =
        powerbi::adapter(python, include_str!("../bridge/local_formats.py")).map_err(|_| fail())?;
    cmd.arg(path);
    let bytes = powerbi::run(python, cmd, &[], 256 << 20).map_err(|_| fail())?;
    let tables: Vec<Table> = serde_json::from_slice(&bytes).map_err(|_| fail())?;
    if tables.is_empty()
        || tables.iter().any(|t| {
            t.name.trim().is_empty()
                || t.columns.is_empty()
                || t.rows.iter().any(|r| r.len() != t.columns.len())
        })
    {
        return Err(fail());
    }
    Ok(tables)
}
fn audit(path: &Path) -> Result<String, String> {
    let (b, mut info) = migration::import(path)?;
    for page in &b.pages {
        info.push_str(&format!(
            "\n\n{} · {} Visuals",
            page.name,
            page.charts.len()
        ));
        for chart in &page.charts {
            info.push_str(&format!(
                "\n  {} · {}",
                chart.kind.label(),
                chart.published_heading(&b)
            ));
        }
    }
    for t in b.tables {
        info.push_str(&format!("\n\n{} · {}", t.name, t.columns.join(" · ")));
    }
    Ok(info)
}
pub fn command(cmd: &str, args: Vec<PathBuf>) -> Result<(), String> {
    if !args.iter().all(|p| local(p)) {
        return Err("Local files only".into());
    }
    match (cmd, args.as_slice()) {
        ("--migration-check", [src, out]) if extension(out, "txt") => {
            write_new(out, audit(src)?.as_bytes())
        }
        ("--repair-copy", [src, out]) if extension(out, "icraft") => {
            write_new(out, &workspace::encode(&repair(src)?, "")?)
        }
        ("--import-local", [src, out, python]) if extension(out, "icraft") => {
            let mut b = Book::default();
            for t in via_python(src, python)? {
                b.add(t);
            }
            write_new(out, &workspace::encode(&b, "")?)
        }
        ("--import-local", [src, out]) if extension(out, "icraft") => {
            let mut b = Book::default();
            for t in import::read(src)? {
                b.add(t);
            }
            write_new(out, &workspace::encode(&b, "")?)
        }
        ("--print", [src, out]) if extension(src, "icraft") => {
            let b = workspace::decode(&workspace::read_bounded(src, workspace::LIMIT)?, "")?;
            write_new(out, &print_studio::publish(b, 0, out, &Default::default())?)
        }
        ("--job", [plan]) => jobs::execute(plan),
        ("--job", [plan, flag]) if flag == Path::new("--notify") => {
            let result = jobs::execute(plan);
            if result.is_err() {
                rfd::MessageDialog::new().set_title("InsightCraft · Auftrag").set_level(rfd::MessageLevel::Error).set_description("Der lokale Auftrag ist fehlgeschlagen. Prüfen Sie die Auftragsdatei und das Ausgabeprotokoll InsightCraft.log.\nLocal job failed. Check the job file and InsightCraft.log.").show();
            }
            result
        }
        _ => Err("Invalid file type or arguments".into()),
    }
}
impl Studio {
    pub fn remember_local(&mut self) -> Result<(), String> {
        if self.dirty {
            return Err(tr("Zuerst speichern.", "Save first.").into());
        }
        let p = self
            .path
            .as_ref()
            .ok_or(tr("Zuerst speichern.", "Save first."))?;
        let mut bytes = self
            .hub
            .file_version
            .ok_or("Version")?
            .to_le_bytes()
            .to_vec();
        bytes.extend(self.hub.minutes.clamp(1, 1440).to_le_bytes());
        bytes.extend(self.seal_offline()?);
        let target = store_for(p, "Refresh")?;
        fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        workspace::atomic(&target, &secure::protect(&bytes)?)?;
        self.local_tools.resume = true;
        Ok(())
    }
    pub fn resume_local_refresh(&mut self) {
        let Some(p) = self.path.as_ref() else { return };
        let Ok(path) = store_for(p, "Refresh") else {
            return;
        };
        let Ok(bytes) = workspace::read_bounded(&path, 5 << 20).and_then(|b| secure::unprotect(&b))
        else {
            return;
        };
        if bytes.len() <= 16
            || bytes[..8] != self.hub.file_version.unwrap_or_default().to_le_bytes()
        {
            return;
        }
        if self.restore_offline(&bytes[16..]).is_ok() {
            self.hub.minutes = u64::from_le_bytes(bytes[8..16].try_into().unwrap()).clamp(1, 1440);
            self.local_tools.resume = true;
            self.local_tools.pending_refresh = true;
            self.hub.auto = true;
        }
    }
    pub fn capture_view(&mut self) {
        self.local_tools.original = Some(self.book.pages.clone());
    }
    pub fn restore_view(&mut self) {
        if let Some(p) = self.local_tools.original.take() {
            self.book.pages = p;
            self.invalidate();
        }
    }
    pub fn start_viewer(&mut self) {
        self.capture_view();
        self.viewer = true;
        self.selected = None;
    }
    pub fn open_viewer(&mut self, path: Option<PathBuf>) {
        let Some(path) = path.or_else(|| {
            rfd::FileDialog::new()
                .add_filter("InsightCraft", &["icraft"])
                .pick_file()
        }) else {
            return;
        };
        if !extension(&path, "icraft") {
            self.message(tr(
                "Bitte einen .icraft-Bericht öffnen.",
                "Choose an .icraft report.",
            ));
            return;
        }
        if let Err(e) = self.load_path(path, false, String::new()) {
            self.message(&e);
        }
    }
    fn exit_viewer(&mut self) {
        if self.viewer_only {
            self.allow_close = true;
        } else {
            self.restore_view();
            self.viewer = false;
        }
    }
    fn view_change_page(&mut self, page: usize) {
        self.page = page;
        self.invalidate();
        self.selected = None;
    }
    pub fn viewer_keys(&mut self, ctx: &Context) {
        // Let the page menu handle navigation and Escape before the viewer.
        if ctx.memory(|m| m.any_popup_open()) {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.fullscreen {
                self.fullscreen = false;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            } else {
                self.exit_viewer();
            }
        } else if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.fullscreen = !self.fullscreen;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
        } else if ctx.input(|i| i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::PageDown)) {
            self.view_change_page((self.page + 1) % self.book.pages.len());
        } else if ctx.input(|i| i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::PageUp)) {
            self.view_change_page((self.page + self.book.pages.len() - 1) % self.book.pages.len());
        }
    }
    pub fn view_report(&mut self, ui: &mut Ui, mut r: Rect) {
        if self.local_tools.original.is_none() {
            self.capture_view();
        }
        if !self.fullscreen {
            let mut top = child(
                ui,
                rect(r.left() + 9., r.top() + 7., r.width() - 18., 36.),
                "viewer",
            );
            top.horizontal(|ui| {
                ui.strong(RichText::new("InsightCraft Viewer").color(accent()));
                if self.viewer_only && ui.button(tr("Öffnen", "Open")).clicked() {
                    self.open_viewer(None);
                }
                ui.separator();
                let mut n = self.page;
                ui.allocate_ui(vec2(146., ui.spacing().interact_size.y), |ui| {
                    ComboBox::from_id_salt("pages_view")
                        .width(146.)
                        .truncate()
                        .selected_text(&self.book.pages[n].name)
                        .show_ui(ui, |ui| {
                            ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                            for (i, p) in self.book.pages.iter().enumerate() {
                                ui.selectable_value(&mut n, i, &p.name);
                            }
                        });
                });
                if n != self.page {
                    self.view_change_page(n);
                }
                if ui.button(tr("Zurücksetzen", "Reset")).clicked() {
                    self.restore_view();
                    self.capture_view();
                }
                if ui.button("PDF").clicked() {
                    let opts = print_studio::Options::default();
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("PDF", &["pdf"])
                        .save_file()
                    {
                        if !extension(&path, "pdf") || !local(&path) || path.exists() {
                            self.message(tr(
                                "Neue lokale PDF-Datei wählen.",
                                "Choose a new local PDF file.",
                            ));
                            return;
                        }
                        if let Err(e) =
                            print_studio::publish(self.book.clone(), self.page, &path, &opts)
                                .and_then(|b| write_new(&path, &b))
                        {
                            self.message(&e);
                        }
                    }
                }
                if ui.button("F11").clicked() {
                    self.fullscreen = true;
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::Fullscreen(true));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(if self.viewer_only {
                            tr("Schließen", "Close")
                        } else {
                            tr("Zurück", "Back")
                        })
                        .clicked()
                    {
                        self.exit_viewer();
                    }
                    let res = ui.add(Label::new(self.title()).truncate().sense(Sense::drag()));
                    if res.drag_started() {
                        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                });
            });
            r.min.y += 43.;
        }
        self.render_canvas(ui, r, true);
    }
    pub fn local_tools_ui(&mut self, ui: &mut Ui) -> Result<(), String> {
        ui.horizontal_wrapped(|ui| {
            for (i, t) in [
                (0, tr("Druckstudio", "Print studio")),
                (2, tr("Sicherung", "Backup")),
                (3, tr("Aufträge", "Jobs")),
                (4, tr("Daten", "Data")),
                (5, tr("Handbuch", "Guide")),
            ] {
                if ui
                    .selectable_value(&mut self.local_tools.tab, i, t)
                    .clicked()
                {
                    if i != 4 {
                        self.hub.adapter_source = None;
                    }
                    self.hub.private_error.clear();
                    self.local_tools.text.clear();
                }
            }
        });
        ui.separator();
        match self.local_tools.tab {
            0 => self.print_options(ui)?,
            2 => {
                ui.strong(tr(
                    "Vorversionen der aktuellen Datei",
                    "Version history for current file",
                ));
                ui.label(tr("Die letzten fünf Stände vor dem Speichern bleiben bei aktivierter Sicherung lokal geschützt. Eine Kopie in eine neue Datei schreiben und separat öffnen.","When enabled, the five previous saves are protected locally. Restore to a new file, then open it separately."));
                if ui
                    .button(tr(
                        "Sicherungen einer anderen oder beschädigten Datei …",
                        "Versions of a different or damaged file …",
                    ))
                    .clicked()
                {
                    if let Some(file) = rfd::FileDialog::new()
                        .add_filter("InsightCraft", &["icraft"])
                        .pick_file()
                    {
                        self.local_tools.alternate_history = Some(file);
                        self.local_tools.versions = None;
                    }
                }
                if let Some(p) = self
                    .local_tools
                    .alternate_history
                    .as_ref()
                    .or(self.path.as_ref())
                {
                    ui.label(p.display().to_string());
                    let dir = store_for(p, "Versions")?;
                    let files = self
                        .local_tools
                        .versions
                        .get_or_insert_with(|| versions(&dir));
                    if files.is_empty() {
                        ui.small(tr("Noch keine Sicherung.", "No versions yet."));
                    }
                    for (n, item) in files.iter().enumerate() {
                        let ago = item
                            .metadata()
                            .and_then(|m| m.modified())
                            .ok()
                            .and_then(|t| t.elapsed().ok())
                            .map_or(0, |t| t.as_secs() / 60);
                        if ui
                            .button(format!(
                                "{} · {} min · {} …",
                                n + 1,
                                ago,
                                tr("Kopie sichern", "Restore copy")
                            ))
                            .clicked()
                        {
                            if let Some(out) = new_report() {
                                write_new(
                                    &out,
                                    &secure::unprotect(&workspace::read_bounded(
                                        item,
                                        workspace::LIMIT + 131072,
                                    )?)?,
                                )?;
                                self.hub.cancel();
                            }
                        }
                    }
                }
                ui.separator();
                ui.strong(tr("Reparaturkopie", "Repair copy"));
                ui.label(tr("Bei ungültigem Modell nur vollständige Datentabellen retten. Darstellung, Abfragen und Beziehungen entfallen in diesem Fall. Nur für lesbare Berichte ohne Kennwort.","Salvage intact tables from invalid models. Layout, queries and relationships are omitted in this case. Only for readable unprotected reports."));
                if ui
                    .button(tr(
                        "Datei prüfen und Kopie retten …",
                        "Check and recover a copy …",
                    ))
                    .clicked()
                {
                    if let Some(src) = rfd::FileDialog::new()
                        .add_filter("InsightCraft", &["icraft"])
                        .pick_file()
                    {
                        let book = repair(&src)?;
                        if let Some(out) = new_report() {
                            write_new(&out, &workspace::encode(&book, "")?)?;
                            self.hub.cancel();
                        }
                    }
                }
            }
            3 => {
                ui.strong(tr("Lokale Aktualisierung", "Local refresh"));
                ui.label(tr("Für diesen gespeicherten Bericht beim Öffnen und anschließend regelmäßig aktualisieren. Nur Datei- und SQLite-Quellen. Die Zuordnung bleibt im lokalen Profil dieses Windows-Kontos.","Refresh this saved report on open and then at intervals. File and SQLite sources only. The mapping stays in this Windows account’s local profile."));
                ui.add(Slider::new(&mut self.hub.minutes, 1..=1440).text(tr("Minuten", "Minutes")));
                if ui
                    .button(tr(
                        "Aktualisierung merken und einschalten",
                        "Remember and enable refresh",
                    ))
                    .clicked()
                {
                    self.remember_local()?;
                    self.hub.auto = true;
                    self.hub.last_tick = Some(Instant::now());
                    self.hub.cancel();
                }
                if self.local_tools.resume
                    && ui
                        .button(tr(
                            "Zuordnung entfernen und anhalten",
                            "Remove mapping and pause",
                        ))
                        .clicked()
                {
                    if let Some(p) = &self.path {
                        fs::remove_file(store_for(p, "Refresh")?).map_err(|e| e.to_string())?;
                    }
                    self.hub.auto = false;
                    self.local_tools.resume = false;
                }
                ui.separator();
                ui.label(tr("Unbeaufsichtigte Aufträge mit --job und einer eigenen JSON-Datei ausführen. Eine Vorlage für den aktuellen ungeschützten Bericht erzeugen.","Run unattended jobs with --job and your own JSON file. Create a template for the current unprotected report."));
                if ui
                    .button(tr("Auftragsvorlage speichern …", "Save job template …"))
                    .clicked()
                {
                    let p = self
                        .path
                        .as_ref()
                        .filter(|_| self.hub.password.is_empty() && !self.dirty)
                        .ok_or(tr(
                            "Zuerst ungeschützt speichern.",
                            "Save an unprotected report first.",
                        ))?;
                    if let Some(plan) = rfd::FileDialog::new()
                        .add_filter("JSON", &["json"])
                        .save_file()
                    {
                        if !extension(&plan, "json") || !local(&plan) {
                            return Err("JSON".into());
                        }
                        jobs::template(p, &plan, &self.book)?;
                    }
                }
                ui.separator();
                if ui
                    .button(tr("Laufzeit pro Visual messen", "Measure each visual"))
                    .clicked()
                {
                    let mut lines = String::new();
                    for (i, p) in self.book.pages.iter().enumerate() {
                        let start = Instant::now();
                        let masks = self.book.masks(i);
                        lines.push_str(&format!(
                            "{} · Filter {:.2} ms\n",
                            p.name,
                            start.elapsed().as_secs_f64() * 1000.
                        ));
                        for c in &p.charts {
                            if c.kind == Kind::Text || c.design.hidden {
                                continue;
                            }
                            let start = Instant::now();
                            let (values, a) = self.book.analyse_page(c, &masks, Some(i));
                            lines.push_str(&format!(
                                "{} · {:.2} ms · {} {}\n",
                                c.published_heading(&self.book),
                                start.elapsed().as_secs_f64() * 1000.,
                                values.len(),
                                a.error.unwrap_or_default()
                            ));
                        }
                    }
                    self.local_tools.text = lines;
                }
            }
            4 => {
                ui.strong(tr("Lokaler Zusatzimport", "Additional local formats"));
                ui.label(tr("XLS, XLSB, Parquet, DuckDB, PDF-Tabellen, Access. Nur eigene vertrauenswürdige Dateien verwenden. Für Access ist der 64-Bit-ODBC-Treiber nötig. Die ausgewählte Python-Umgebung benötigt requirements-local.txt. Die Tabellen werden als Momentaufnahme geladen.","XLS, XLSB, Parquet, DuckDB, PDF tables, Access. Trusted inputs only. Access requires a 64-bit ODBC driver. Choose a Python environment with requirements-local.txt installed. Tables are snapshots."));
                if let Some(path) = &self.hub.adapter_source {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    ui.add(Label::new(name.as_ref()).truncate())
                        .on_hover_text(path.display().to_string());
                    if ui
                        .button(tr("Auswahl entfernen", "Clear selection"))
                        .clicked()
                    {
                        self.hub.adapter_source = None;
                    }
                }
                let action = if self.hub.adapter_source.is_some() {
                    tr("Lokale python.exe auswählen …", "Select local python.exe …")
                } else {
                    tr(
                        "Datei und lokale python.exe auswählen …",
                        "Select file and local python.exe …",
                    )
                };
                if ui.button(action).clicked() {
                    if self.hub.adapter_source.is_none() {
                        self.hub.adapter_source = rfd::FileDialog::new()
                            .add_filter(
                                "Adapter",
                                &["xls", "xlsb", "parquet", "duckdb", "pdf", "mdb", "accdb"],
                            )
                            .pick_file()
                            .filter(|p| local(p) && p.is_file());
                    }
                    if let Some(src) = self.hub.adapter_source.clone() {
                        if let Some(py) = rfd::FileDialog::new()
                            .add_filter("python.exe", &["exe"])
                            .pick_file()
                        {
                            self.hub.adapter_source = None;
                            self.run_worker(ui.ctx(), move || {
                                via_python(&src, &py).map(Load::LocalTables)
                            });
                        }
                    }
                }
                ui.separator();
                ui.strong(tr("Power BI · Vorabprüfung", "Power BI · Preflight"));
                ui.small(tr("Prüft Struktur, Auslassungen und Feldbindungen ohne Datenimport. Der Bericht bleibt geöffnet.","Inspect structure, omissions and field bindings without importing data or closing this report."));
                if ui.button(tr("Datei prüfen …", "Inspect file …")).clicked() {
                    if let Some(src) = rfd::FileDialog::new()
                        .add_filter("Power BI", &["pbix", "pbit", "pbip", "pbir"])
                        .pick_file()
                    {
                        self.local_tools.text.clear();
                        self.local_tools.text = audit(&src)?;
                    }
                }
            }
            _ => {
                let steps=[tr("Laden Sie das Übungsbeispiel. Die beiden Tabellen sind über die Region verbunden.","Load the exercise. Its two tables are linked by region."),tr("Klicken Sie auf eine Säule. Prüfen Sie, wie sich die Kennzahl ändert. Durch erneutes Klicken heben Sie den Filter auf.","Click a bar and inspect the new total. Click again to reset."),tr("Öffnen Sie die Modellansicht und verfolgen Sie den Filterschlüssel. Speichern Sie danach eine eigene Kopie.","Inspect the filter key in Model view. Then save your own copy.")];
                ui.strong(format!("{} / 3", self.local_tools.step + 1));
                ui.label(steps[self.local_tools.step]);
                ui.horizontal(|ui| {
                    if ui
                        .button(tr("Übungsbericht öffnen", "Open practice report"))
                        .clicked()
                    {
                        self.hub.cancel();
                        self.request(Pending::Practice);
                    }
                    if ui.button(tr("Weiter", "Next")).clicked() {
                        self.local_tools.step = (self.local_tools.step + 1) % steps.len();
                    }
                });
                ui.separator();
                ui.add(
                    TextEdit::singleline(&mut self.local_tools.search)
                        .hint_text(tr("Handbuch durchsuchen", "Search guide")),
                );
                let term = self.local_tools.search.to_lowercase();
                let guide = tr(
                    concat!(
                        include_str!("../LOKAL17.md"),
                        "\n",
                        include_str!("../DESIGN17.md"),
                        "\n",
                        include_str!("../DATEN17.md"),
                        "\n",
                        include_str!("../MODELL17.md"),
                        "\n",
                        include_str!("../HANDBUCH.md")
                    ),
                    include_str!("../MANUAL.en.md"),
                );
                for line in guide.lines().filter(|s| {
                    !s.is_empty() && s.to_lowercase().contains(&term) && !s.starts_with("![")
                }) {
                    if line.starts_with('#') {
                        ui.add_space(6.);
                        ui.strong(line.trim_start_matches('#'));
                    } else {
                        ui.label(line);
                    }
                }
            }
        }
        if matches!(self.local_tools.tab, 3 | 4) && !self.local_tools.text.is_empty() {
            if ui
                .button(tr("Protokoll speichern …", "Save log …"))
                .clicked()
            {
                if let Some(out) = rfd::FileDialog::new()
                    .add_filter("Text", &["txt"])
                    .save_file()
                {
                    if !local(&out) || !extension(&out, "txt") {
                        return Err("TXT".into());
                    }
                    write_new(&out, self.local_tools.text.as_bytes())?;
                }
            }
            ui.label(&self.local_tools.text);
        }
        Ok(())
    }
}
fn new_report() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("InsightCraft", &["icraft"])
        .save_file()
        .filter(|p| local(p) && extension(p, "icraft"))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(tag: &str) -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join(format!("localtools-{tag}-{}", std::process::id()));
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn patch171_moving_the_plan_away_from_a_relative_report_still_works() {
        let d = Scratch::new("reljob");
        let plan = d.0.join("Jahresabschluss.json");
        // Report opened with a local, relative command line argument.
        let original = Path::new("docs/training.icraft");
        let book = workspace::decode(&fs::read(original).unwrap(), "").unwrap();
        jobs::template(original, &plan, &book).unwrap();
        jobs::execute(&plan).unwrap();
        let dir = fs::read_dir(d.0.join("Exports"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        for f in ["pdf", "html", "xlsx"] {
            assert!(dir.join(format!("Report-1.{f}")).is_file());
        }
    }
    #[test]
    fn patch171_job_template_matches_the_report() {
        let d = Scratch::new("specialjob");
        let mut b = Book::default();
        let file = d.0.join("Quelle.icraft");
        let plan = d.0.join("leer.json");
        assert!(jobs::template(&file, &plan, &b).is_err());
        assert!(!plan.exists());
        let mut c = Chart::new(Kind::Text, 0, None, 1);
        c.title = "Nur Text".into();
        b.pages[0].charts.push(c);
        for (tag, expected) in [("text", vec!["pdf", "html"]), ("numbers", vec!["xlsx"])] {
            if tag == "numbers" {
                b = workspace::decode(include_bytes!("../docs/training.icraft"), "").unwrap();
                for page in &mut b.pages {
                    page.charts.clear();
                }
            }
            let plan = d.0.join(format!("{tag}.json"));
            fs::write(&file, workspace::encode(&b, "").unwrap()).unwrap();
            jobs::template(&file, &plan, &b).unwrap();
            let value: serde_json::Value =
                serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
            assert_eq!(value["reports"][0]["formats"], serde_json::json!(expected));
            jobs::execute(&plan).unwrap();
        }
    }
    #[test]
    fn original_versions_are_restorable_and_bounded() {
        let d = Scratch::new("versions");
        let p = d.0.join("Kunden.icraft");
        let mut s = Studio::new(None);
        s.path = Some(p.clone());
        for i in 1..=8 {
            s.book.pages[0].name = format!("Seite {i}");
            assert!(s.save(false));
        }
        let saved = versions(&store_for(&p, "Versions").unwrap());
        assert_eq!(saved.len(), 5);
        for (i, v) in saved.iter().enumerate() {
            let bytes = fs::read(v).unwrap();
            let recovered = workspace::decode(&secure::unprotect(&bytes).unwrap(), "").unwrap();
            assert_eq!(recovered.pages[0].name, format!("Seite {}", 7 - i));
        }
        let mut other = Studio::new(None);
        other.load_path(p.clone(), false, String::new()).unwrap();
        other.hub.settings.versions = false;
        other.add_page(false);
        assert!(other.save(false));
        assert_eq!(versions(&store_for(&p, "Versions").unwrap()), saved);
    }
    #[test]
    fn repeat_save_and_failed_write_never_evict_history() {
        let d = Scratch::new("repeats");
        let p = d.0.join("Dokument.icraft");
        let dir = store_for(&p, "Versions").unwrap();
        let mut s = Studio::new(None);
        s.path = Some(p.clone());
        for i in 1..=6 {
            s.book.pages[0].name = format!("Seite {i}");
            assert!(s.save(false));
        }
        let saved = versions(&dir);
        assert_eq!(saved.len(), 5);
        for _ in 0..6 {
            assert!(s.save(false));
        }
        assert_eq!(versions(&dir), saved);
        let old = fs::read(&p).unwrap();
        let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, b"busy").unwrap();
        s.add_page(false);
        assert!(!s.save(false) && s.dirty);
        assert_eq!(fs::read(&p).unwrap(), old);
        assert_eq!(versions(&dir), saved);
        assert_eq!(fs::read(&tmp).unwrap(), b"busy");
    }
    #[test]
    fn protected_save_skips_duplicates_but_keeps_password_changes() {
        let d = Scratch::new("encrypted_repeats");
        let p = d.0.join("Dokument.icraft");
        let dir = store_for(&p, "Versions").unwrap();
        let mut s = Studio::new(None);
        s.path = Some(p.clone());
        s.hub.password = "local-example-pass".into();
        assert!(s.save(false));
        let old = fs::read(&p).unwrap();
        assert!(s.save(false));
        assert!(versions(&dir).is_empty());
        assert_eq!(fs::read(&p).unwrap(), old);
        s.hub.password = "different-example-pass".into();
        assert!(s.save(false));
        assert_eq!(versions(&dir).len(), 1);
        assert_eq!(
            secure::unprotect(&fs::read(&versions(&dir)[0]).unwrap()).unwrap(),
            old
        );
        assert!(workspace::decode(&fs::read(&p).unwrap(), &s.hub.password).is_ok());
        s.hub.password.clear();
        assert!(s.save(false));
        assert_eq!(versions(&dir).len(), 2);
        assert!(workspace::decode(&fs::read(&p).unwrap(), "").is_ok());
    }
    #[test]
    fn refresh_requires_a_matching_local_file_and_interactive_opt_in() {
        let d = Scratch::new("resume");
        let p = d.0.join("Vertrieb.icraft");
        let src = d.0.join("Monate.csv");
        fs::write(&src, "Ort;Preis\nA;10").unwrap();
        let mut s = Studio::new(None);
        s.read_source(src.clone(), false);
        s.accept(false);
        s.path = Some(p.clone());
        s.hub.minutes = 23;
        assert!(s.save(false));
        s.remember_local().unwrap();
        fs::write(&src, "Ort;Preis\nB;40").unwrap();
        for (viewer, foreground) in [(true, true), (false, false), (false, true)] {
            let mut a = Studio::new(None);
            a.viewer_only = viewer;
            a.local_tools.foreground = foreground;
            a.load_path(p.clone(), false, String::new()).unwrap();
            if viewer || !foreground {
                assert!(!a.hub.auto && a.book.bindings.is_empty());
                continue;
            }
            assert!(a.hub.auto && a.local_tools.pending_refresh);
            assert_eq!(a.hub.minutes, 23);
            let ctx = Context::default();
            a.begin_frame(&ctx);
            for _ in 0..200 {
                if a.hub.job.is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
                a.begin_frame(&ctx);
            }
            assert_eq!(a.book.tables[0].rows[0][1], "40");
            assert!(a.dirty);
        }
        s.book.pages[0].name = "Changed".into();
        fs::write(&p, workspace::encode(&s.book, "").unwrap()).unwrap();
        s.local_tools.foreground = true;
        s.load_path(p, false, String::new()).unwrap();
        assert!(!s.hub.auto);
    }
    #[test]
    fn never_persist_remote_sources_for_silent_reconnect() {
        let mut s = Studio::new(None);
        s.book.add(import::parse("t", "A\n1").unwrap());
        s.book.bindings.push(Some(workspace::Source::Odbc(
            "DSN=demo".into(),
            "select 1".into(),
        )));
        assert!(s.seal_offline().is_err());
    }
}
