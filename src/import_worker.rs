//! Atomic previews, including large and combined local sources.
use super::*;
use crate::{
    workspace::{Load, Panel},
    Dialog, Studio,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    Arc,
};

#[derive(Default)]
pub(crate) struct Progress {
    cancel: AtomicBool,
    rows: AtomicUsize,
    files: AtomicUsize,
}
thread_local! {
    static ACTIVE:RefCell<Option<Arc<Progress>>>=const{RefCell::new(None)};
}
impl Progress {
    pub fn cancel(&self) {
        self.cancel.store(true, Relaxed);
    }
    pub fn label(&self) -> String {
        format!(
            "{} {}  ·  {} {}",
            self.files.load(Relaxed),
            tr("Datei(en)", "file(s)"),
            self.rows.load(Relaxed),
            tr("Zeilen im aktuellen Blatt", "rows in current sheet")
        )
    }
    pub fn run<T>(self: Arc<Self>, work: impl FnOnce() -> T) -> T {
        ACTIVE.replace(Some(self));
        let result = work();
        ACTIVE.replace(None);
        result
    }
}
pub(super) fn check() -> Res<()> {
    if ACTIVE.with_borrow(|a| a.as_ref().is_some_and(|p| p.cancel.load(Relaxed))) {
        return Err(tr("Abgebrochen.", "Cancelled.").into());
    }
    Ok(())
}
pub(super) fn next_file() -> Res<()> {
    check()?;
    ACTIVE.with_borrow(|a| {
        if let Some(p) = a {
            p.files.fetch_add(1, Relaxed);
            p.rows.store(0, Relaxed);
        }
    });
    Ok(())
}
pub(super) fn advance(rows: usize) -> Res<()> {
    check()?;
    ACTIVE.with_borrow(|a| {
        if let Some(p) = a {
            p.rows.store(rows, Relaxed);
        }
    });
    // Reserve room for the rest of the process, snapshots and shared graphics.
    #[cfg(windows)]
    if rows >= 8192 {
        #[repr(C)]
        struct Memory {
            size: u32,
            load: u32,
            physical: u64,
            free_physical: u64,
            total: u64,
            free_commit: u64,
            other: [u64; 3],
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalMemoryStatusEx(info: *mut Memory) -> i32;
        }
        let mut info = Memory {
            size: std::mem::size_of::<Memory>() as u32,
            load: 0,
            physical: 0,
            free_physical: 0,
            total: 0,
            free_commit: 0,
            other: [0; 3],
        };
        // SAFETY: size and layout match MEMORYSTATUSEX, writable for the duration of this call.
        if unsafe { GlobalMemoryStatusEx(&mut info) } != 0 && info.free_commit < 512 * MIB as u64 {
            return Err(tr("Zu wenig Speicher für die vollständige Tabelle. Bitte Daten aufteilen oder per SQL eingrenzen.","Insufficient memory for the complete table. Split the data or restrict the SQL result.").into());
        }
    }
    Ok(())
}

pub(crate) struct Selection {
    sources: Vec<PathBuf>,
    tables: Vec<Table>,
    refresh: bool,
    multi: bool,
}
impl Selection {
    fn collect(paths: Vec<PathBuf>, refresh: bool) -> Res<Self> {
        let mut selection = Self {
            sources: Vec::new(),
            tables: Vec::new(),
            refresh,
            multi: paths.len() > 1,
        };
        let (mut bytes, mut cells) = (0u64, 0usize);
        for path in paths {
            local_path(&path)?;
            let info = fs::metadata(&path).map_err(|e| e.to_string())?;
            if !info.is_dir() {
                bytes = bytes.saturating_add(info.len());
                if bytes > crate::workspace::LIMIT {
                    return Err(too_large_message().into());
                }
            } else if selection.multi {
                return Err(tr(
                    "Ordner bitte einzeln laden.",
                    "Please open one folder at a time.",
                )
                .into());
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let tabs = read(&path).map_err(|e| format!("{name} · {e}"))?;
            for table in tabs {
                cells = cells.saturating_add(table.rows.len().saturating_mul(table.columns.len()));
                if cells > MAX_BOOK_CELLS || selection.tables.len() >= 1024 {
                    return Err(too_large_message().into());
                }
                selection.sources.push(path.clone());
                selection.tables.push(table);
            }
        }
        if selection.tables.is_empty() {
            return Err(empty_message().into());
        }
        Ok(selection)
    }
    pub(crate) fn preview(mut self, s: &mut Studio) {
        s.discard_preview();
        s.sample = 0;
        s.chosen = vec![self.multi; self.tables.len()];
        s.chosen[0] = true;
        if self.multi {
            s.preview_paths = self.sources;
        } else {
            s.preview_path = self.sources.pop();
        }
        s.preview = self.tables;
        s.refresh = self.refresh;
        s.dialog = Dialog::Preview;
    }
}

impl Studio {
    pub(crate) fn pick_folder(&mut self, refresh: bool) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title(tr(
                "Gleichartige Dateien kombinieren",
                "Combine files with matching columns",
            ))
            .pick_folder()
        {
            self.hub.cancel();
            self.dialog = Dialog::None;
            self.import_files(vec![path], refresh);
        }
    }
    pub(crate) fn import_files(&mut self, paths: Vec<PathBuf>, refresh: bool) {
        let mut bytes = 0u64;
        let large = paths.iter().any(|path| {
            if !crate::model::local(path) {
                return false;
            }
            if let Ok(meta) = fs::metadata(path) {
                bytes = bytes.saturating_add(meta.len());
                return meta.is_dir()
                    || bytes > 2 * MIB as u64
                    || ["zip", "ods"].iter().any(|e| crate::extension(path, e));
            }
            false
        });
        if !large {
            match Selection::collect(paths, refresh) {
                Ok(result) => result.preview(self),
                Err(e) => self.message(&e),
            }
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let progress = Arc::new(Progress::default());
        let en = crate::locale::english();
        self.dialog = Dialog::None;
        self.hub.progress = Some(progress.clone());
        self.hub.job = Some(rx);
        self.hub.panel = Panel::Progress;
        std::thread::spawn(move || {
            crate::locale::set_worker(en);
            let result = progress
                .run(|| Selection::collect(paths, refresh))
                .map(Load::Files);
            let _ = tx.send(result);
        });
    }
}
