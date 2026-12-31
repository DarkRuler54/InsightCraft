#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod atlas;
mod batch;
mod bookmarks;
mod charts;
mod database;
mod dataview;
mod designer;
mod direct;
mod file_menu;
mod formula;
mod import;
#[cfg(test)]
mod interaction_tests;
mod local_tools;
mod locale;
mod migration;
mod model;
mod panels;
mod powerbi;
mod print_studio;
mod project;
mod publish;
mod query;
mod relative;
mod report;
mod scenario;
mod secure;
mod shell;
mod ui;
mod web;
#[cfg(test)]
mod workflow_tests;
mod workspace;
mod workspace_ui;
mod xlsx;
use eframe::egui::*;
use model::*;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use ui::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Dialog {
    #[default]
    None,
    File,
    Sources,
    Paste,
    Preview,
    Help,
    Privacy,
    Confirm,
    DeleteTable,
    DeletePage,
    Rename,
    Commands,
    Error,
}
#[derive(Clone, Default)]
enum Pending {
    #[default]
    None,
    New,
    Open(Option<PathBuf>),
    Layout(PathBuf),
    Converted(Box<Book>),
    Practice,
    Close,
}
#[derive(Default)]
struct Studio {
    viewer: bool,
    viewer_only: bool,
    local_tools: local_tools::Tools,
    hub: workspace::Hub,
    direct: direct::Session,
    print: publish::Pages,
    analyses: Vec<model::Analysis>,
    book: Book,
    path: Option<PathBuf>,
    dirty: bool,
    history: Vec<Book>,
    redo: Vec<Book>,
    pending: Pending,
    allow_close: bool,
    view: u8,
    ribbon: usize,
    tab: usize,
    col: usize,
    page: usize,
    selected: Option<usize>,
    row: Option<usize>,
    cell: String,
    search_data: String,
    dialog: Dialog,
    recent: Vec<PathBuf>,
    err: String,
    status: String,
    field_search: String,
    cmd: String,
    paste: String,
    name: String,
    expression: String,
    new_col: String,
    filter: Filter,
    link: model::Link,
    preview: Vec<Table>,
    quality: Option<import::Profile>,
    chosen: Vec<bool>,
    sample: usize,
    preview_path: Option<PathBuf>,
    preview_paths: Vec<PathBuf>,
    refresh: bool,
    zoom: f32,
    canvas: Option<Rect>,
    bookmark_name: String,
    filters_open: bool,
    hide_vis: bool,
    hide_data: bool,
    hide_ribbon: bool,
    format: bool,
    fullscreen: bool,
    screenshot: Option<PathBuf>,
    export: Option<PathBuf>,
    frames: usize,
    export_frames: usize,
    cache: Option<Vec<Vec<bool>>>,
    series: Vec<Option<Vec<(String, f64)>>>,
    designer: designer::Designer,
}
impl Studio {
    fn new(screenshot: Option<PathBuf>) -> Self {
        Self {
            view: 2,
            screenshot,
            ..Self::default()
        }
    }
    fn invalidate(&mut self) {
        self.cache = None;
        self.series.clear();
        self.analyses.clear();
    }
    fn safe_indices(&mut self) {
        self.page = self.page.min(self.book.pages.len() - 1);
        self.tab = self.tab.min(self.book.tables.len().saturating_sub(1));
        self.col = self
            .book
            .tables
            .get(self.tab)
            .map_or(0, |t| self.col.min(t.columns.len() - 1));
        self.selected = self.selected.filter(|&i| {
            self.book.pages[self.page]
                .charts
                .get(i)
                .is_some_and(|c| !c.design.hidden)
        });
        self.filter.table = self
            .filter
            .table
            .min(self.book.tables.len().saturating_sub(1));
        self.filter.col = self
            .book
            .tables
            .get(self.filter.table)
            .map_or(0, |t| self.filter.col.min(t.columns.len() - 1));
        self.link.from = self.link.from.min(self.book.tables.len().saturating_sub(1));
        self.link.to = self.link.to.min(self.book.tables.len().saturating_sub(1));
    }
    fn mark(&mut self) {
        self.hub.revision = self.hub.revision.wrapping_add(1);
        // Keep the number of retained snapshots bounded on wide tables.
        let cells = self
            .book
            .tables
            .iter()
            .map(|t| t.rows.len().saturating_mul(t.columns.len()))
            .sum::<usize>();
        let keep = self
            .hub
            .settings
            .history
            .clamp(1, 48)
            .min(6_000_000usize.checked_div(cells).unwrap_or(48).max(1));
        while self.history.len() >= keep {
            self.history.remove(0);
        }
        self.history.push(self.book.clone());
        self.redo.clear();
        self.dirty = true;
        self.invalidate();
        self.status.clear();
    }
    fn undo(&mut self, again: bool) {
        let (src, dst) = if again {
            (&mut self.redo, &mut self.history)
        } else {
            (&mut self.history, &mut self.redo)
        };
        if let Some(b) = src.pop() {
            self.hub.revision = self.hub.revision.wrapping_add(1);
            dst.push(std::mem::replace(&mut self.book, b));
            self.dirty = true;
            self.row = None;
            self.designer.clear();
            self.safe_indices();
            self.invalidate();
            self.status = if again {
                crate::locale::tr("Wiederhergestellt", "Restored")
            } else {
                crate::locale::tr("Rückgängig", "Undo")
            }
            .into();
        }
    }
    fn message(&mut self, err: &str) {
        self.err = err.into();
        self.dialog = Dialog::Error;
    }
    fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or(crate::locale::tr("Unbenannt", "Untitled").into())
    }
    fn show(&mut self, view: u8) {
        self.view = view;
        self.status.clear();
        self.fullscreen = false;
        if view != 2 {
            self.ribbon = 0;
        }
    }
    fn switch_page(&mut self, i: usize) {
        self.page = i;
        self.designer.clear();
        self.selected = None;
        self.invalidate();
        self.zoom = 0.;
        self.show(2);
    }
    fn add_page(&mut self, duplicate: bool) {
        let mut p = if duplicate {
            self.book.pages[self.page].clone()
        } else {
            Page::default()
        };
        let name = if duplicate {
            if crate::locale::english() {
                format!("{} – Copy", p.name)
            } else {
                format!("{} – Kopie", p.name)
            }
        } else {
            if crate::locale::english() {
                format!("Page {}", self.book.pages.len() + 1)
            } else {
                format!("Seite {}", self.book.pages.len() + 1)
            }
        };
        p.name = unique(&name, self.book.pages.iter().map(|p| p.name.as_str()));
        self.mark();
        self.book.pages.push(p);
        self.switch_page(self.book.pages.len() - 1)
    }
    fn add_chart(&mut self, kind: Kind, change: bool) {
        self.show(2);
        self.designer.clear();
        self.mark();
        let page = &mut self.book.pages[self.page];
        if let Some(i) = self
            .selected
            .filter(|&i| change && kind != Kind::Text && page.charts[i].kind != Kind::Text)
        {
            page.charts[i].kind = kind;
            page.charts[i].design.reset_plot();
            page.charts[i].options.mode = 0;
            page.charts[i].options.raw_points = false;
            page.charts[i].options.detail = None;
        } else {
            self.selected = Some(page.charts.len());
            let mut c = Chart::new(
                kind,
                self.tab,
                self.book.tables.get(self.tab).map(Arc::as_ref),
                page.charts.len(),
            );
            c.place(&page.charts);
            page.charts.push(c);
        }
        self.format = kind == Kind::Text;
        self.hide_vis = false;
    }
    fn remove_chart(&mut self) {
        self.remove_selection();
    }
    fn duplicate_chart(&mut self) {
        self.duplicate_selection();
    }
    fn save(&mut self, ask: bool) -> bool {
        let path = if ask || self.path.is_none() {
            let Ok(dir) = folder() else {
                self.message(crate::locale::tr(
                    "Benutzerprofil nicht verfügbar.",
                    "User profile unavailable.",
                ));
                return false;
            };
            if let Err(e) = fs::create_dir_all(&dir) {
                self.message(&e.to_string());
                return false;
            }
            let Some(p) = rfd::FileDialog::new()
                .set_title(crate::locale::tr("Bericht speichern", "Save report"))
                .set_directory(dir)
                .add_filter(
                    crate::locale::tr("InsightCraft-Bericht", "InsightCraft report"),
                    &["icraft"],
                )
                .set_file_name(format!("{}.icraft", self.title()))
                .save_file()
            else {
                return false;
            };
            if !extension(&p, "icraft") {
                self.message(crate::locale::tr(
                    "Bitte die Endung .icraft verwenden.",
                    "Please use the .icraft extension.",
                ));
                return false;
            }
            p
        } else {
            self.path.clone().unwrap()
        };
        let write = || -> Result<u64, String> {
            if self.hub.settings.versions && self.path.as_deref() == Some(&path) && path.is_file() {
                return local_tools::save_with_history(
                    &path,
                    self.hub.file_version,
                    &self.book,
                    &self.hub.password,
                );
            }
            let encoded = workspace::encode(&self.book, &self.hub.password)?;
            if self.path.as_deref() == Some(&path)
                && self.hub.file_version.is_some()
                && workspace::current_version(&path).ok() != self.hub.file_version
            {
                return Err(locale::tr("Die geöffnete Datei wurde inzwischen geändert, verschoben oder gesperrt. Speichern Sie Ihre Änderungen über „Speichern unter“ in einer neuen Datei.",
                    "The open file has changed, moved or become unavailable. Use Save as to keep your changes in a new file.").into());
            }
            workspace::atomic(&path, &encoded)?;
            Ok(workspace::file_version(&encoded))
        };
        match write() {
            Ok(version) => {
                self.hub.file_version = Some(version);
                let refresh = self.local_tools.resume && self.path.as_ref() == Some(&path);
                self.path = Some(path);
                self.local_tools.resume = refresh;
                self.local_tools.versions = None;
                self.local_tools.alternate_history = None;
                self.dirty = false;
                self.hub.clear_snapshot();
                self.status = crate::locale::tr("Bericht gespeichert", "Report saved").into();
                if refresh {
                    if let Err(e) = self.remember_local() {
                        self.local_tools.resume = false;
                        self.status = format!("{} · {e}", self.status);
                    }
                }
                true
            }
            Err(e) => {
                self.message(&e);
                false
            }
        }
    }
    fn request(&mut self, next: Pending) {
        self.pending = next;
        if self.dirty {
            self.dialog = Dialog::Confirm
        } else {
            self.proceed()
        }
    }
    fn proceed(&mut self) {
        self.dialog = Dialog::None;
        match std::mem::take(&mut self.pending) {
            Pending::None => (),
            Pending::Close => {
                self.allow_close = true;
                self.hub.clear_snapshot();
            }
            Pending::New => self.replace_report(Book::default(), None, String::new(), None),
            Pending::Practice => {
                let book = serde_json::from_str(include_str!("../docs/training.icraft"))
                    .expect("verified example");
                self.replace_report(book, None, String::new(), None);
                self.dirty = true;
            }
            Pending::Converted(book) => {
                let n = book.tables.len();
                let rows = book.tables.iter().map(|t| t.rows.len()).sum::<usize>();
                let (links, measures) = (book.links.len(), book.measures.len());
                self.replace_report(*book, None, String::new(), None);
                self.dirty = true;
                self.message(&if locale::english(){format!("{n} tables · {rows} rows · {links} links · {measures} measures. Partial import. Check fields, calculations and permissions.")}else{format!("{n} Tabellen · {rows} Zeilen · {links} Beziehungen · {measures} Kennzahlen. Teilimport. Bitte Felder, Berechnungen und Rechte prüfen.")});
            }
            Pending::Layout(p) => match migration::import(&p) {
                Ok((book, notice)) => {
                    self.replace_report(book, None, String::new(), None);
                    self.dirty = true;
                    self.message(&notice)
                }
                Err(e) => self.message(&e),
            },
            Pending::Open(path) => {
                let path = path.or_else(|| {
                    let mut d = rfd::FileDialog::new()
                        .set_title(crate::locale::tr("Bericht öffnen", "Open report"))
                        .add_filter("InsightCraft", &["icraft", "ictemplate"]);
                    if let Ok(p) = folder() {
                        if p.exists() {
                            d = d.set_directory(p)
                        }
                    }
                    d.pick_file()
                });
                let Some(p) = path else { return };
                if let Err(e) = self.load_path(p, false, String::new()) {
                    self.message(&e)
                }
            }
        }
    }
    fn pick(&mut self, k: usize, refresh: bool) {
        self.dialog = Dialog::None;
        let exts: &[&str] = match k {
            0 => &["xlsx", "ods"],
            1 => &["csv", "txt", "tsv"],
            2 => &["json", "ndjson", "jsonl"],
            _ => import::EXTENSIONS,
        };
        let picker = rfd::FileDialog::new()
            .set_title(if refresh {
                crate::locale::tr(
                    "Aktualisierte Quelldatei auswählen",
                    "Select updated source file",
                )
            } else {
                crate::locale::tr("Daten abrufen", "Get data")
            })
            .add_filter(crate::locale::tr("Lokale Dateien", "Local files"), exts);
        if refresh {
            if let Some(path) = picker.pick_file() {
                self.read_source(path, true)
            }
        } else if let Some(paths) = picker.pick_files() {
            self.read_selection(paths);
        }
    }
    fn read_selection(&mut self, mut paths: Vec<PathBuf>) {
        if paths.len() < 2 {
            if let Some(p) = paths.pop() {
                self.read_source(p, false)
            }
            return;
        }
        self.import_files(paths, false);
    }
    fn read_source(&mut self, p: PathBuf, refresh: bool) {
        if local(&p) && p.is_dir() {
            self.import_files(vec![p], refresh);
            return;
        }
        if ["pbip", "pbir", "pbix", "pbit"]
            .iter()
            .any(|e| extension(&p, e))
        {
            self.request(Pending::Layout(p));
            return;
        }
        if extension(&p, "icraft") || extension(&p, "ictemplate") {
            self.request(Pending::Open(Some(p)));
            return;
        }
        if !refresh
            && ["xls", "xlsb", "duckdb", "parquet", "mdb", "accdb", "pdf"]
                .iter()
                .any(|e| extension(&p, e))
        {
            self.local_tools.text.clear();
            self.hub.adapter_source = (local(&p) && p.is_file()).then_some(p);
            self.hub.private_error.clear();
            self.local_tools.tab = 4;
            self.hub.panel = workspace::Panel::LocalTools;
            return;
        }
        self.import_files(vec![p], refresh);
    }
    fn accept(&mut self, edit: bool) {
        let rows_loaded = if self.refresh {
            self.preview.get(self.sample).map_or(0, |t| t.rows.len())
        } else {
            self.preview
                .iter()
                .zip(&self.chosen)
                .filter(|(_, b)| **b)
                .map(|(t, _)| t.rows.len())
                .sum::<usize>()
        };
        let binding = |index: usize, t: &Table| {
            self.preview_paths
                .get(index)
                .or(self.preview_path.as_ref())
                .cloned()
                .map(|p| workspace::Source::File(p, t.name.clone()))
                .or_else(|| self.hub.preview.clone())
        };
        if self.refresh {
            let Some(t) = self.preview.get(self.sample) else {
                return;
            };
            let src = binding(self.sample, t);
            let mut next = self.book.clone();
            let t = std::mem::take(&mut self.preview[self.sample]);
            if let Err(e) = query::refresh(&mut next, self.tab, t).and_then(|_| next.validate()) {
                self.discard_preview();
                self.message(&e);
                return;
            }
            next.bindings.resize(next.tables.len(), None);
            next.bindings[self.tab] = src;
            self.mark();
            self.book = next;
        } else {
            if !self.chosen.iter().any(|b| *b) {
                return;
            }
            let incoming = self
                .preview
                .iter()
                .enumerate()
                .map(|(i, t)| binding(i, t))
                .collect::<Vec<_>>();
            self.mark();
            self.tab = self.book.tables.len();
            for ((t, chosen), src) in self.preview.drain(..).zip(&self.chosen).zip(incoming) {
                if *chosen {
                    self.book.add(t);
                    self.book.bindings.resize(self.book.tables.len(), None);
                    *self.book.bindings.last_mut().unwrap() = src;
                }
            }
        }
        self.discard_preview();
        self.selected = None;
        self.col = 0;
        self.row = None;
        self.search_data.clear();
        self.paste.clear();
        self.dialog = Dialog::None;
        self.show(if edit { 5 } else { 2 });
        self.hide_data = false;
        self.field_search.clear();
        self.status = if crate::locale::english() {
            format!("{} rows loaded", rows_loaded)
        } else {
            format!("{} Zeilen geladen", rows_loaded)
        };
    }
    fn discard_preview(&mut self) {
        self.quality = None;
        self.preview.clear();
        self.hub.preview = None;
        self.chosen.clear();
        self.preview_path = None;
        self.preview_paths.clear();
        self.refresh = false;
    }
    fn export_page(&mut self, pdf: bool) {
        let ext = if pdf { "pdf" } else { "png" };
        if let Some(p) = rfd::FileDialog::new()
            .set_title(crate::locale::tr(
                "Aktuelle Seite exportieren",
                "Export current page",
            ))
            .add_filter(
                if pdf {
                    crate::locale::tr("PDF-Dokument", "PDF document")
                } else {
                    crate::locale::tr("PNG-Bild", "PNG image")
                },
                &[ext],
            )
            .set_file_name(if crate::locale::english() {
                format!("Report.{ext}")
            } else {
                format!("Bericht.{ext}")
            })
            .save_file()
        {
            if !extension(&p, ext) || !model::local(&p) {
                self.message(crate::locale::tr(
                    "Bitte einen lokalen Pfad mit passender Dateiendung wählen.",
                    "Choose a local file with the correct extension.",
                ));
                return;
            }
            self.export = Some(p);
            self.export_frames = 0;
            self.show(2);
        }
    }
    fn keys(&mut self, ctx: &Context) {
        if self.dialog != Dialog::None
            || self.hub.panel != workspace::Panel::None
            || self.export.is_some()
        {
            return;
        }
        let typing = ctx.wants_keyboard_input();
        if self.viewer {
            self.viewer_keys(ctx);
            return;
        }
        if self.fullscreen && ctx.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::F11)) {
            self.fullscreen = false;
            self.restore_view();
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            return;
        }
        if self.fullscreen {
            if ctx.input(|i| {
                i.key_pressed(Key::PageUp)
                    || i.key_pressed(Key::PageDown)
                    || i.key_pressed(Key::ArrowLeft)
                    || i.key_pressed(Key::ArrowRight)
            }) {
                self.viewer_keys(ctx);
            }
            return;
        }
        let key = |mods, k| ctx.input_mut(|i| i.consume_key(mods, k));
        if key(Modifiers::ALT, Key::F) {
            self.open_backstage();
        } else if key(Modifiers::CTRL | Modifiers::SHIFT, Key::S) {
            self.save(true);
        } else if key(Modifiers::CTRL, Key::S) {
            self.save(false);
        } else if key(Modifiers::CTRL, Key::O) {
            self.request(Pending::Open(None))
        } else if key(Modifiers::CTRL, Key::N) {
            self.request(Pending::New)
        } else if key(Modifiers::CTRL, Key::K) {
            self.cmd.clear();
            self.dialog = Dialog::Commands
        } else if key(Modifiers::NONE, Key::F1) {
            self.dialog = Dialog::Help;
        } else if key(Modifiers::NONE, Key::F11) {
            self.show(2);
            self.capture_view();
            self.fullscreen = !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
        } else if !typing {
            if key(Modifiers::CTRL, Key::Z) {
                self.undo(false)
            } else if key(Modifiers::CTRL, Key::Y) {
                self.undo(true)
            } else if key(Modifiers::NONE, Key::Escape) {
                self.selected = None;
                self.fullscreen = false;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            } else if self.view == 2 && self.design_key(ctx) {
                // Handled on the canvas.
            } else if self.view == 2 && key(Modifiers::NONE, Key::Delete) {
                self.remove_chart()
            } else if self.view == 2 && key(Modifiers::CTRL, Key::D) {
                self.duplicate_chart()
            }
        }
    }
}
fn extension(p: &Path, ext: &str) -> bool {
    p.extension().is_some_and(|s| s.eq_ignore_ascii_case(ext))
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.draw(ctx)
    }
}
impl Studio {
    fn draw(&mut self, ctx: &Context) {
        // Keep controls reachable even at the DPI-adjusted minimum window size.
        let native_size = ctx.screen_rect().size() * ctx.zoom_factor();
        let zoom = (native_size.x / 935.)
            .min(native_size.y / 630.)
            .clamp(0.60, 1.);
        if (ctx.zoom_factor() - zoom).abs() > 0.006 {
            ctx.set_zoom_factor(zoom);
        }

        locale::set(
            self.hub.settings.english,
            self.hub.settings.dark && self.export.is_none() && !self.fullscreen,
            ctx,
        );
        self.safe_indices();
        self.begin_frame(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty && !self.allow_close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hub.job = None;
            self.hub.cancel();
            if self.export.is_some() {
                self.finish_export(Ok(()))
            }
            if self.viewer || self.fullscreen {
                self.restore_view();
                self.viewer = false;
                self.fullscreen = false;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            }
            self.request(Pending::Close)
        }
        self.keys(ctx);
        if self.dialog == Dialog::None
            && self.hub.panel == workspace::Panel::None
            && !self.fullscreen
            && !self.viewer
            && self.export.is_none()
        {
            let files = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect()
            });
            self.read_selection(files);
        }
        if self.allow_close {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let title = format!(
            "{}{}  –  InsightCraft",
            self.title(),
            if self.dirty { " *" } else { "" }
        );
        ctx.send_viewport_cmd(ViewportCommand::Title(title));
        CentralPanel::default()
            .frame(Frame::NONE.fill(paper()))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                if !matches!(self.dialog, Dialog::None | Dialog::File)
                    || self.hub.panel != workspace::Panel::None
                {
                    ui.disable();
                }
                if self.viewer && self.export.is_none() {
                    self.view_report(ui, r);
                    return;
                }
                if self.fullscreen || self.export.is_some() {
                    self.render_canvas(ui, r, true);
                    return;
                }
                let work = self.chrome(ui, r);
                self.safe_indices();
                match self.view {
                    5 => self.dataview(ui, work),
                    4 => self.relationships(ui, work),
                    6 => self.computation(ui, work),
                    7 => self.structure(ui, work),
                    8 => self.query_editor(ui, work),
                    9 => self.direct_view(ui, work),
                    _ => self.report(ui, work),
                }
            });
        if self.dialog != Dialog::None {
            self.dialogs(ctx);
        }
        if self.hub.panel != workspace::Panel::None {
            self.hub_window(ctx)
        }
        self.frames += 1;
        if self.export.is_some() {
            self.export_frames += 1;
            if self.export_frames > 360 || ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.finish_export(Err(crate::locale::tr(
                    "Export abgebrochen.",
                    "Export cancelled.",
                )
                .into()))
            }
        }
        if self.screenshot.is_some() || self.export.is_some() {
            ctx.request_repaint();
            if self.frames == 120 && self.screenshot.is_some()
                || self.export_frames == 4 && self.export.is_some()
            {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            let got = ctx.input(|i| {
                i.events.iter().find_map(|e| {
                    if let Event::Screenshot { image, .. } = e {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(img) = got {
                if let Some(p) = self.screenshot.take() {
                    if !local(&p) || !extension(&p, "png") {
                        std::process::exit(2)
                    }
                    if let Some(dir) = p.parent() {
                        let _ = fs::create_dir_all(dir);
                    }
                    if output(&img, None, &p).is_err() {
                        std::process::exit(2)
                    }
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                } else if self.export.is_some() {
                    let scale = ctx.pixels_per_point();
                    let r = Rect::from_min_max(
                        self.canvas.unwrap().min * scale,
                        self.canvas.unwrap().max * scale,
                    );
                    if let Err(e) = self.capture_page(&img, r) {
                        self.finish_export(Err(e))
                    }
                }
            }
        }
    }
}
fn crop(img: &ColorImage, clip: Option<Rect>) -> Result<image::RgbaImage, String> {
    let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
    let mut image =
        image::RgbaImage::from_raw(img.width() as u32, img.height() as u32, raw).ok_or(
            crate::locale::tr("Kein Bild verfügbar.", "No image available."),
        )?;
    if let Some(r) = clip {
        let x = r.left().ceil() as u32;
        let y = r.top().ceil() as u32;
        let w = (r.right().floor() as u32)
            .min(image.width())
            .saturating_sub(x);
        let h = (r.bottom().floor() as u32)
            .min(image.height())
            .saturating_sub(y);
        if w == 0 || h == 0 {
            return Err(crate::locale::tr("Leere Seite.", "Empty page.").into());
        }
        image = image::imageops::crop_imm(&image, x, y, w, h).to_image();
    }
    Ok(image)
}
fn output(img: &ColorImage, clip: Option<Rect>, p: &Path) -> Result<(), String> {
    let image = crop(img, clip)?;
    if extension(p, "pdf") {
        publish::pdf(&[publish::Printed::from_image(&image)?], p)
    } else {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        workspace::atomic(p, &bytes.into_inner())
    }
}
fn local_command(command: &str, args: Vec<PathBuf>) -> Result<(), String> {
    match (command, args.as_slice()) {
        ("--import-pbix" | "--import-pbix-keys", [src, out, python])
            if extension(out, "icraft") && local(src) && local(out) =>
        {
            let book = powerbi::convert(
                &std::path::absolute(src).map_err(|e| e.to_string())?,
                python,
                false,
                command == "--import-pbix-keys",
            )?;
            write_new(out, &workspace::encode(&book, "")?)
        }
        ("--check-report", [src]) if extension(src, "icraft") && local(src) => {
            let mut s = Studio::new(None);
            s.load_path(src.clone(), false, String::new())?;
            if s.hub.panel != workspace::Panel::None {
                return Err("Open protected reports in the application.".into());
            }
            s.book.validate()
        }
        ("--import-layout", [src, out]) if extension(out, "icraft") && local(src) && local(out) => {
            let (mut b, notice) =
                migration::import(&std::path::absolute(src).map_err(|e| e.to_string())?)?;
            b.version = 3;
            let data = workspace::encode(&b, "")?;
            write_new(out, &data)?;
            eprintln!("{notice}");
            Ok(())
        }
        ("--refresh-report", [src, manifest, out]) => batch::refresh(src, manifest, out),
        ("--import-embedded", [src, out]) if extension(out, "icraft") && local(out) => {
            write_new(out, &workspace::encode(&project::restore(src)?, "")?)
        }
        ("--export-pbix", [src, out, python])
            if extension(src, "icraft")
                && extension(out, "pbix")
                && local(src)
                && local(out)
                && !out.exists() =>
        {
            let mut s = Studio::new(None);
            s.load_path(src.clone(), false, String::new())?;
            if s.hub.panel != workspace::Panel::None {
                return Err("Open protected reports in the application.".into());
            }
            write_new(out, &powerbi::export(&s.book, python)?)
        }
        ("--export-thin", [src, reference, out])
            if extension(src, "icraft") && extension(out, "pbix") && local(src) && local(out) =>
        {
            let mut s = Studio::new(None);
            s.load_path(src.clone(), false, String::new())?;
            if s.hub.panel != workspace::Panel::None {
                return Err("Open protected reports in the application.".into());
            }
            write_new(out, &project::package(&s.book, Some(reference))?)
        }
        ("--export-pbip" | "--export-model" | "--export-pbit", [src, out])
            if extension(src, "icraft") && local(src) && local(out) =>
        {
            let mut s = Studio::new(None);
            s.load_path(src.clone(), false, String::new())?;
            if s.hub.panel != workspace::Panel::None {
                return Err("Open protected reports in the application.".into());
            }
            match command {
                "--export-model" => project::build_model(&s.book)?.save(out),
                "--export-pbit" if extension(out, "pbit") => {
                    write_new(out, &project::package(&s.book, None)?)
                }
                "--export-pbip" => project::build(&s.book)?.save(out),
                _ => Err("Choose a new .pbit file".into()),
            }
        }
        ("--export-web", _) => web::command(args),
        _ => Err("Invalid command or local path.".into()),
    }
}
fn write_new(path: &Path, data: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut file = fs::File::create_new(path).map_err(|e| e.to_string())?;
    if let Err(e) = file.write_all(data).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e.to_string());
    }
    Ok(())
}
fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let mut first = args.next();
    if first.as_deref() == Some(std::ffi::OsStr::new("--portable")) {
        model::PORTABLE.store(true, std::sync::atomic::Ordering::Relaxed);
        first = args.next();
    }
    let viewing = first.as_deref() == Some(std::ffi::OsStr::new("--viewer"));
    if viewing {
        first = args.next();
    }
    if !viewing
        && first.as_ref().and_then(|a| a.to_str()).is_some_and(|s| {
            matches!(
                s,
                "--print" | "--import-local" | "--migration-check" | "--job" | "--repair-copy"
            )
        })
    {
        if let Err(e) = local_tools::command(
            first.unwrap().to_str().unwrap(),
            args.map(PathBuf::from).collect(),
        ) {
            eprintln!("{e}");
            std::process::exit(2)
        }
        return Ok(());
    }
    if let Some(
        cmd @ ("--import-layout" | "--check-report" | "--refresh-report" | "--export-pbip"
        | "--export-web" | "--export-pbix" | "--import-pbix" | "--import-pbix-keys"
        | "--export-model" | "--export-thin" | "--export-pbit" | "--import-embedded"),
    ) = first.as_ref().filter(|_| !viewing).and_then(|a| a.to_str())
    {
        if let Err(e) = local_command(cmd, args.map(PathBuf::from).collect()) {
            eprintln!("{e}");
            std::process::exit(2)
        }
        return Ok(());
    }
    let shot = first
        .as_ref()
        .filter(|s| !viewing && *s == "--screenshot")
        .and_then(|_| args.next())
        .map(PathBuf::from);
    let capture_options: Vec<_> = args.collect();
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../setup/InsightCraft.png")).unwrap();
    let mut vp = ViewportBuilder::default()
        .with_inner_size([1440., 900.])
        .with_min_inner_size([600., 400.])
        .with_icon(icon)
        .with_drag_and_drop(true)
        .with_decorations(false);
    if shot.is_some() {
        vp = vp.with_active(false);
        #[cfg(windows)]
        {
            vp = vp.with_window_level(WindowLevel::AlwaysOnBottom);
        }
    }
    let opts = eframe::NativeOptions {
        viewport: vp,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "InsightCraft",
        opts,
        Box::new(move |cc| {
            ui::style(&cc.egui_ctx);
            let mut app = Studio::new(shot);
            if viewing {
                app.boot(false);
                app.viewer_only = true;
                app.viewer = true;
                app.open_viewer(first.map(PathBuf::from));
            } else if app.screenshot.is_none() {
                app.boot(first.is_none());
                if let Some(p) = first.map(PathBuf::from) {
                    app.read_source(p, false);
                }
            } else {
                for opt in capture_options {
                    match opt.to_str() {
                        Some("--viewer") => app.viewer = true,
                        Some("--studio") => app.hub.panel = workspace::Panel::LocalTools,
                        Some("--jobs") => {
                            app.local_tools.tab = 3;
                            app.hub.panel = workspace::Panel::LocalTools;
                        }
                        Some("--en") => app.hub.settings.english = true,
                        Some("--dark") => app.hub.settings.dark = true,
                        Some("--file") => app.dialog = Dialog::File,
                        Some("--model") => app.show(4),
                        Some("--tools") => app.ribbon = 5,
                        Some("--data") => app.show(5),
                        Some("--query") => app.show(8),
                        _ => {
                            let p = PathBuf::from(opt);
                            if !extension(&p, "icraft")
                                || app.load_path(p, false, String::new()).is_err()
                                || app.hub.panel != workspace::Panel::None
                            {
                                std::process::exit(2)
                            }
                        }
                    }
                }
                if app.hub.settings.english && app.path.is_none() {
                    app.book.pages[0].name = "Page 1".into();
                }
            }
            Ok(Box::new(app))
        }),
    )
}
