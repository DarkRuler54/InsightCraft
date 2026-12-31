//! Windows-user-scoped opt-in sidecars. No profile reference is stored in a book.
//! Loading the report never reads a profile or executes a query.
use super::*;
use serde::{Deserialize, Serialize};
const MAX: usize = 4 << 20;
fn bad() -> String {
    tr(
        "Verbindungsprofil unlesbar oder unpassend. Windows-Konto, Tabellen und Spalten prüfen.",
        "Cannot apply connection profile. Check the Windows account, tables and columns.",
    )
    .into()
}

#[derive(Serialize, Deserialize)]
enum Base {
    File(PathBuf, String),
    Sqlite(PathBuf, String),
    Odbc(String, String),
}
impl Base {
    fn save(source: &Source) -> Result<Self, String> {
        Ok(match source {
            Source::File(p, s) => Self::File(std::path::absolute(p).map_err(|_| bad())?, s.clone()),
            Source::Sqlite(p, s) => {
                Self::Sqlite(std::path::absolute(p).map_err(|_| bad())?, s.clone())
            }
            Source::Odbc(c, s) => Self::Odbc(c.clone(), s.clone()),
            _ => return Err(bad()),
        })
    }
    fn restore(self) -> Result<Source, String> {
        match self {
            Self::File(p, s) if p.is_absolute() && local(&p) => Ok(Source::File(p, s)),
            Self::Sqlite(p, s) if p.is_absolute() && local(&p) => Ok(Source::Sqlite(p, s)),
            Self::Odbc(c, s) if !c.is_empty() => Ok(Source::Odbc(c, s)),
            _ => Err(bad()),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Dashboard {
    base: Base,
    fields: Vec<String>,
    dialect: usize,
    axes: [usize; 2],
    val: usize,
    agg: usize,
    levels: Vec<(usize, Option<String>)>,
    // Tagged indices preserve both NULL and empty strings after JSON encoding.
    selected: Vec<(usize, Option<String>)>,
    columns: [Vec<String>; 3],
}
impl Dashboard {
    fn save(p: &Plan) -> Result<Self, String> {
        Ok(Self {
            base: Base::save(&p.base)?,
            fields: p.fields.clone(),
            dialect: p.dialect,
            axes: p.axes,
            val: p.val,
            agg: p.agg,
            levels: p.levels.clone(),
            selected: p
                .selection
                .iter()
                .enumerate()
                .filter_map(|(i, k)| k.clone().map(|key| (i, key)))
                .collect(),
            columns: p.columns.clone(),
        })
    }
    fn restore(self) -> Result<Arc<Plan>, String> {
        let mut selection = [None, None];
        for (i, key) in self.selected {
            if selection.get_mut(i).ok_or_else(bad)?.replace(key).is_some() {
                return Err(bad());
            }
        }
        let p = Plan {
            base: self.base.restore()?,
            fields: self.fields,
            dialect: self.dialect,
            axes: self.axes,
            val: self.val,
            agg: self.agg,
            levels: self.levels,
            selection,
            columns: self.columns,
        };
        if p.fields.is_empty()
            || p.axes[0] == p.axes[1]
            || p.columns.iter().any(|cols| cols.len() != 4)
            || !matches!(
                (&p.base, p.dialect),
                (Source::Sqlite(..), 0) | (Source::Odbc(..), 1..=4)
            )
        {
            return Err(bad());
        }
        for i in 0..3 {
            p.query(i)?;
        }
        Ok(Arc::new(p))
    }
}
#[derive(Serialize, Deserialize)]
enum Origin {
    Plain(Base),
    Live(usize, usize),
}
#[derive(Serialize, Deserialize)]
struct Profile {
    version: u8,
    schema: Vec<(String, Vec<String>)>,
    sources: Vec<(usize, Origin)>,
    dashboards: Vec<Dashboard>,
}
fn schema(b: &Book) -> Vec<(String, Vec<String>)> {
    b.tables
        .iter()
        .map(|t| (t.name.clone(), t.columns.clone()))
        .collect()
}
fn seal(b: &Book) -> Result<Vec<u8>, String> {
    let mut profile = Profile {
        version: 1,
        schema: schema(b),
        sources: Vec::new(),
        dashboards: Vec::new(),
    };
    let mut seen: Vec<&Arc<Plan>> = vec![];
    for (i, link) in b.bindings.iter().enumerate() {
        let origin = match link {
            Some(Source::Live(p, slot)) => {
                let j = match seen.iter().position(|q| Arc::ptr_eq(q, p)) {
                    Some(index) => index,
                    None => {
                        profile.dashboards.push(Dashboard::save(p)?);
                        seen.push(p);
                        seen.len() - 1
                    }
                };
                Origin::Live(j, *slot)
            }
            Some(s) => Origin::Plain(Base::save(s)?),
            None => continue,
        };
        profile.sources.push((i, origin));
    }
    if profile.sources.is_empty() {
        return Err(bad());
    }
    let mut bytes = serde_json::to_vec(&profile).map_err(|_| bad())?;
    let result = if bytes.len() > MAX {
        Err(bad())
    } else {
        secure::profile(&bytes, true).map_err(|_| bad())
    };
    secure::wipe(&mut bytes);
    let sealed = result?;
    // Refuse to publish profiles with incomplete or disconnected dashboard slots.
    reopen(b, &sealed)?;
    Ok(sealed)
}
fn reopen(book: &Book, data: &[u8]) -> Result<Book, String> {
    if data.len() > MAX + 65536 {
        return Err(bad());
    }
    let mut bytes = secure::profile(data, false).map_err(|_| bad())?;
    let parsed = serde_json::from_slice::<Profile>(&bytes);
    secure::wipe(&mut bytes);
    let p = parsed.map_err(|_| bad())?;
    if p.version != 1 || p.schema != schema(book) || p.sources.is_empty() {
        return Err(bad());
    }
    let plans = p
        .dashboards
        .into_iter()
        .map(Dashboard::restore)
        .collect::<Result<Vec<_>, _>>()?;
    let mut connected = vec![None; book.tables.len()];
    let mut slots = vec![[false; 3]; plans.len()];
    for (i, origin) in p.sources {
        let item = connected.get_mut(i).ok_or_else(bad)?;
        if item.is_some() || query::derived(book, i) {
            return Err(bad());
        }
        *item = Some(match origin {
            Origin::Plain(base) => base.restore()?,
            Origin::Live(n, slot) => {
                let plan = plans.get(n).ok_or_else(bad)?;
                *slots[n].get_mut(slot).ok_or_else(bad)? = true;
                Source::Live(plan.clone(), slot)
            }
        });
    }
    if slots.iter().flatten().any(|v| !*v) {
        return Err(bad());
    }
    let mut b = book.clone();
    b.bindings = connected;
    Ok(b)
}
fn update(mut book: Book) -> Result<(Book, usize), String> {
    let mut updates = vec![];
    let mut cache = std::collections::HashMap::<_, Table>::new();
    for (i, source) in book.bindings.iter().enumerate() {
        if let Some(s) = source {
            let key = if let Source::Live(plan, slot) = s {
                Some((Arc::as_ptr(plan), *slot))
            } else {
                None
            };
            if let Some(table) = key.and_then(|k| cache.get(&k)) {
                updates.push((i, table.clone()));
                continue;
            }
            let table = s.load_bound(&book, i).map_err(|_| {
                if locale::english() {
                    format!("Refresh failed for {}.", book.tables[i].name)
                } else {
                    format!("Aktualisierung für {} fehlgeschlagen.", book.tables[i].name)
                }
            })?;
            if let Some(k) = key {
                cache.insert(k, table.clone());
            }
            updates.push((i, table));
        }
    }
    let count = updates.len();
    query::refresh_many(&mut book, updates)?;
    book.validate()?;
    Ok((book, count))
}
impl Studio {
    pub(crate) fn seal_offline(&self) -> Result<Vec<u8>, String> {
        if self.book.bindings.iter().flatten().any(Source::is_remote) {
            return Err(tr(
                "Für die automatische Wiederverbindung nur lokale Quellen verwenden.",
                "Automatic reconnection requires local sources.",
            )
            .into());
        }
        seal(&self.book)
    }
    pub(crate) fn restore_offline(&mut self, data: &[u8]) -> Result<(), String> {
        let copy = reopen(&self.book, data)?;
        if copy.bindings.iter().flatten().any(Source::is_remote) {
            return Err(bad());
        }
        self.book.bindings = copy.bindings;
        Ok(())
    }
    pub(crate) fn profile_controls(&mut self, ui: &mut Ui, connected: usize) -> Result<(), String> {
        ui.separator();
        ui.strong(tr(
            "Verbindungsprofil für dieses Windows-Konto",
            "Connection profile for this Windows account",
        ));
        ui.small(tr("Optional und getrennt vom Bericht. Enthält Pfade, SQL, Live-Filter und ggf. ODBC-Kennwörter, geschützt durch Windows. Privat aufbewahren. Beim Laden werden alle Verbindungen ersetzt und die Quellen sofort abgefragt.","Optional, separate from the report. Contains paths, SQL, live filters and possibly ODBC passwords, protected by Windows. Keep private. Loading replaces all connections and queries the sources immediately."));
        if ui
            .add_enabled(
                connected > 0,
                Button::new(tr("Profil speichern …", "Save profile …")),
            )
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name("InsightCraft.icconnect")
                .add_filter("InsightCraft", &["icconnect"])
                .save_file()
            {
                if !extension(&path, "icconnect")
                    || !migration::check_profile(&path, true)
                    || path.exists()
                {
                    return Err(tr(
                        "Eine neue lokale Profildatei wählen.",
                        "Choose a new local profile file.",
                    )
                    .into());
                }
                write_new(&path, &seal(&self.book)?)?;
                self.status = tr(
                    "Verbindungsprofil gespeichert.",
                    "Connection profile saved.",
                )
                .into();
                self.hub.cancel();
                return Ok(());
            }
        }
        if ui
            .button(tr(
                "Eigenes Profil laden und aktualisieren …",
                "Load my profile and refresh …",
            ))
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("InsightCraft", &["icconnect"])
                .pick_file()
            {
                if !extension(&path, "icconnect") || !migration::check_profile(&path, false) {
                    return Err(bad());
                }
                let b = reopen(
                    &self.book,
                    &workspace::read_bounded(&path, (MAX + 65536) as u64)?,
                )?;
                let count = b.bindings.iter().flatten().count();
                let remote = b
                    .bindings
                    .iter()
                    .flatten()
                    .filter(|s| s.is_remote())
                    .count();
                let message = if locale::english() {
                    format!("Refresh {count} tables now? {remote} use ODBC. This can contact external servers. Use only a profile you created.")
                } else {
                    format!("{count} Tabellen jetzt aktualisieren? Davon verwenden {remote} ODBC. Externe Server können kontaktiert werden. Verwenden Sie nur ein selbst erstelltes Profil.")
                };
                if rfd::MessageDialog::new()
                    .set_title("InsightCraft")
                    .set_description(message)
                    .set_buttons(rfd::MessageButtons::OkCancel)
                    .show()
                    != rfd::MessageDialogResult::Ok
                {
                    return Ok(());
                }
                let revision = self.hub.revision;
                self.hub.auto = false;
                self.hub.cancel();
                self.run_worker(ui.ctx(), move || {
                    let (b, n) = update(b)?;
                    Ok(workspace::Load::Refreshed(b, n, revision))
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stub() -> Book {
        let mut b = Book::default();
        b.add(Table {
            name: "Orders".into(),
            columns: vec!["Units".into()],
            rows: vec![vec!["13".into()]],
        });
        b.bindings.push(Some(Source::Odbc(
            "DSN=finance;PWD=test-secret".into(),
            "SELECT Units FROM Orders".into(),
        )));
        b
    }
    #[test]
    fn protected_and_bound_to_schema() {
        let b = stub();
        let blob = seal(&b).unwrap();
        for bytes in [&blob, &workspace::encode(&b, "").unwrap()] {
            assert!(!String::from_utf8_lossy(bytes).contains("test-secret"));
        }
        let mut saved: Book = serde_json::from_slice(&workspace::encode(&b, "").unwrap()).unwrap();
        assert!(saved.bindings.is_empty());
        let attached = reopen(&saved, &blob).unwrap();
        assert!(
            matches!(&attached.bindings[0],Some(Source::Odbc(c,_)) if c.contains("test-secret"))
        );
        Arc::make_mut(&mut saved.tables[0]).columns[0] = "Price".into();
        assert!(reopen(&saved, &blob).is_err());
    }
    #[test]
    fn profile_cannot_be_substituted_for_a_recovery_snapshot() {
        let b = stub();
        let mut blob = seal(&b).unwrap();
        assert!(secure::unprotect(&blob).is_err());
        let other = secure::protect(&workspace::encode(&b, "").unwrap()).unwrap();
        assert!(reopen(&b, &other).is_err());
        blob.pop();
        assert!(reopen(&b, &blob).is_err());
    }
    #[test]
    fn reconnect_sqlite_and_fail_without_mutating_snapshot() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("profile-{}.db", std::process::id()));
        fs::File::create_new(&path).unwrap();
        let mut b = stub();
        b.bindings[0] = Some(Source::Sqlite(path.clone(), "SELECT 42 AS Units".into()));
        let blob = seal(&b).unwrap();
        let (after, n) = update(reopen(&b, &blob).unwrap()).unwrap();
        assert_eq!(n, 1);
        assert_eq!(after.tables[0].rows[0][0], "42");
        fs::remove_file(path).unwrap();
        assert!(update(reopen(&b, &blob).unwrap()).is_err());
        assert_eq!(b.tables[0].rows[0][0], "13");
    }
    #[test]
    fn other_odbc_and_missing_groups() {
        let mut b = Book::default();
        let p = Arc::new(Plan {
            base: Source::Odbc(
                "DSN=sample".into(),
                "SELECT city, region, amount FROM sales".into(),
            ),
            fields: vec!["city".into(), "region".into(), "amount".into()],
            dialect: 4,
            axes: [0, 1],
            val: 2,
            agg: 1,
            levels: vec![],
            selection: [None, None],
            columns: std::array::from_fn(|_| vec!["a".into(), "b".into(), "c".into(), "d".into()]),
        });
        for i in 0..3 {
            b.add(Table {
                name: format!("Group{i}"),
                columns: p.columns[i].clone(),
                rows: vec![],
            });
            b.bindings.push(Some(Source::Live(p.clone(), i)));
        }
        let profile = seal(&b).unwrap();
        assert_eq!(
            connected(&reopen(&b, &profile).unwrap(), 1)
                .unwrap()
                .0
                .dialect,
            4
        );
        b.bindings[1] = None;
        assert!(seal(&b).is_err());
    }
    #[test]
    fn path_redirects_and_alternate_streams_are_not_profiles() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        assert!(migration::check_profile(&base.join("test.icconnect"), true));
        assert!(!migration::check_profile(
            &base.join("other:data.icconnect"),
            true
        ));
        assert!(!migration::check_profile(
            &base.join("..").join("secret.icconnect"),
            true
        ));
        assert!(!migration::check_profile(
            Path::new(r"\\server\test\secret.icconnect"),
            true
        ));
    }
    #[test]
    fn live_group_and_null_selection_reconnect_after_reopen() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("live-profile-{}.db", std::process::id()));
        fs::File::create_new(&path).unwrap();
        let cols = vec![
            "Category".into(),
            "Metric".into(),
            "SourceRows".into(),
            "MissingKey".into(),
        ];
        let p = Arc::new(Plan {
            base: Source::Sqlite(
                path.clone(),
                "SELECT NULL AS City, '' AS Region, 40 AS Amount UNION ALL SELECT 'Other', '', 9"
                    .into(),
            ),
            fields: vec!["City".into(), "Region".into(), "Amount".into()],
            dialect: 0,
            axes: [0, 1],
            val: 2,
            agg: 1,
            levels: vec![],
            selection: [Some(None), Some(Some(String::new()))],
            columns: [cols.clone(), cols.clone(), cols.clone()],
        });
        let mut b = Book::default();
        for slot in 0..3 {
            b.add(Table {
                name: format!("Group{slot}"),
                columns: cols.clone(),
                rows: vec![],
            });
            b.bindings.push(Some(Source::Live(p.clone(), slot)));
        }
        let blob = seal(&b).unwrap();
        let saved = serde_json::from_slice(&workspace::encode(&b, "").unwrap()).unwrap();
        let (next, count) = update(reopen(&saved, &blob).unwrap()).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(count, 3);
        assert_eq!(next.tables[2].rows[0][1], "40");
        assert!(Arc::ptr_eq(
            connected(&next, 0).unwrap().0,
            connected(&next, 2).unwrap().0
        ));
        assert_eq!(connected(&next, 1).unwrap().0.selection, p.selection);
    }
}
