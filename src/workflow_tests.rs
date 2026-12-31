//! End-to-end state transitions without opening native dialogs or using the user's profile.
use crate::*;
use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Create an exclusive, per-test folder next to the build products.
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        fs::create_dir_all(&target).unwrap();
        loop {
            let path = target.join(format!(
                "workflow-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("Testordner konnte nicht angelegt werden. {e}"),
            }
        }
    }

    fn put(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        path
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        // This is the exact private directory created by Scratch::new. It
        // includes the isolated profile used by the revision-history tests.
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn table(name: &str, data: &str) -> Table {
    import::parse(name, data).unwrap()
}
fn filter(table: usize, col: usize, op: usize, term: &str) -> model::Filter {
    model::Filter {
        table,
        col,
        op,
        term: term.into(),
    }
}
fn link(from: usize, key: usize, to: usize, foreign: usize) -> model::Link {
    model::Link {
        from,
        key,
        to,
        foreign,
        ..Default::default()
    }
}
fn report() -> Studio {
    let mut s = Studio::new(None);
    s.book
        .add(table("Plan", "Gruppe;Betrag\nNord;5\nSüd;10\nNord;-8"));
    s.add_chart(Kind::Bar, false);
    s
}
fn chart_data(s: &Studio) -> Vec<(String, f64)> {
    let chart = &s.book.pages[s.page].charts[0];
    s.book.series(chart, &s.book.masks(s.page))
}

#[test]
fn patch171_dotted_directories_use_folder_preview_instead_of_opening_a_report() {
    for name in [
        "Eingang.icraft",
        "Daten.pbit",
        "Archiv.PDF",
        "Abschluss.ictemplate",
        "Import.pbix",
    ] {
        let d = Scratch::new();
        let folder = d.0.join(name);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("Jan.csv"), "Region;Sales\nNorth;42").unwrap();
        let mut s = report();
        s.read_source(folder.clone(), false);
        assert!(s.hub.panel == workspace::Panel::Progress, "{name}");
        let ctx = Context::default();
        for _ in 0..200 {
            s.begin_frame(&ctx);
            if s.hub.job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(s.dialog == Dialog::Preview, "{name}");
        assert_eq!(s.preview[0].rows[0][1], "42");
        s.accept(false);
        assert_eq!(s.book.tables.len(), 2);
        assert_eq!(s.book.tables[0].name, "Plan");
    }
}
#[test]
fn patch171_an_unrelated_failed_export_does_not_stop_scheduled_refresh() {
    let mut s = report();
    let ctx = Context::default();
    s.hub.auto = true;
    s.hub.minutes = 30;
    s.run_worker(&ctx, || Err("Export failed".to_owned()));
    for _ in 0..200 {
        s.begin_frame(&ctx);
        if s.hub.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(s.dialog == Dialog::Error && s.hub.auto);
    s.dialog = Dialog::None;
    s.refresh_linked(&ctx, None);
    for _ in 0..200 {
        s.begin_frame(&ctx);
        if s.hub.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(s.dialog == Dialog::Error && !s.hub.auto);
}
#[test]
fn blank_to_import_preview_to_report_and_undo() {
    let d = Scratch::new();
    let mut s = Studio::new(None);
    assert_eq!(s.book.pages.len(), 1);
    assert!(s.book.pages[0].charts.is_empty() && s.book.tables.is_empty());
    assert!(!s.dirty && s.path.is_none() && s.history.is_empty());
    assert_eq!(s.view, 2);
    let csv = d.put(
        "Geschäfte.CSV",
        "\u{feff}Gebiet;Saldo\r\nWest;1.200,50 €\r\nOst;-15,50\r\nWest;-200,25",
    );
    s.read_source(csv.clone(), false);
    assert!(s.dialog == Dialog::Preview);
    assert_eq!(s.chosen, [true]);
    assert!(s.book.tables.is_empty() && !s.dirty);
    s.chosen[0] = false;
    s.accept(false);
    assert!(s.book.tables.is_empty());
    s.discard_preview();
    assert!(s.preview.is_empty() && s.preview_path.is_none());
    s.read_source(csv, false);
    s.accept(false);
    assert!(s.dirty && s.dialog == Dialog::None && s.preview_path.is_none());
    assert_eq!(s.book.tables[0].name, "Geschäfte");
    s.add_chart(Kind::Column, false);
    let chart = &s.book.pages[0].charts[0];
    assert_eq!((chart.x, chart.y, chart.agg), (Some(0), Some(1), 0));
    assert_eq!(
        chart_data(&s),
        [("West".into(), 1000.25), ("Ost".into(), -15.5)]
    );
    s.undo(false);
    assert!(s.book.pages[0].charts.is_empty());
    s.undo(false);
    assert!(s.book.tables.is_empty());
    s.undo(true);
    s.undo(true);
    assert_eq!(chart_data(&s)[0].1, 1000.25);
    s.book.validate().unwrap();
}

#[test]
fn import_selected_sheets_only_disambiguates_repeated_names() {
    let mut s = Studio::new(None);
    s.preview = vec![
        table("Lager", "Ort\nBremen"),
        table("Vertraulich", "Eintrag\nPrivat"),
        table("lager", "Ort\nBonn"),
    ];
    s.chosen = vec![true, false, true];
    s.accept(true);
    assert_eq!(s.view, 5);
    assert_eq!(s.book.tables.len(), 2);
    assert_eq!(s.book.tables[0].name, "Lager");
    assert_eq!(s.book.tables[1].name, "lager (2)");
    assert!(s.preview.is_empty());
    assert!(!serde_json::to_string(&s.book).unwrap().contains("Privat"));
    s.undo(false);
    assert!(s.book.tables.is_empty());
}

#[test]
fn refresh_is_undoable_and_rejects_column_mismatches() {
    let d = Scratch::new();
    let mut s = report();
    let before = chart_data(&s);
    let history = s.history.len();
    s.read_source(d.put("falsch.csv", "Umsatz;Gruppe\n111;Nord"), true);
    s.accept(false);
    assert!(s.dialog == Dialog::Error);
    assert_eq!(chart_data(&s), before);
    assert_eq!(s.history.len(), history);
    s.discard_preview();
    s.read_source(d.put("neu.csv", "Betrag;Gruppe\n17;Nord\n12;Nord"), true);
    s.accept(false);
    assert_eq!(s.book.tables[0].name, "Plan");
    assert_eq!(chart_data(&s), [("Nord".into(), 29.)]);
    s.undo(false);
    assert_eq!(chart_data(&s), before);
    s.undo(true);
    assert_eq!(chart_data(&s), [("Nord".into(), 29.)]);
}

#[test]
fn negative_values_group_sort_and_whole_report_card() {
    let mut s = report();
    assert_eq!(chart_data(&s), [("Nord".into(), -3.), ("Süd".into(), 10.)]);
    s.book.pages[0].charts[0].order = 1;
    assert_eq!(chart_data(&s), [("Süd".into(), 10.), ("Nord".into(), -3.)]);
    s.book.pages[0].charts[0].order = 2;
    assert_eq!(chart_data(&s)[0].1, -3.);
    s.add_chart(Kind::Card, true);
    assert_eq!(s.book.pages[0].charts.len(), 1);
    assert_eq!(chart_data(&s), [("Gesamt".into(), 7.)]);
    s.book.pages[0].filters.push(filter(0, 1, 3, "-1,5"));
    assert_eq!(chart_data(&s), [("Gesamt".into(), -8.)]);
}

#[test]
fn all_aggregations_distinguish_blanks_and_sample_statistics() {
    let mut s = Studio::new(None);
    s.book
        .add(table("Messung", "Typ;Wert\nA;6\nA;2\nA;\nA;4\nA;8\nB;5"));
    s.add_chart(Kind::Line, false);
    let variance = 20.0_f64 / 3.0;
    for (agg, expected) in [20., 5., 5., 2., 8., 4., 5., variance.sqrt(), variance]
        .into_iter()
        .enumerate()
    {
        s.book.pages[0].charts[0].agg = agg;
        let result = chart_data(&s);
        assert_eq!(result[0].0, "A");
        assert!((result[0].1 - expected).abs() < 1e-10, "{}", AGGS[agg]);
        if agg == 7 || agg == 8 {
            assert_eq!(result.len(), 1);
        }
    }
    s.book.pages[0].charts[0].agg = 6;
    s.book.pages[0].filters.push(filter(0, 1, 2, "2"));
    assert_eq!(chart_data(&s)[0].1, 6.);
}

#[test]
fn filters_intersect_across_multiple_directed_links_and_stay_on_their_page() {
    let mut b = Book::default();
    b.add(table("Regionen", "Code;Gebiet\nX;Küste\nY;Land\nZ;Küste"));
    b.add(table("Orte", "Ort;Code\nA;X\nB;Y\nC;Z"));
    b.add(table("Umsatz", "Ort;Wert\nA;5\nB;10\nC;2\nC;7\nD;9"));
    // Reversed insertion order deliberately requires more than one propagation pass.
    b.links = vec![link(1, 0, 2, 0), link(0, 0, 1, 1)];
    b.pages[0].filters = vec![filter(0, 1, 1, "KÜS"), filter(2, 1, 2, "3,5")];
    b.pages.push(Page {
        name: "Alle".into(),
        ..Default::default()
    });
    b.validate().unwrap();
    let masks = b.masks(0);
    assert_eq!(masks[0], [true, false, true]);
    assert_eq!(masks[1], [true, false, true]);
    assert_eq!(masks[2], [true, false, false, true, false]);
    assert!(b.masks(1).iter().flatten().all(|v| *v));
    b.pages[0].filters.remove(0);
    let masks = b.masks(0);
    assert_eq!(masks[0], [true, true, true]);
    assert_eq!(masks[2], [true, true, false, true, true]);
}

#[test]
fn deleting_columns_and_tables_updates_all_references_on_both_pages() {
    let mut b = Book::default();
    b.add(table("Archiv", "Alt\n1"));
    b.add(table("Orte", "Hilfsfeld;Ort;Region\nX;A;Ost\nY;B;West"));
    b.add(table("Absatz", "Hilfsfeld;Ort;Wert\nX;A;1\nY;B;2"));
    b.links = vec![link(1, 1, 2, 1), link(0, 0, 1, 0)];
    b.pages[0].filters = vec![
        filter(1, 2, 0, "Ost"),
        filter(2, 2, 2, "0"),
        filter(0, 0, 4, "0"),
    ];
    let mut c = Chart::new(Kind::Column, 2, Some(b.tables[2].as_ref()), 0);
    c.x = Some(1);
    b.pages[0].charts = vec![
        c,
        Chart::new(Kind::Card, 0, Some(b.tables[0].as_ref()), 1),
        Chart::new(Kind::Text, 0, None, 2),
    ];
    let mut copy = b.pages[0].clone();
    copy.name = "Kopie".into();
    b.pages.push(copy);
    b.validate().unwrap();
    b.remove_column(1, 0);
    b.remove_column(2, 0);
    b.delete_table(0);
    b.validate().unwrap();
    assert_eq!(b.links, [link(0, 0, 1, 0)]);
    for (i, p) in b.pages.iter().enumerate() {
        assert_eq!(p.filters, [filter(0, 1, 0, "Ost"), filter(1, 1, 2, "0")]);
        assert_eq!(p.charts.len(), 2);
        let c = &p.charts[0];
        assert_eq!((c.table, c.x, c.y), (1, Some(0), Some(1)));
        assert_eq!(b.series(c, &b.masks(i)), [("A".into(), 1.)]);
        assert_eq!(p.charts[1].kind, Kind::Text);
    }
    b.remove_column(1, 1);
    assert_eq!(b.pages[0].charts[0].y, None);
    assert_eq!(b.pages[0].charts[0].agg, 2);
    assert_eq!(b.pages[0].filters.len(), 1);
    b.delete_table(1);
    b.delete_table(0);
    b.validate().unwrap();
    assert!(b.links.is_empty());
    for page in &b.pages {
        assert!(page.filters.is_empty());
        assert_eq!(page.charts.len(), 1);
        assert_eq!(page.charts[0].kind, Kind::Text);
    }
}

#[test]
fn duplicate_page_and_chart_change_independently_and_history_invalidates_caches() {
    let mut s = report();
    s.book.pages[0].filters.push(filter(0, 0, 0, "Nord"));
    s.cache = Some(s.book.masks(0));
    s.series = vec![Some(chart_data(&s))];
    s.add_page(true);
    assert_eq!(s.page, 1);
    assert!(s.cache.is_none() && s.series.is_empty() && s.selected.is_none());
    assert_ne!(s.book.pages[0].name, s.book.pages[1].name);
    assert_eq!(s.book.pages[0].filters, s.book.pages[1].filters);
    s.selected = Some(0);
    s.duplicate_chart();
    assert_eq!(s.selected, Some(1));
    let p = &s.book.pages[1];
    assert_ne!(p.charts[0].bounds, p.charts[1].bounds);
    assert_eq!(s.book.pages[0].charts.len(), 1);
    s.remove_chart();
    assert_eq!(s.book.pages[1].charts.len(), 1);
    s.undo(false);
    assert_eq!(s.book.pages[1].charts.len(), 2);
    s.undo(false);
    s.undo(false);
    assert_eq!((s.page, s.book.pages.len()), (0, 1));
    s.undo(true);
    s.undo(true);
    assert_eq!(s.book.pages[1].charts.len(), 2);
    s.add_page(false);
    assert!(s.redo.is_empty() && s.book.pages[s.page].charts.is_empty());
    s.book.validate().unwrap();
}

#[test]
fn unsaved_changes_block_replacement_and_starting_over_forgets_old_content() {
    let mut s = report();
    s.paste = "Noch nicht übernommen".into();
    s.search_data = "Süd".into();
    s.request(Pending::Close);
    assert!(s.dialog == Dialog::Confirm && !s.allow_close);
    s.request(Pending::New);
    assert!(s.dialog == Dialog::Confirm && !s.book.tables.is_empty());
    s.proceed();
    assert!(s.book.tables.is_empty() && s.book.pages[0].charts.is_empty());
    assert!(s.paste.is_empty() && s.search_data.is_empty() && s.path.is_none());
    assert!(s.history.is_empty() && s.redo.is_empty() && !s.dirty);
    s.undo(false);
    assert!(s.book.tables.is_empty());
}

#[test]
fn save_replace_reopen_and_export_are_local_and_leave_no_temp_files() {
    let d = Scratch::new();
    let path = d.0.join("Übersicht.icraft");
    let mut s = report();
    s.path = Some(path.clone());
    s.search_data = "Nicht speichern".into();
    s.preview_path = Some(d.0.join("Nicht speichern.csv"));
    assert!(s.save(false) && !s.dirty);
    assert!(!fs::read_to_string(&path)
        .unwrap()
        .contains("Nicht speichern"));
    let original = fs::read(&path).unwrap();
    s.add_page(true);
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temporary, b"belegt").unwrap();
    assert!(model::save(&s.book, &path).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::read(&temporary).unwrap(), b"belegt");
    fs::remove_file(temporary).unwrap();
    assert!(s.save(false) && !s.dirty);
    let mut fresh = Studio::new(None);
    fresh.read_source(path.clone(), false);
    assert_eq!(fresh.path, Some(path));
    assert_eq!(fresh.book.pages.len(), 2);
    assert_eq!(chart_data(&fresh), chart_data(&s));
    assert!(fresh.history.is_empty() && !fresh.dirty && fresh.search_data.is_empty());
    let csv = d.0.join("Neu.csv");
    import::export_csv(&fresh.book.tables[0], &csv).unwrap();
    let rows = import::read(&csv).unwrap();
    assert_eq!(rows[0].columns, s.book.tables[0].columns);
    assert_eq!(rows[0].rows, s.book.tables[0].rows);
    // The test-only profile lives beside the documents so the real user
    // profile is untouched. Check every entry, including the backup itself.
    let mut entries: Vec<_> = fs::read_dir(&d.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    entries.sort();
    assert_eq!(
        entries,
        ["Neu.csv", "test-userdata", "Übersicht.icraft"].map(std::ffi::OsString::from)
    );
    let only_child = |dir: PathBuf| {
        let mut files = fs::read_dir(dir).unwrap();
        let entry = files.next().unwrap().unwrap().path();
        assert!(files.next().is_none());
        entry
    };
    let backup = only_child(only_child(d.0.join("test-userdata/Versions")));
    assert!(extension(&backup, "icversion"));
    assert_eq!(
        secure::unprotect(&fs::read(backup).unwrap()).unwrap(),
        original
    );
}

#[test]
fn malformed_projects_never_replace_a_valid_document_on_disk_or_in_memory() {
    let d = Scratch::new();
    let mut s = report();
    let valid = d.0.join("Arbeitsstand.icraft");
    model::save(&s.book, &valid).unwrap();
    let original = fs::read(&valid).unwrap();
    let bad = d.put("Bruch.icraft", "{\"version\":1");
    s.request(Pending::Open(Some(bad.clone())));
    assert!(s.dialog == Dialog::Confirm);
    s.proceed();
    assert!(s.dialog == Dialog::Error && s.dirty);
    assert_eq!(chart_data(&s)[0].1, -3.);
    let invalid: [fn(&mut Book); 10] = [
        |b| b.version = 99,
        |b| b.pages.clear(),
        |b| Arc::make_mut(&mut b.tables[0]).rows[0].clear(),
        |b| b.links.push(link(0, 0, 0, 1)),
        |b| b.pages[0].filters.push(filter(0, 999, 0, "")),
        |b| b.pages[0].filters.push(filter(0, 1, OPS.len(), "")),
        |b| b.pages[0].size = SIZES.len(),
        |b| b.pages[0].charts[0].agg = AGGS.len(),
        |b| b.pages[0].charts[0].y = Some(999),
        |b| b.pages[0].charts[0].bounds = [0.7, 0., 0.6, 0.2],
    ];
    for change in invalid {
        let mut b = s.book.clone();
        change(&mut b);
        assert!(model::save(&b, &valid).is_err());
        assert_eq!(fs::read(&valid).unwrap(), original);
        fs::write(&bad, serde_json::to_vec(&b).unwrap()).unwrap();
        assert!(model::open(&bad).is_err());
    }
    assert!(model::open(&valid).is_ok());
}

#[test]
fn clipboard_formula_values_round_trip_as_plain_data() {
    let d = Scratch::new();
    let mut b = Book::default();
    let mut t = table(
        "Erfassung",
        "Stadt\tMenge\tPreis\nKöln\t2\t4,5\nBerlin\t1\t10",
    );
    let calculated = formula::calculate(&t, "RUNDEN([Menge] * [Preis] * 1,19; 2)").unwrap();
    t.columns.push("Brutto".into());
    for (row, val) in t.rows.iter_mut().zip(calculated) {
        row.push(val);
    }
    b.add(t);
    let path = d.0.join("Rechnung.icraft");
    model::save(&b, &path).unwrap();
    let again = model::open(&path).unwrap();
    assert_eq!(again.tables[0].rows[0][3], "10,71");
    assert_eq!(again.tables[0].rows[1][3], "11,9");
    assert!(!fs::read_to_string(path).unwrap().contains("RUNDEN"));
}

#[test]
fn image_and_pdf_export_capture_only_the_report_rectangle() {
    let d = Scratch::new();
    let mut frame = ColorImage::new([8, 6], Color32::RED);
    for y in 2..4 {
        for x in 2..6 {
            frame[(x, y)] = Color32::GREEN;
        }
    }
    let area = Some(Rect::from_min_max(pos2(2., 2.), pos2(6., 4.)));
    let png = d.0.join("Seite.png");
    output(&frame, area, &png).unwrap();
    let img = image::open(&png).unwrap().to_rgb8();
    assert_eq!(img.dimensions(), (4, 2));
    assert!(img.pixels().all(|p| p.0 == [0, 255, 0]));
    let pdf = d.0.join("Seite.pdf");
    output(&frame, area, &pdf).unwrap();
    let bytes = fs::read(pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF-") && bytes.ends_with(b"%%EOF\n"));
    let offset = bytes.windows(7).position(|w| w == b"stream\n").unwrap() + 7;
    let mut rgb = Vec::new();
    flate2::read::ZlibDecoder::new(&bytes[offset..])
        .read_to_end(&mut rgb)
        .unwrap();
    assert_eq!(rgb, [0_u8, 255, 0].repeat(8));
    let tail = bytes
        .windows(10)
        .rposition(|w| w == b"startxref\n")
        .unwrap()
        + 10;
    let xref = std::str::from_utf8(&bytes[tail..])
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse::<usize>()
        .unwrap();
    assert!(bytes[xref..].starts_with(b"xref\n"));
    assert!(output(
        &frame,
        Some(Rect::from_min_max(pos2(10., 10.), pos2(12., 12.))),
        &png
    )
    .is_err());
}

#[test]
fn unc_paths_are_rejected_before_io() {
    // Exercise pure path checks only. The test never attempts to access these names.
    assert!(!model::local(Path::new(r"\\server\share\report.icraft")));
    assert!(!model::local(Path::new("//server/share/report.icraft")));
    assert!(model::local(Path::new(r"C:\Berichte\Umsatz.icraft")));
}

#[test]
fn export_is_explicit_and_search_does_not_leak_into_report() {
    let mut s = report();
    s.search_data = "Nord".into();
    s.show(5);
    s.export_csv();
    assert_eq!(s.hub.scope, 2);
    assert_eq!(s.export_table(2, 0).unwrap().rows.len(), 2);
    s.show(2);
    s.export_csv();
    assert_eq!(s.hub.scope, 1);
    let all = s.export_table(s.hub.scope, 0).unwrap();
    assert_eq!(all.rows.len(), 3);
    let d = Scratch::new();
    let x = d.0.join("bericht.xlsx");
    xlsx::export(&all, &x).unwrap();
    assert_eq!(import::read(&x).unwrap()[0].rows, all.rows);
    s.book.pages[0].filters.push(filter(0, 0, 0, "Süd"));
    assert_eq!(s.export_table(0, 0).unwrap().rows.len(), 3);
    assert_eq!(s.export_table(1, 0).unwrap().rows, [["Süd", "10"]]);
    assert_eq!(s.export_table(3, 0).unwrap().rows, [["Süd", "10"]]);
}
#[test]
fn connection_secrets_and_hidden_rows_excluded_from_share() {
    let mut s = report();
    s.book.bindings = vec![Some(workspace::Source::Odbc(
        "DSN=demonstration".into(),
        "SELECT hidden_query FROM sample".into(),
    ))];
    s.book.pages[0].filters.push(filter(0, 0, 0, "Süd"));
    let data = workspace::encode(&s.book, "").unwrap();
    let text = std::str::from_utf8(&data).unwrap();
    assert!(!text.contains("DSN=") && !text.contains("hidden_query") && text.contains("Nord"));
    let copy = s.sharing_copy(1).unwrap();
    assert!(
        copy.bindings.is_empty() && copy.queries.is_empty() && copy.pages[0].filters.is_empty()
    );
    assert_eq!(copy.tables[0].rows, [["Süd", "10"]]);
    assert!(!serde_json::to_string(&copy).unwrap().contains("Nord"));
    assert_eq!(
        copy.series(&copy.pages[0].charts[0], &copy.masks(0)),
        [("Süd".into(), 10.)]
    );
    assert_eq!(s.book.tables[0].rows.len(), 3);
}
#[test]
fn report_template_starts_empty_and_can_replay_formulas() {
    let d = Scratch::new();
    let mut s = report();
    query::append(
        &mut s,
        query::Step::Calculate {
            name: "Brutto".into(),
            expr: "[Betrag]*2".into(),
        },
    )
    .unwrap();
    s.book.pages[0].filters.push(filter(0, 0, 0, "Nord"));
    let blank = s.sharing_copy(0).unwrap();
    assert!(blank.tables[0].rows.is_empty());
    assert!(!serde_json::to_string(&blank).unwrap().contains("Nord"));
    let path = d.0.join("Jahresumsatz.ictemplate");
    workspace::write_report(&blank, &path, "").unwrap();
    s.load_path(path, false, String::new()).unwrap();
    assert!(s.path.is_none() && !s.dirty);
    s.read_source(d.put("neu.csv", "Gruppe;Betrag\nWest;99"), true);
    s.accept(false);
    assert_eq!(s.book.tables[0].rows, [["West", "99", "198"]]);
}
#[test]
fn wrong_password_cannot_replace_open_document_and_recovery_requires_it_too() {
    let d = Scratch::new();
    let key = "Geschützt 1.1 – 2026";
    let p = d.0.join("privat.icraft");
    let mut s = report();
    s.path = Some(p.clone());
    s.hub.password = key.into();
    assert!(s.save(false));
    let bytes = fs::read(&p).unwrap();
    assert!(secure::encrypted(&bytes));
    assert!(!bytes.windows(4).any(|b| b == b"Nord"));
    let mut other = Studio::new(None);
    other.add_page(false);
    other.load_path(p.clone(), false, String::new()).unwrap();
    assert!(other.hub.panel == workspace::Panel::Unlock);
    assert!(other
        .load_path(p.clone(), false, "incorrect".into())
        .is_err());
    assert_eq!(other.book.pages.len(), 2);
    assert!(other.dirty);
    other.load_path(p, false, key.into()).unwrap();
    assert_eq!(chart_data(&s), chart_data(&other));
    let path = d.0.join("crash.rescue");
    fs::write(&path, secure::protect(&bytes).unwrap()).unwrap();
    other.load_path(path.clone(), true, String::new()).unwrap();
    assert!(other.hub.panel == workspace::Panel::Unlock);
    other.load_path(path.clone(), true, key.into()).unwrap();
    assert!(other.path.is_none() && other.dirty);
    assert_eq!(other.hub.password, key);
    other.path = Some(d.0.join("gerettet.icraft"));
    assert!(other.save(false));
    assert!(!path.exists());
}
#[test]
fn automatic_refresh_replays_formulas_and_rolls_back_whole_batch() {
    let d = Scratch::new();
    let mut s = Studio::new(None);
    let a = d.put("eins.csv", "Ort;Menge\nA;10");
    let b = d.put("zwei.csv", "Wert\n5");
    s.read_source(a.clone(), false);
    s.accept(false);
    query::append(
        &mut s,
        query::Step::Calculate {
            name: "Wert".into(),
            expr: "[Menge]*3".into(),
        },
    )
    .unwrap();
    s.read_source(b.clone(), false);
    s.accept(false);
    assert!(s.book.bindings.iter().all(Option::is_some));
    fs::write(a, "Ort;Menge\nA;50").unwrap();
    fs::write(&b, "Wert\n4").unwrap();
    let ctx = Context::default();
    let wait = |s: &mut Studio| {
        for _ in 0..250 {
            s.begin_frame(&ctx);
            if s.hub.job.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("background operation timed out")
    };
    s.hub.auto = true;
    s.hub.minutes = 1;
    s.hub.last_tick = Some(std::time::Instant::now() - std::time::Duration::from_secs(90));
    s.begin_frame(&ctx);
    wait(&mut s);
    assert_eq!(s.book.tables[0].rows, [["A", "50", "150"]]);
    assert_eq!(s.book.tables[1].rows, [["4"]]);
    s.undo(false);
    assert_eq!(s.book.tables[0].rows, [["A", "10", "30"]]);
    fs::write(b, "Mismatch\n5").unwrap();
    s.refresh_linked(&ctx, None);
    wait(&mut s);
    assert_eq!(s.book.tables[0].rows, [["A", "10", "30"]]);
    assert!(s.dialog == Dialog::Error && !s.hub.auto);
}
#[test]
fn multipage_pdf_exports_every_page_and_restores_selection() {
    let d = Scratch::new();
    let mut app = report();
    app.add_page(true);
    app.add_page(true);
    app.selected = Some(0);
    app.zoom = 1.5;
    let p = d.0.join("drei.pdf");
    app.begin_pdf(p.clone());
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(80., 40.));
    for (i, c) in [Color32::RED, Color32::GREEN, Color32::BLUE]
        .into_iter()
        .enumerate()
    {
        assert_eq!(app.page, i);
        app.capture_page(&ColorImage::new([80, 40], c), rect)
            .unwrap();
    }
    assert!(app.export.is_none());
    assert_eq!((app.page, app.selected, app.zoom), (2, Some(0), 1.5));
    let bytes = fs::read(&p).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 3 /Kids [3 0 R 6 0 R 9 0 R]"));
    assert_eq!(text.matches("/Type /Page ").count(), 3);
    assert_eq!(text.matches("/Subtype /Image").count(), 3);
    let xref = text.rsplit_once("\nxref\n").unwrap().1;
    for (i, line) in xref.lines().skip(2).take(11).enumerate() {
        let offset: usize = line[..10].parse().unwrap();
        assert!(bytes[offset..].starts_with(format!("{} 0 obj\n", i + 1).as_bytes()))
    }
}
#[test]
fn failed_write_is_atomic_and_legacy_file_upgrades_without_touching_original() {
    let d = Scratch::new();
    let mut s = report();
    let p = d.0.join("v1.icraft");
    let mut old = serde_json::to_value(&s.book).unwrap();
    old["version"] = 1.into();
    old.as_object_mut().unwrap().remove("queries");
    old["pages"][0]["charts"][0]
        .as_object_mut()
        .unwrap()
        .remove("options");
    let data = serde_json::to_vec(&old).unwrap();
    fs::write(&p, &data).unwrap();
    s.load_path(p.clone(), false, String::new()).unwrap();
    assert_eq!(s.book.version, 3);
    let blocked = p.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&blocked, "blocked").unwrap();
    assert!(workspace::atomic(&p, b"new contents").is_err());
    assert_eq!(fs::read(p).unwrap(), data);
    assert_eq!(fs::read_to_string(blocked).unwrap(), "blocked");
}

#[test]
fn matrix_copy_shows_row_grand_totals_and_still_contains_cell_outputs() {
    let mut s = Studio::new(None);
    s.book.add(table(
        "Fakten",
        "Gruppe;Wert;Monat\nA;1;Feb\nA;2;Jan\nB;4;Jan",
    ));
    s.add_chart(Kind::Table, false);
    let c = &mut s.book.pages[0].charts[0];
    c.options.mode = MATRIX;
    c.options.detail = Some(2);
    let shared = s.sharing_copy(1).unwrap();
    assert_eq!(shared.tables[0].columns.len(), 4);
    assert_eq!(shared.tables[0].rows[0], ["A", "1", "2", "3"]);
    assert_eq!(
        shared.series(&shared.pages[0].charts[0], &shared.masks(0)),
        [("A".into(), 3.), ("B".into(), 4.)]
    );
}
#[test]
fn imported_layout_maps_by_field_name_after_restart() {
    let mut b = Book::default();
    b.add(table("Umsatz", "Ort;Preis"));
    query::project_fields(&mut b);
    let mut b: Book = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
    query::refresh(&mut b, 0, table("CSV", "Preis;Telefon;Ort\n5;123;A")).unwrap();
    assert_eq!(b.tables[0].rows, [["A", "5"]]);
    assert!(query::refresh(&mut b, 0, table("CSV", "Preis;Telefon\n6;123")).is_err());
    assert_eq!(b.tables[0].rows, [["A", "5"]]);
}

/// A second test process creates a snapshot and exits without clearing it.
/// Its profile points exclusively at this test's scratch directory.
#[test]
fn crash_snapshot_is_replaced_discovered_and_removed_after_save() {
    const CHILD: &str = "INSIGHTCRAFT_TEST_RECOVERY_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let d = Scratch::new();
        for phase in ["write", "restore"] {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "workflow_tests::crash_snapshot_is_replaced_discovered_and_removed_after_save",
                ])
                .env(CHILD, phase)
                .env("LOCALAPPDATA", &d.0)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{} {}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            let folder = d.0.join("InsightCraft").join("Recovery");
            assert_eq!(
                fs::read_dir(&folder).unwrap().count(),
                usize::from(phase == "write")
            );
        }
        let profile = d.0.join("InsightCraft");
        fs::remove_dir(profile.join("Recovery")).unwrap();
        fs::remove_dir(profile).unwrap();
    } else if std::env::var(CHILD).unwrap() == "write" {
        let mut s = report();
        s.snapshot().unwrap();
        let path = s.hub.recovery_file.clone().unwrap();
        s.hub.scan();
        assert!(s.hub.candidates.is_empty());
        s.book.pages[0].name = "Sensible Projektbezeichnung".into();
        s.snapshot().unwrap();
        assert_eq!(s.hub.recovery_file.as_ref(), Some(&path));
        let data = fs::read(&path).unwrap();
        assert!(!data.windows(7).any(|w| w == b"Projekt"));
    } else {
        let mut s = Studio::new(None);
        s.hub.scan();
        assert_eq!(s.hub.candidates.len(), 1);
        let path = s.hub.candidates[0].clone();
        s.load_path(path.clone(), true, String::new()).unwrap();
        assert_eq!(s.book.pages[0].name, "Sensible Projektbezeichnung");
        assert!(s.path.is_none() && s.dirty);
        let d = Scratch::new();
        s.path = Some(d.0.join("recovered.icraft"));
        assert!(s.save(false));
        assert!(!path.exists());
    }
}

#[path = "local_workflow_tests.rs"]
mod local_workflow_tests;
