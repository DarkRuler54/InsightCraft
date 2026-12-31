//! User workflows involving more than one file or window.
use super::*;

#[test]
fn second_window_cannot_replace_changes_or_recreate_deleted_report() {
    let d = Scratch::new();
    let path = d.0.join("Jahresübersicht.icraft");
    let mut first = report();
    first.path = Some(path.clone());
    assert!(first.save(false));
    let mut second = Studio::new(None);
    second
        .load_path(path.clone(), false, String::new())
        .unwrap();
    second.add_page(false);
    first.add_page(true);
    first.book.pages[1].name = "Fenster A".into();
    assert!(first.save(false));
    let committed = fs::read(&path).unwrap();
    assert!(!second.save(false));
    assert!(second.dialog == Dialog::Error && second.dirty);
    assert_eq!(fs::read(&path).unwrap(), committed);
    fs::remove_file(&path).unwrap();
    assert!(!second.save(false));
    assert!(!path.exists());
    assert!(second.dirty && second.book.pages.len() == 2);
}

#[test]
fn same_size_edits_and_long_encrypted_reports_check_contents() {
    let d = Scratch::new();
    let p = d.0.join("Intern.icraft");
    let mut b = report();
    b.book.pages[0].name = "A".repeat(140_000);
    b.path = Some(p.clone());
    assert!(b.save(false));
    b.book.pages[0].name = "B".repeat(140_000);
    assert!(b.save(false));
    let mut external = b.book.clone();
    external.pages[0].name = "C".repeat(140_000);
    model::save(&external, &p).unwrap();
    assert!(!b.save(false));
    let pass = "Test Passwort für lokale Fenster";
    workspace::write_report(&external, &p, pass).unwrap();
    b.load_path(p.clone(), false, pass.into()).unwrap();
    b.add_page(false);
    assert!(b.save(false));
    let bytes = fs::read(&p).unwrap();
    assert!(secure::encrypted(&bytes));
    b.add_page(false);
    workspace::write_report(&external, &p, pass).unwrap();
    assert!(!b.save(false));
    assert!(b.dirty);
}

#[test]
fn several_files_selective_preview_refresh_follows_correct_source() {
    let d = Scratch::new();
    let a = d.put("April.csv", "Ort;Wert\nA;10");
    let b = d.put("Mai.tsv", "Ort\tWert\nB\t22");
    let c = d.put("Mai.json", r#"[{"Ort":"C","Wert":3}]"#);
    let mut studio = Studio::new(None);
    studio.read_selection(vec![a, b.clone(), c.clone()]);
    assert!(studio.dialog == Dialog::Preview && !studio.dirty);
    assert_eq!(studio.chosen, vec![true; 3]);
    studio.chosen[0] = false;
    studio.accept(false);
    assert_eq!(studio.book.tables.len(), 2);
    assert_eq!(studio.book.tables[1].name, "Mai (2)");
    assert!(studio.preview_paths.is_empty());
    assert!(!serde_json::to_string(&studio.book)
        .unwrap()
        .contains(".tsv"));
    fs::write(b, "Ort\tWert\nX\t101").unwrap();
    fs::write(c, r#"[{"Ort":"Y","Wert":42}]"#).unwrap();
    let refreshed = studio
        .book
        .bindings
        .iter()
        .flatten()
        .map(|src| src.load().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(refreshed[0].rows[0][1], "101");
    assert!(refreshed[1].rows[0].contains(&"42".to_string()));
    studio.undo(false);
    assert!(studio.book.tables.is_empty() && studio.book.bindings.is_empty());
    studio.undo(true);
    assert_eq!(studio.book.bindings.len(), 2);
}

#[test]
fn failed_multifile_import_never_adds_partial_or_stale_tables() {
    let d = Scratch::new();
    let mut s = report();
    let before = serde_json::to_vec(&s.book).unwrap();
    for bad in ["Bad.json", "Bericht.icraft", "Makro.xlsm"] {
        let file = d.put(bad, "this is invalid");
        let csv = d.put("Probe.csv", "x;y\na;1");
        s.read_selection(vec![csv, file]);
        assert!(s.dialog == Dialog::Error);
        assert!(s.preview.is_empty() && s.preview_paths.is_empty());
        assert_eq!(serde_json::to_vec(&s.book).unwrap(), before);
    }
}

#[test]
fn local_paths_and_consent_are_checked_before_access() {
    for blocked in [
        r"\/server\file",
        r"/\host\folder",
        "//host/abc",
        "file://host/a.csv",
        "https://example.invalid/report",
        "",
        r"C:\a.csv:extra",
    ] {
        assert!(!model::local(Path::new(blocked)), "{blocked}");
    }
    assert!(model::local(Path::new("probe.csv")));
    let mut s = Studio::new(None);
    for mode in [34, 44] {
        s.hub.consent = true;
        s.hub.connector = 3;
        s.hub.connection = "old configuration".into();
        s.act(mode);
        assert_eq!(s.hub.connector, 0);
        assert!(s.hub.connection.is_empty() && !s.hub.consent);
    }
}
