use crate::*;
use std::time::Instant;
use workspace::{Load, Panel, Source};

impl Studio {
    pub fn tools(&mut self, action: usize) {
        self.hub.cancel();
        match action {
            34 | 44 => {
                self.hub.direct = action == 44;
                // Opening the dialog always starts with the local source.
                self.hub.connector = 0;
                self.hub.replace = false;
                self.hub.panel = Panel::Database;
            }
            35 => self.show(8),
            45 => {
                self.hub.web = web::Options::default();
                self.hub.panel = Panel::Web;
            }
            36 => {
                self.hub.table = self.tab;
                self.hub.panel = Panel::Refresh
            }
            37 => self.hub.panel = Panel::Protection,
            38 => {
                self.hub.copy_mode = 0;
                self.hub.panel = Panel::Copies
            }
            39 => {
                self.export_csv();
                self.hub.sheet = true;
            }
            40 => {
                if let Some(p) = rfd::FileDialog::new()
                    .set_title(crate::locale::tr("Alle Seiten als PDF", "All pages as PDF"))
                    .add_filter("PDF", &["pdf"])
                    .set_file_name(crate::locale::tr("Bericht.pdf", "Report.pdf"))
                    .save_file()
                {
                    if !local(&p) || !extension(&p, "pdf") {
                        self.message(crate::locale::tr(
                            "Bitte eine lokale PDF-Datei wählen.",
                            "Choose a local PDF file.",
                        ));
                        return;
                    }
                    self.begin_pdf(p)
                }
            }
            43 => {
                self.hub.tables_only = false;
                self.hub.panel = Panel::PowerBi;
            }
            41 => {
                self.hub.previous = Some(self.hub.settings.clone());
                self.hub.panel = Panel::Settings
            }
            42 => {
                if self.dirty {
                    self.message(crate::locale::tr(
                        "Bitte vor der Wiederherstellung den aktuellen Bericht speichern.",
                        "Save your current report before restoring a snapshot.",
                    ));
                    return;
                }
                self.hub.scan();
                self.hub.panel = Panel::Recovery;
            }
            _ => {}
        }
    }
    pub fn hub_window(&mut self, ctx: &Context) {
        let pane = self.hub.panel;
        let title = match pane {
            Panel::Database if self.hub.direct => "DirectQuery",
            Panel::Database => crate::locale::tr("Datenbank abfragen", "Database query"),
            Panel::Refresh => crate::locale::tr("Quellen aktualisieren", "Refresh sources"),
            Panel::Protection => crate::locale::tr("Bericht schützen", "Protect report"),
            Panel::Unlock => crate::locale::tr("Bericht entsperren", "Unlock report"),
            Panel::Copies => crate::locale::tr("Weitergeben und Vorlagen", "Sharing and templates"),
            Panel::Settings => crate::locale::tr("Einstellungen", "Settings"),
            Panel::Recovery => crate::locale::tr("Wiederherstellung", "Recovery"),
            Panel::PowerBi => locale::tr("Power BI · Import/Export", "Power BI · Import/Export"),
            Panel::Web => locale::tr("HTML-Bericht lokal speichern", "Save local HTML report"),
            Panel::Export => crate::locale::tr("Daten exportieren", "Export data"),
            Panel::LocalTools => locale::tr("Lokale Werkzeuge", "Local tools"),
            Panel::Progress => crate::locale::tr("Daten werden verarbeitet", "Processing data"),
            Panel::None => return,
        };
        let mut open = true;
        let size = ctx.screen_rect().size();
        Window::new(title).id(Id::new(("studio_dialog",title))).collapsible(false).resizable(false)
        .anchor(Align2::CENTER_CENTER,Vec2::ZERO).open(&mut open).show(ctx,|ui|{
            ui.set_width(515f32.min(size.x-80.));
            ScrollArea::vertical().id_salt(title).auto_shrink([false,true]).max_height((size.y-135.).max(200.)).show(ui,|ui|{
                ui.add_space(6.);
                ui.spacing_mut().item_spacing.y=9.;
                let result=match pane{
                    Panel::Database=>self.database_ui(ui),
                    Panel::Refresh=>self.refresh_ui(ui),
                    Panel::Protection|Panel::Unlock=>self.protection_ui(ui,pane),
                    Panel::Copies=>self.copies_ui(ui),
                    Panel::Recovery=>self.recovery_ui(ui),
                    Panel::Settings=>self.settings_ui(ui),
                    Panel::Web=>self.web_ui(ui),
                    Panel::PowerBi=>self.powerbi_ui(ui),
                    Panel::Export=>self.export_ui(ui),
                    Panel::LocalTools=>self.local_tools_ui(ui),
                    Panel::Progress=>{
                        if let Some(progress)=&self.hub.progress {
                            ui.strong(progress.label());
                        }
                        if ui.button(crate::locale::tr("Abbrechen","Cancel")).clicked(){
                            self.hub.cancel();
                        }
                        ui.horizontal(|ui|{ui.spinner();ui.label(crate::locale::tr("Abbrechen verwirft das Ergebnis. Die Abfrage kann im Hintergrund weiterlaufen.","Cancelling discards the result. The query may continue in the background."));});Ok(())
                    }
                    Panel::None=>Ok(()),
                };
                if let Err(e)=result{self.hub.private_error=e;}
                if !self.hub.private_error.is_empty(){
                    ui.colored_label(Color32::from_rgb(206,79,56),&self.hub.private_error);
                }
            });
        });
        if self.hub.panel == pane && (!open || ctx.input(|i| i.key_pressed(Key::Escape))) {
            self.hub.cancel();
        }
    }
    fn database_ui(&mut self, ui: &mut Ui) -> Result<(), String> {
        ui.label(crate::locale::tr("Datenquelle", "Data source"));
        if combo(
            ui,
            "provider",
            &[
                crate::locale::tr("SQLite · lokale Datenbank", "SQLite · local database"),
                "SQL Server · ODBC",
                "PostgreSQL · ODBC",
                "MySQL · ODBC",
                crate::locale::tr("Andere ODBC-Datenquelle", "Other ODBC data source"),
            ],
            &mut self.hub.connector,
        ) {
            self.hub.connection.clear();
            self.hub.consent = false;
            self.hub.private_error.clear();
        }
        if self.hub.connector == 0 {
            if ui
                .button(crate::locale::tr(
                    "SQLite-Datei wählen …",
                    "Choose SQLite file …",
                ))
                .clicked()
            {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("SQLite", &["db", "sqlite", "sqlite3", "db3"])
                    .add_filter(crate::locale::tr("Alle", "All"), &["*"])
                    .pick_file()
                {
                    if !local(&p) {
                        return Err(crate::locale::tr(
                            "Bitte eine lokale Datei wählen.",
                            "Choose a local file.",
                        )
                        .into());
                    }
                    self.hub.database_path = p;
                }
            }
            ui.monospace(
                self.hub
                    .database_path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
            );
            if ui
                .link(crate::locale::tr(
                    "Tabellen und Ansichten auflisten",
                    "List tables and views",
                ))
                .clicked()
            {
                self.hub.sql="SELECT name, type FROM sqlite_master WHERE type IN ('table','view') ORDER BY name".into();
            }
        } else {
            ui.label(crate::locale::tr(
                "64-Bit-ODBC-Verbindungszeichenfolge",
                "64-bit ODBC connection string",
            ));
            if ui
                .add(
                    TextEdit::singleline(&mut self.hub.connection)
                        .hint_text("DSN=…")
                        .password(true)
                        .desired_width(f32::INFINITY),
                )
                .changed()
            {
                self.hub.consent = false;
            }
            ui.label(crate::locale::tr("Richten Sie einen 64-Bit-DSN mit dem passenden Treiber und einem Konto mit reinen Leserechten ein. Die Abfrage kann eine Verbindung zum Server herstellen. Der Treiber entscheidet über Verbindungsschutz und Protokollierung.","Set up a 64-bit DSN with a matching driver and a read-only account. The query can connect to the server. Connection security and logging depend on the driver."));
            ui.checkbox(
                &mut self.hub.consent,
                crate::locale::tr(
                    "Verbindung über den angegebenen Treiber zulassen",
                    "Allow a connection via the specified driver",
                ),
            );
        }
        ui.label(crate::locale::tr(
            "SQL · eine SELECT-Abfrage",
            "SQL · one SELECT query",
        ));
        ui.add(
            TextEdit::multiline(&mut self.hub.sql)
                .hint_text("SELECT … FROM …")
                .code_editor()
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );
        if self.hub.direct {
            ui.label(locale::tr("Abfrage als Unterabfrage ohne ORDER BY oder Kommentare eingeben. Jede Auswahl fragt die Datenbank erneut ab. Erst beim Übernehmen werden Gruppen im Bericht gespeichert.","Enter a SELECT suitable as a subquery without ORDER BY or comments. Each interaction queries the database. Groups are saved only when pinned."));
        } else if let Some(t) = self.book.tables.get(self.tab) {
            ui.checkbox(
                &mut self.hub.replace,
                if crate::locale::english() {
                    format!("Refresh table “{}” after preview", t.name)
                } else {
                    format!("Tabelle „{}“ nach Vorschau aktualisieren", t.name)
                },
            );
        }
        if !self.hub.direct {
            ui.small(crate::locale::tr("Verbindungsdaten und Abfrage bleiben in dieser Sitzung. Das Ergebnis wird Teil des Berichts.","The connection and query stay in this session. The report stores the result."));
        }
        if primary(
            ui,
            if self.hub.direct {
                locale::tr("Direkt abfragen", "Query live")
            } else {
                crate::locale::tr("Vorschau laden", "Load preview")
            },
        ) {
            let h = &mut self.hub;
            if h.sql.trim().is_empty() {
                return Err(
                    crate::locale::tr("Bitte eine Abfrage eingeben.", "Enter a query.").into(),
                );
            }
            let src = if h.connector == 0 {
                if h.database_path.as_os_str().is_empty() {
                    return Err(crate::locale::tr(
                        "Bitte eine Datenbank wählen.",
                        "Select a database.",
                    )
                    .into());
                }
                Source::Sqlite(h.database_path.clone(), h.sql.clone())
            } else {
                if !h.consent || h.connection.trim().is_empty() {
                    return Err(crate::locale::tr(
                        "Verbindung eintragen und bestätigen.",
                        "Enter and confirm a connection.",
                    )
                    .into());
                }
                h.consent = false;
                Source::Odbc(std::mem::take(&mut h.connection), h.sql.clone())
            };
            h.private_error.clear();
            if h.direct {
                self.direct.connect(src, h.connector, ui.ctx());
                h.cancel();
                self.show(9);
                return Ok(());
            }
            self.run_worker(ui.ctx(), move || src.load().map(|t| Load::Import(t, src)));
        }
        Ok(())
    }
    fn refresh_ui(&mut self, ui: &mut Ui) -> Result<(), String> {
        ui.label(crate::locale::tr("Bei der Aktualisierung werden die Quelldaten neu gelesen und Abfrageschritte erneut angewendet. Manuelle Zeilenänderungen werden ersetzt.","Refresh reads the source and reapplies your query steps. It replaces manual row edits."));
        let names: Vec<_> = self.book.tables.iter().map(|t| t.name.as_str()).collect();
        if names.is_empty() {
            ui.label(crate::locale::tr(
                "Noch keine Tabellen geladen.",
                "No tables loaded yet.",
            ));
            return Ok(());
        }
        combo(ui, "connected", &names, &mut self.hub.table);
        let i = self.hub.table;
        let link = self.book.bindings.get(i).and_then(Option::as_ref);
        ui.strong(link.map_or(
            crate::locale::tr("Keine Quelle verbunden", "No source connected"),
            Source::label,
        ));
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(crate::locale::tr("Datei zuweisen …", "Connect file …"))
                .clicked()
            {
                self.tab = i;
                self.row = None;
                self.hub.cancel();
                self.pick(3, true)
            }
            if ui
                .button(crate::locale::tr("Ordner zuweisen …", "Connect folder …"))
                .clicked()
            {
                self.tab = i;
                self.row = None;
                self.pick_folder(true);
            }
            if ui
                .button(crate::locale::tr(
                    "Datenbank zuweisen …",
                    "Connect database …",
                ))
                .clicked()
            {
                self.tab = i;
                self.row = None;
                self.tools(34);
                self.hub.replace = true;
            }
        });
        let connected = self.book.bindings.iter().flatten().count();
        if connected > 0 {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.book.bindings.get(i).is_some_and(|x| x.is_some()),
                        Button::new(crate::locale::tr(
                            "Auswahl aktualisieren",
                            "Refresh selection",
                        )),
                    )
                    .clicked()
                {
                    self.refresh_linked(ui.ctx(), Some(i))
                }
                if ui
                    .button(if crate::locale::english() {
                        format!("Refresh all ({connected})")
                    } else {
                        format!("Alle aktualisieren ({connected})")
                    })
                    .clicked()
                {
                    self.refresh_linked(ui.ctx(), None)
                }
            });
            if ui
                .checkbox(
                    &mut self.hub.auto,
                    crate::locale::tr(
                        "Regelmäßig in der Berichtsansicht aktualisieren",
                        "Refresh periodically in report view",
                    ),
                )
                .changed()
            {
                self.hub.last_tick = Some(Instant::now())
            }
            if self.hub.auto {
                ui.add(
                    DragValue::new(&mut self.hub.minutes)
                        .range(1..=1440)
                        .suffix(" min"),
                );
            }
        }
        ui.small(crate::locale::tr("Der Zeitplan hier gilt für diese Sitzung. Unter „Lokale Aktualisierung“ lässt sich der automatische Start für Dateien, Ordner und SQLite speichern.","This schedule lasts for this session. Use Local refresh to remember automatic startup for files, folders and SQLite."));
        self.profile_controls(ui, connected)?;
        Ok(())
    }
    fn protection_ui(&mut self, ui: &mut Ui, pane: Panel) -> Result<(), String> {
        let lock = pane == Panel::Protection;
        if lock {
            ui.label(crate::locale::tr("Das Kennwort schützt die gesamte Berichtsdatei. Bewahren Sie es getrennt auf. Ohne Kennwort ist eine Wiederherstellung nicht möglich. Bereits vorhandene Kopien bleiben unverändert.","The password protects the entire report file. Keep a separate record of it. Lost passwords cannot be recovered. Previous copies remain unchanged."));
            ui.strong(if self.hub.password.is_empty() {
                crate::locale::tr("Aktuell ohne Kennwort", "Currently unprotected")
            } else {
                crate::locale::tr("Kennwortschutz aktiv", "Password protection active")
            });
        }
        ui.label(crate::locale::tr("Kennwort", "Password"));
        ui.add(
            TextEdit::singleline(&mut self.hub.code)
                .password(true)
                .desired_width(f32::INFINITY),
        );
        if lock {
            ui.label(crate::locale::tr(
                "Kennwort wiederholen · mindestens 12 Zeichen",
                "Repeat password · at least 12 characters",
            ));
            ui.add(
                TextEdit::singleline(&mut self.hub.confirm)
                    .password(true)
                    .desired_width(f32::INFINITY),
            );
            if primary(
                ui,
                crate::locale::tr(
                    "Verschlüsselt speichern unter …",
                    "Save encrypted report as …",
                ),
            ) {
                if self.hub.code.chars().count() < 12 || self.hub.code != self.hub.confirm {
                    return Err(crate::locale::tr("Bitte zwei übereinstimmende Kennwörter mit mindestens 12 Zeichen verwenden.","Use matching passwords with at least 12 characters.").into());
                }
                let old =
                    std::mem::replace(&mut self.hub.password, std::mem::take(&mut self.hub.code));
                self.hub.confirm.clear();
                if self.save(true) {
                    self.hub.cancel()
                } else {
                    self.hub.password = old;
                    if self.dialog == Dialog::Error {
                        self.hub.cancel()
                    }
                }
            }
            if !self.hub.password.is_empty()
                && ui
                    .button(crate::locale::tr(
                        "Ohne Kennwort speichern unter …",
                        "Save without a password as …",
                    ))
                    .clicked()
            {
                let old = std::mem::take(&mut self.hub.password);
                if self.save(true) {
                    self.hub.cancel()
                } else {
                    self.hub.password = old;
                    if self.dialog == Dialog::Error {
                        self.hub.cancel()
                    }
                }
            }
        } else if primary(ui, crate::locale::tr("Entsperren", "Unlock"))
            || ui.input(|i| i.key_pressed(Key::Enter))
        {
            let (p, rescue) = self
                .hub
                .unlock
                .clone()
                .ok_or(crate::locale::tr("Datei fehlt.", "Missing file."))?;
            let pass = std::mem::take(&mut self.hub.code);
            if pass.is_empty() {
                return Err(crate::locale::tr(
                    "Bitte das Kennwort eingeben.",
                    "Enter the password.",
                )
                .into());
            }
            self.load_path(p, rescue, pass)?;
        }
        Ok(())
    }
    fn settings_ui(&mut self, ui: &mut Ui) -> Result<(), String> {
        let h = &mut self.hub;
        ui.strong(crate::locale::tr("Oberfläche", "Appearance"));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut h.settings.english, false, "Deutsch");
            ui.selectable_value(&mut h.settings.english, true, "English");
        });
        ui.checkbox(
            &mut h.settings.dark,
            crate::locale::tr("Dunkelmodus", "Dark mode"),
        );
        ui.separator();
        ui.strong(crate::locale::tr("Arbeitsstand", "Work in progress"));
        ui.checkbox(
            &mut h.settings.recovery,
            crate::locale::tr(
                "Automatische Wiederherstellung im lokalen Profil",
                "Automatic recovery in your local profile",
            ),
        );
        ui.checkbox(
            &mut h.settings.versions,
            locale::tr(
                "Fünf Vorversionen pro Datei im lokalen Profil sichern",
                "Keep five earlier versions per file in the local profile",
            ),
        );
        if h.settings.recovery {
            ui.add(
                Slider::new(&mut h.settings.seconds, 15..=600)
                    .text(crate::locale::tr("Sekunden", "Seconds")),
            );
        }
        ui.small(crate::locale::tr("Der lokale Zwischenstand wird für das aktuelle Windows-Konto geschützt. Bei Berichten mit Kennwort bleibt auch das Kennwort erforderlich.","Recovery data is protected for your Windows account. Password-protected reports still require their password."));
        ui.add(
            Slider::new(&mut h.settings.history, 1..=48)
                .text(crate::locale::tr("Rückgängig-Schritte", "Undo steps")),
        );
        ui.small(crate::locale::tr(
            "Bei großen Tabellen werden weniger Bearbeitungsstände im Arbeitsspeicher gehalten.",
            "Large tables retain fewer steps to reduce memory use.",
        ));
        if primary(
            ui,
            crate::locale::tr("Einstellungen speichern", "Save settings"),
        ) {
            h.settings.save()?;
            if !h.settings.recovery {
                if let Some(file) = h.recovery_file.take() {
                    let _ = fs::remove_file(file);
                }
                h.snapshot = 0;
            }
            h.previous = None;
            h.cancel()
        }
        ui.small("InsightCraft 1.7.1   ·   Windows x64   ·   MIT");
        Ok(())
    }
    fn recovery_ui(&mut self, ui: &mut Ui) -> Result<(), String> {
        if self.hub.candidates.is_empty() {
            ui.label(crate::locale::tr(
                "Keine früheren Arbeitsstände gefunden.",
                "No previous snapshots found.",
            ));
            return Ok(());
        }
        ui.label(crate::locale::tr("Nicht gespeicherte Arbeit gefunden. Geöffnete Zwischenstände werden erst beim Speichern oder bewussten Verwerfen entfernt.","Unsaved work found. Restored snapshots are kept until you save or explicitly discard your work."));
        for p in self.hub.candidates.clone() {
            let age = fs::metadata(&p)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|v| v.elapsed().ok())
                .map_or(0, |t| t.as_secs() / 60);
            let mut action = 0;
            ui.horizontal(|ui| {
                ui.label(if crate::locale::english() {
                    format!("{age} min ago")
                } else {
                    format!("Vor {age} min")
                });
                if ui
                    .button(crate::locale::tr("Wiederherstellen", "Restore"))
                    .clicked()
                {
                    action = 1
                }
                if ui
                    .button(crate::locale::tr("Verwerfen", "Discard"))
                    .clicked()
                {
                    action = 2
                }
            });
            if action == 1 {
                self.load_path(p, true, String::new())?;
                break;
            }
            if action == 2 {
                fs::remove_file(&p).map_err(|e| e.to_string())?;
                self.hub.scan();
                break;
            }
        }
        Ok(())
    }
    pub fn sharing_copy(&self, mode: usize) -> Result<Book, String> {
        let mut out = Book::default();
        if mode == 0 {
            out = self.book.clone();
            out.bindings.clear();
            for table in &mut out.tables {
                *table = Arc::new(Table {
                    name: table.name.clone(),
                    columns: table.columns.clone(),
                    rows: vec![],
                });
            }
            for page in &mut out.pages {
                page.bookmarks.clear();
                page.filters.clear()
            }
            // A serialization round trip discards the in-memory source snapshots too.
            out = serde_json::from_slice(&serde_json::to_vec(&out).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        } else {
            let masks = self.book.masks(self.page);
            let page = &self.book.pages[self.page];
            out.pages[0].name = page.name.clone();
            out.pages[0].size = page.size;
            for c in &page.charts {
                if c.kind == Kind::Text {
                    let mut text = Chart::new(Kind::Text, 0, None, 0);
                    text.title = c.title.clone();
                    text.bounds = c.bounds;
                    text.color = c.color;
                    out.pages[0].charts.push(text);
                    continue;
                }
                let t = self.book.result_table_page(c, &masks, Some(self.page))?;
                let index = out.tables.len();
                out.add(t);
                let mut v = Chart::new(
                    if matches!(c.options.mode, MATRIX | STACKED | STACKED_PERCENT) {
                        Kind::Table
                    } else {
                        c.kind
                    },
                    index,
                    Some(&out.tables[index]),
                    0,
                );
                v.x = Some(0);
                v.y = Some(1);
                v.agg = 0;
                v.bounds = c.bounds;
                v.color = c.color;
                v.labels = c.labels;
                v.title = c.published_heading(&self.book);
                if matches!(c.options.mode, GAUGE | WATERFALL | KPI) {
                    v.options.mode = c.options.mode;
                    v.options.target = c.options.target;
                    v.order = c.order;
                }
                if c.options.mode == GEO || c.options.raw_points {
                    v.options.mode = c.options.mode;
                    v.options.raw_points = c.options.raw_points;
                }
                if c.options.mode == COMBO {
                    v.options.mode = COMBO;
                    v.options.detail = Some(2);
                }
                if matches!(c.options.mode, MATRIX | STACKED | STACKED_PERCENT) {
                    v.y = Some(out.tables[index].columns.len() - 1);
                    v.kind = Kind::Table;
                    v.title
                        .push_str(crate::locale::tr(" · Zeilenergebnisse", " · Row results"));
                } else if c.kind == Kind::Ring
                    && (!matches!(c.agg, 0 | 2 | 5) || !c.options.measure.is_empty())
                {
                    v.kind = Kind::Table;
                    v.options.mode = 0;
                }
                out.pages[0].charts.push(v);
            }
        }
        out.validate()?;
        Ok(out)
    }
    fn copies_ui(&mut self, ui: &mut Ui) -> Result<(), String> {
        ui.radio_value(
            &mut self.hub.copy_mode,
            0,
            crate::locale::tr(
                "Vorlage ohne Datenzeilen und Seitenfilter",
                "Template without data rows or page filters",
            ),
        );
        ui.radio_value(
            &mut self.hub.copy_mode,
            1,
            crate::locale::tr(
                "Ergebniskopie der aktuellen Seite",
                "Results from the current page",
            ),
        );
        let template = self.hub.copy_mode == 0;
        ui.label(if template{
            crate::locale::tr("Erhält Tabellenstruktur, Abfrageschritte, Formeln, Beschriftungen und Layout. Auch feste Werte in Formeln oder Ersetzungen werden übernommen.","Keeps schema, query steps, formulas, labels and layout. Includes literal values from formulas and replacements.")
        }else{
            crate::locale::tr("Übernimmt alle Ergebnisgruppen der Visuals einschließlich Kategorien außerhalb des sichtbaren Ausschnitts. Jede Auswertung erhält eine eigene Tabelle. Keine Quelldaten, Abfragen oder Verbindungen außerhalb der Ergebnisse. Komplexe Visuals werden vereinfacht.","Includes every group in the results, even categories beyond the visible area. Each visual gets a separate table. Source rows, queries and connections outside the results are omitted. Complex visuals are simplified.")
        });
        if !template {
            ui.small(crate::locale::tr(
                "Karten und Punktdiagramme können einzelne Standort- oder Quelldaten enthalten.",
                "Maps and scatter plots may contain individual coordinates or source values.",
            ));
        }
        ui.strong(if self.hub.password.is_empty() {
            crate::locale::tr("Kopie ohne Kennwortschutz", "Unprotected copy")
        } else {
            crate::locale::tr(
                "Kopie mit demselben Kennwort",
                "Copy uses the same password",
            )
        });
        ui.checkbox(
            &mut self.hub.consent,
            crate::locale::tr(
                "Ich prüfe Namen, Werte und Beschriftungen vor der Weitergabe.",
                "I will check names, values and labels before sharing.",
            ),
        );
        if ui
            .add_enabled(
                self.hub.consent,
                Button::new(crate::locale::tr("Kopie speichern …", "Save copy …")),
            )
            .clicked()
        {
            let ext = if template { "ictemplate" } else { "icraft" };
            let data = self.sharing_copy(self.hub.copy_mode)?;
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("InsightCraft", &[ext])
                .set_file_name(if crate::locale::english() {
                    format!("Copy.{ext}")
                } else {
                    format!("Kopie.{ext}")
                })
                .save_file()
            {
                if !local(&p)
                    || !extension(&p, ext)
                    || self.path.as_ref().is_some_and(|orig| {
                        orig.to_string_lossy()
                            .eq_ignore_ascii_case(&p.to_string_lossy())
                    })
                {
                    return Err(crate::locale::tr(
                        "Bitte einen anderen lokalen Dateinamen mit passender Endung wählen.",
                        "Choose a different local file name with the correct extension.",
                    )
                    .into());
                }
                workspace::write_report(&data, &p, &self.hub.password)?;
                self.hub.cancel();
                self.status = crate::locale::tr("Kopie gespeichert", "Copy saved").into();
            }
        }
        Ok(())
    }
}
