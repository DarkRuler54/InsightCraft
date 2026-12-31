//! Session-only connections. Opening a document can never initiate a query or read a source.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
pub const LIMIT: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone)]
pub enum Source {
    File(PathBuf, String),
    Sqlite(PathBuf, String),
    Odbc(String, String),
    Live(Arc<direct::Plan>, usize),
}
impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}
impl Source {
    pub fn is_remote(&self) -> bool {
        matches!(self, Self::Odbc(..)) || matches!(self,Self::Live(plan,_) if plan.is_remote())
    }
    pub fn label(&self) -> &'static str {
        match self {
            Self::File(..) => crate::locale::tr("Datei / Ordner", "File / folder"),
            Self::Sqlite(..) => "SQLite",
            Self::Odbc(..) => "ODBC",
            Self::Live(_, _) if self.is_remote() => "DirectQuery · ODBC",
            Self::Live(..) => "DirectQuery · SQLite",
        }
    }
    pub fn load_bound(&self, book: &Book, index: usize) -> Result<Table, String> {
        let mut table = self.load()?;
        if matches!(self,Self::File(p,_) if p.is_dir())
            && !book
                .queries
                .get(index)
                .is_some_and(query::Query::transforms_source)
        {
            import::align(&mut table, &book.tables[index].columns).map_err(|_| {
                locale::tr(
                    "Die Spalten des Ordners haben sich geändert.",
                    "The folder columns have changed.",
                )
            })?;
        }
        Ok(table)
    }
    pub fn load(&self) -> Result<Table, String> {
        match self {
            Self::File(path, sheet) => {
                let mut src = import::read(path)?;
                if (path.is_dir() || !["xlsx", "ods", "zip"].iter().any(|e| extension(path, e)))
                    && src.len() == 1
                    && (!path.is_dir() || sheet.is_empty() || sheet == &src[0].name)
                {
                    Ok(src.remove(0))
                } else {
                    src.into_iter().find(|t| t.name == *sheet).ok_or(
                        crate::locale::tr(
                            "Das ursprüngliche Arbeitsblatt fehlt.",
                            "The original worksheet is missing.",
                        )
                        .into(),
                    )
                }
            }
            Self::Sqlite(path, sql) => database::sqlite(path, sql),
            Self::Odbc(conn, sql) => database::odbc(conn, sql),
            Self::Live(plan, slot) => plan.load(*slot),
        }
    }
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    Database,
    Refresh,
    Export,
    Protection,
    Unlock,
    Copies,
    Web,
    PowerBi,
    Settings,
    Recovery,
    LocalTools,
    Progress,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub versions: bool,
    pub dark: bool,
    pub english: bool,
    pub recovery: bool,
    pub seconds: u64,
    pub history: usize,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            versions: true,
            dark: false,
            english: false,
            recovery: true,
            seconds: 60,
            history: 16,
        }
    }
}

#[derive(Default)]
pub struct Hub {
    pub settings: Settings,
    pub previous: Option<Settings>,
    pub visual: Option<Table>,
    pub row_count: Option<usize>,
    pub panel: Panel,
    pub table: usize,
    pub scope: usize,
    pub sheet: bool,
    pub excluded: BTreeSet<usize>,
    pub code: String,
    pub confirm: String,
    pub password: String,
    pub unlock: Option<(PathBuf, bool)>,
    pub connection: String,
    pub database_path: PathBuf,
    pub sql: String,
    pub connector: usize,
    pub private_error: String,
    pub preview: Option<Source>,
    pub file_version: Option<u64>,
    pub replace: bool,
    pub direct: bool,
    pub tables_only: bool,
    pub include_keys: bool,
    pub export_model: bool,
    pub web: web::Options,
    pub copy_mode: usize,
    pub consent: bool,
    pub auto: bool,
    pub adapter_source: Option<PathBuf>,
    refreshing: bool,
    pub minutes: u64,
    pub last_tick: Option<Instant>,
    pub start: Option<Instant>,
    pub recovery_file: Option<PathBuf>,
    pub candidates: Vec<PathBuf>,
    pub recovered: Option<PathBuf>,
    pub revision: u64,
    pub snapshot: u64,
    pub progress: Option<Arc<import::Progress>>,
    pub job: Option<Receiver<Result<Load, String>>>,
}
pub enum Load {
    Files(import::Selection),
    Import(Table, Source),
    LocalTables(Vec<Table>),
    Publication(PathBuf, Vec<u8>),
    Refreshed(Book, usize, u64),
    Web(PathBuf, Vec<u8>),
    Project(PathBuf, project::Project),
    PowerPackage(PathBuf, Vec<u8>),
    Converted(Book),
}
fn root() -> Result<PathBuf, String> {
    Ok(folder()?.parent().unwrap().to_path_buf())
}
pub fn atomic(p: &Path, bytes: &[u8]) -> Result<(), String> {
    if !local(p) {
        return Err(
            crate::locale::tr("Bitte einen lokalen Pfad wählen.", "Choose a local path.").into(),
        );
    }
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    if let Err(e) = result.and_then(|_| fs::rename(&tmp, p)) {
        let _ = fs::remove_file(&tmp);
        return Err(if crate::locale::english() {
            format!("Could not write file. {e}")
        } else {
            format!("Schreiben fehlgeschlagen. {e}")
        });
    }
    Ok(())
}
pub fn read_bounded(p: &Path, limit: u64) -> Result<Vec<u8>, String> {
    if !local(p) {
        return Err(
            crate::locale::tr("Bitte eine lokale Datei wählen.", "Choose a local file.").into(),
        );
    }
    let f = fs::File::open(p).map_err(|e| e.to_string())?;
    let meta = f.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > limit {
        return Err(crate::locale::tr(
            "Ungültige Datei oder Größenlimit überschritten.",
            "Invalid file or size limit exceeded.",
        )
        .into());
    }
    let mut bytes = Vec::new();
    f.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(crate::locale::tr("Datei zu groß.", "File too large.").into());
    }
    Ok(bytes)
}
pub fn encode(book: &Book, pass: &str) -> Result<Vec<u8>, String> {
    book.validate()?;
    let data = serde_json::to_vec(book).map_err(|e| e.to_string())?;
    if data.len() as u64 > LIMIT {
        return Err(crate::locale::tr(
            "Bericht zu groß (maximal 2 GiB).",
            "Report too large (2 GiB max).",
        )
        .into());
    }
    if pass.is_empty() {
        Ok(data)
    } else {
        secure::encrypt(&data, pass)
    }
}
pub fn write_report(book: &Book, path: &Path, pass: &str) -> Result<(), String> {
    if pass.is_empty() {
        model::save(book, path)
    } else {
        atomic(path, &encode(book, pass)?)
    }
}
// Detect conflicting writes. Opt-in local refresh also binds its protected settings to this value.
pub fn file_version(data: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut stamp = DefaultHasher::new();
    for block in data.chunks(64 * 1024) {
        stamp.write(block);
    }
    stamp.finish()
}

pub fn current_version(path: &Path) -> Result<u64, String> {
    use std::hash::{DefaultHasher, Hasher};
    if !local(path) {
        return Err("Invalid path".into());
    }
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    if size > LIMIT + 65536 {
        return Err("Invalid file length".into());
    }
    let mut stamp = DefaultHasher::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut left = size;
    while left > 0 {
        let n = left.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..n])
            .map_err(|e| e.to_string())?;
        stamp.write(&buffer[..n]);
        left -= n as u64;
    }
    if file.read(&mut buffer[..1]).map_err(|e| e.to_string())? > 0 {
        return Err("File changed".into());
    }
    Ok(stamp.finish())
}

pub(crate) fn decode(data: &[u8], pass: &str) -> Result<Book, String> {
    let plain;
    let data = if secure::encrypted(data) {
        plain = secure::decrypt(data, pass)?;
        &plain[..]
    } else {
        data
    };
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    let mut b: Book = serde_json::from_slice(data).map_err(|_| {
        crate::locale::tr(
            "Kein lesbarer InsightCraft-Bericht.",
            "Invalid InsightCraft report.",
        )
    })?;
    b.validate()?;
    b.version = 3;
    Ok(b)
}
impl Settings {
    pub fn load() -> Self {
        root()
            .ok()
            .and_then(|r| read_bounded(&r.join("settings.json"), 4096).ok())
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> Result<(), String> {
        let dir = root()?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        atomic(
            &dir.join("settings.json"),
            &serde_json::to_vec(self).map_err(|e| e.to_string())?,
        )
    }
}

impl Hub {
    pub fn clear_snapshot(&mut self) {
        for file in [self.recovery_file.take(), self.recovered.take()]
            .into_iter()
            .flatten()
        {
            let _ = fs::remove_file(file);
        }
        self.start = None;
    }
    pub fn cancel(&mut self) {
        if let Some(p) = self.progress.take() {
            p.cancel();
        }
        self.job = None;
        self.refreshing = false;
        self.adapter_source = None;
        self.code.clear();
        self.confirm.clear();
        self.unlock = None;
        self.visual = None;
        self.row_count = None;
        if let Some(saved) = self.previous.take() {
            self.settings = saved;
        }
        self.connection.clear();
        self.private_error.clear();
        self.consent = false;
        self.include_keys = false;
        self.export_model = false;
        self.panel = Panel::None;
    }
    pub fn scan(&mut self) {
        self.candidates.clear();
        let Ok(p) = root() else { return };
        let Ok(dir) = fs::read_dir(p.join("Recovery")) else {
            return;
        };
        self.candidates = dir
            .flatten()
            .filter(|en| en.file_type().is_ok_and(|t| t.is_file()))
            .map(|en| en.path())
            .filter(|p| {
                extension(p, "rescue")
                    && Some(p) != self.recovery_file.as_ref()
                    && Some(p) != self.recovered.as_ref()
            })
            .filter(|p| {
                let name = p.file_stem().unwrap_or_default().to_string_lossy();
                let Some(id) = name.split('-').nth(1).and_then(|n| n.parse::<u32>().ok()) else {
                    return false;
                };
                id == std::process::id() || !running(id, p)
            })
            .collect();
        self.candidates
            .sort_by_key(|p| std::cmp::Reverse(fs::metadata(p).and_then(|m| m.modified()).ok()));
    }
}
// Process liveness is used solely to avoid offering a different running window's snapshot.
#[cfg(windows)]
fn running(pid: u32, file: &Path) -> bool {
    use std::ffi::c_void;
    use std::os::windows::fs::MetadataExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn WaitForSingleObject(h: *mut c_void, ms: u32) -> u32;
        fn GetProcessTimes(
            h: *mut c_void,
            start: *mut u64,
            end: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    // A Windows process object can still exist after the child has exited.
    // Reused IDs must not hide snapshots older than the new owner.
    unsafe {
        let h = OpenProcess(0x0010_1000, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut start = 0;
        let mut end = 0;
        let mut kernel = 0;
        let mut user = 0;
        let busy = WaitForSingleObject(h, 0) == 258;
        let times = GetProcessTimes(h, &mut start, &mut end, &mut kernel, &mut user) != 0;
        CloseHandle(h);
        busy && (!times
            || fs::metadata(file)
                .ok()
                .is_none_or(|m| m.last_write_time() >= start))
    }
}
#[cfg(test)]
#[test]
fn exited_process_does_not_hide_report_recovery() {
    let path = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(&path)
        .arg("--list")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let id = child.id();
    assert!(child.wait().unwrap().success());
    assert!(!running(id, &path));
    assert!(!running(std::process::id(), &path));
}
impl Studio {
    pub fn boot(&mut self, resume: bool) {
        self.hub.settings = Settings::load();
        self.local_tools.foreground = true;
        if self.hub.settings.english {
            self.book.pages[0].name = "Page 1".into();
        }
        self.hub.minutes = 5;
        if resume {
            self.hub.scan();
            if !self.hub.candidates.is_empty() {
                self.hub.panel = Panel::Recovery
            }
        }
    }
    pub fn replace_report(
        &mut self,
        mut book: Book,
        path: Option<PathBuf>,
        pass: String,
        recovered: Option<PathBuf>,
    ) {
        book.version = 3;
        model::clear_column_cache();
        self.hub.clear_snapshot();
        let prefs = self.hub.settings.clone();
        let dirty = recovered.is_some();
        *self = Self {
            book,
            path,
            dirty,
            viewer_only: self.viewer_only,
            viewer: self.viewer_only,
            local_tools: local_tools::Tools {
                foreground: self.local_tools.foreground,
                ..Default::default()
            },
            ..Self::new(self.screenshot.take())
        };
        self.hub.settings = prefs;
        if self.hub.settings.english
            && self.path.is_none()
            && self.book.tables.is_empty()
            && self.book.pages.len() == 1
            && self.book.pages[0].name == "Seite 1"
        {
            self.book.pages[0].name = "Page 1".into();
        }
        self.hub.password = pass;
        self.hub.recovered = recovered;
        self.hub.minutes = 5;
        self.hub.revision = 1;
        if dirty {
            self.status = crate::locale::tr(
                "Arbeitsstand wiederhergestellt. Bitte separat speichern.",
                "Work recovered. Please save a separate copy.",
            )
            .into();
        }
    }
    pub fn load_path(&mut self, p: PathBuf, rescue: bool, pass: String) -> Result<(), String> {
        let bytes = read_bounded(&p, LIMIT + 65536)?;
        let bytes = if rescue {
            secure::unprotect(&bytes)?
        } else {
            bytes
        };
        let locked = secure::encrypted(&bytes);
        if locked && pass.is_empty() {
            self.hub.unlock = Some((p, rescue));
            self.hub.panel = Panel::Unlock;
            return Ok(());
        }
        let b = decode(&bytes, &pass)?;
        let version = file_version(&bytes);
        let template = extension(&p, "ictemplate");
        self.replace_report(
            b,
            if rescue || template {
                None
            } else {
                Some(p.clone())
            },
            if locked { pass } else { String::new() },
            rescue.then_some(p),
        );
        if self.path.is_some() {
            self.hub.file_version = Some(version);
            if !self.viewer && self.screenshot.is_none() && self.local_tools.foreground {
                self.resume_local_refresh();
            }
        }
        if template {
            self.status = crate::locale::tr(
                "Vorlage geöffnet. Daten über Aktualisieren zuweisen.",
                "Template opened. Use Refresh to connect data.",
            )
            .into()
        }
        Ok(())
    }
    pub fn snapshot(&mut self) -> Result<(), String> {
        let data = encode(&self.book, &self.hub.password)?;
        let sealed = secure::protect(&data)?;
        let dir = root()?.join("Recovery");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = self.hub.recovery_file.clone().unwrap_or_else(|| {
            let tag = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            dir.join(format!("session-{}-{tag}.rescue", std::process::id()))
        });
        atomic(&path, &sealed)?;
        self.hub.recovery_file = Some(path);
        self.hub.snapshot = self.hub.revision;
        Ok(())
    }
    pub fn run_worker(
        &mut self,
        ctx: &Context,
        work: impl FnOnce() -> Result<Load, String> + Send + 'static,
    ) {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        self.hub.refreshing = false;
        self.hub.job = Some(receiver);
        self.hub.panel = Panel::Progress;
        let en = self.hub.settings.english;
        std::thread::spawn(move || {
            crate::locale::set_worker(en);
            let _ = sender.send(work());
            ctx.request_repaint();
        });
    }
    pub fn refresh_linked(&mut self, ctx: &Context, single: Option<usize>) {
        let mut b = self.book.clone();
        let revision = self.hub.revision;
        let group = single.and_then(|i| match b.bindings.get(i) {
            Some(Some(Source::Live(plan, _))) => Some(plan.clone()),
            _ => None,
        });
        self.hub.last_tick = Some(Instant::now());
        let progress = Arc::new(import::Progress::default());
        self.hub.progress = Some(progress.clone());
        self.run_worker(ctx, move || {
            progress.run(|| {
                let mut updates = Vec::new();
                for i in 0..b.tables.len() {
                    let linked = matches!(
                        (group.as_ref(), b.bindings.get(i)),
                        (Some(p), Some(Some(Source::Live(q, _)))) if Arc::ptr_eq(p, q)
                    );
                    if single.is_some_and(|s| s != i) && !linked {
                        continue;
                    }
                    if let Some(Some(link)) = b.bindings.get(i) {
                        let fresh = link
                            .load_bound(&b, i)
                            .map_err(|e| format!("{} · {e}", b.tables[i].name))?;
                        updates.push((i, fresh));
                    }
                }
                let count = updates.len();
                if count == 0 {
                    return Err(crate::locale::tr(
                        "Keine verbundenen Tabellen.",
                        "No connected tables.",
                    )
                    .into());
                }
                query::refresh_many(&mut b, updates)?;
                b.validate()?;
                Ok(Load::Refreshed(b, count, revision))
            })
        });
        self.hub.refreshing = true;
    }
    pub fn begin_frame(&mut self, ctx: &Context) {
        if self.viewer || self.fullscreen || self.screenshot.is_some() || self.export.is_some() {
            return;
        }
        if let Some(rx) = &self.hub.job {
            let result = match rx.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(crate::locale::tr("Abfrage unterbrochen.", "Query interrupted.").into())
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                }
            };
            self.hub.job = None;
            let refreshing = std::mem::take(&mut self.hub.refreshing);
            self.hub.progress = None;
            self.hub.panel = Panel::None;
            match result {
                Ok(Load::Files(selection)) => selection.preview(self),
                Ok(Load::Converted(b)) => self.request(Pending::Converted(Box::new(b))),
                Ok(Load::PowerPackage(path, data)) => match write_new(&path, &data) {
                    Ok(()) => {
                        self.status = format!(
                            "{} · {}",
                            locale::tr("Power-BI-Paket geschrieben", "Power BI package saved"),
                            path.display()
                        )
                    }
                    Err(e) => self.message(&e),
                },
                Ok(Load::Project(folder, project)) => match project.save(&folder) {
                    Ok(()) => {
                        self.status = format!(
                            "{} · {}",
                            locale::tr("Power-BI-Projekt gespeichert", "Power BI project saved"),
                            folder.join("InsightCraft.pbip").display()
                        )
                    }
                    Err(e) => self.message(&e),
                },
                Ok(Load::Web(p, data)) => match atomic(&p, &data) {
                    Ok(()) => {
                        self.status = locale::tr(
                            "HTML-Bericht lokal gespeichert",
                            "HTML report saved locally",
                        )
                        .into()
                    }
                    Err(e) => self.message(&e),
                },
                Ok(Load::Publication(path, data)) => match write_new(&path, &data) {
                    Ok(()) => {
                        self.status = format!(
                            "{} · {}",
                            locale::tr("Gespeichert", "Saved"),
                            path.display()
                        )
                    }
                    Err(e) => self.message(&e),
                },
                Ok(Load::LocalTables(tables)) => {
                    self.discard_preview();
                    self.chosen = vec![true; tables.len()];
                    self.sample = 0;
                    self.preview = tables;
                    self.dialog = Dialog::Preview;
                }
                Ok(Load::Import(t, link)) => {
                    self.preview = vec![t];
                    self.chosen = vec![true];
                    self.sample = 0;
                    self.refresh = self.hub.replace && !self.book.tables.is_empty();
                    self.hub.preview = Some(link);
                    self.dialog = Dialog::Preview;
                }
                Ok(Load::Refreshed(_, _, revision)) if revision != self.hub.revision => {
                    self.status = locale::tr(
                        "Bericht wurde geändert. Veraltete Aktualisierung verworfen.",
                        "Report changed. Discarded outdated refresh.",
                    )
                    .into();
                }
                Ok(Load::Refreshed(b, n, _)) => {
                    self.mark();
                    self.book = b;
                    self.row = None;
                    self.search_data.clear();
                    self.status = if crate::locale::english() {
                        format!("{n} tables refreshed")
                    } else {
                        format!("{n} Tabellen aktualisiert")
                    };
                }
                Err(e) => {
                    if refreshing {
                        self.hub.auto = false;
                    }
                    self.message(&e)
                }
            }
        }
        if self.dirty && self.hub.settings.recovery && self.hub.snapshot != self.hub.revision {
            let elapsed = self.hub.start.get_or_insert_with(Instant::now).elapsed();
            let timeout = Duration::from_secs(self.hub.settings.seconds.clamp(15, 600));
            if elapsed >= timeout {
                if let Err(e) = self.snapshot() {
                    self.status = if crate::locale::english() {
                        format!("Recovery failed · {e}")
                    } else {
                        format!("Wiederherstellung fehlgeschlagen · {e}")
                    }
                }
                self.hub.start = Some(Instant::now());
            } else {
                ctx.request_repaint_after(timeout - elapsed)
            }
        }
        if self.local_tools.pending_refresh
            && self.dialog == Dialog::None
            && self.hub.panel == Panel::None
        {
            self.local_tools.pending_refresh = false;
            self.refresh_linked(ctx, None);
            return;
        }
        if self.hub.auto {
            let elapsed = self
                .hub
                .last_tick
                .get_or_insert_with(Instant::now)
                .elapsed();
            let timeout = Duration::from_secs(self.hub.minutes.clamp(1, 1440) * 60);
            if elapsed >= timeout
                && !self.fullscreen
                && self.dialog == Dialog::None
                && self.hub.panel == Panel::None
                && self.view == 2
                && !ctx.wants_keyboard_input()
                && !ctx.is_using_pointer()
            {
                self.refresh_linked(ctx, None)
            } else {
                ctx.request_repaint_after(
                    timeout.saturating_sub(elapsed).max(Duration::from_secs(2)),
                )
            }
        }
    }
}
