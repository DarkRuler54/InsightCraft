use super::*;
use crate::{Dialog, Studio};
use std::path::PathBuf;
use std::time::{Duration, Instant};
struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("sources17-{name}-{}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn complete(s: &mut Studio) {
    let ctx = eframe::egui::Context::default();
    let timeout = Instant::now();
    while s.hub.job.is_some() {
        assert!(timeout.elapsed() < Duration::from_secs(30));
        s.begin_frame(&ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn monthly_folder_preview_refresh_new_file_and_atomic_failure() {
    let dir = Folder::new("monthly");
    let p = &dir.0;
    fs::write(p.join("01.csv"), "Monat;Wert\nJanuar;10").unwrap();
    fs::write(p.join("02.TSV"), "Wert\tMonat\n20\tFebruar").unwrap();
    fs::write(p.join("~$test.xlsx"), b"ignore").unwrap();
    fs::create_dir(p.join("Sub")).unwrap();
    fs::write(p.join("Sub").join("ignored.csv"), "Other\n100").unwrap();
    let mut s = Studio::new(None);
    s.read_selection(vec![p.clone()]);
    assert!(s.hub.job.is_some());
    complete(&mut s);
    assert!(s.dialog == Dialog::Preview, "{}", s.err);
    assert_eq!(s.preview[0].rows, [["Januar", "10"], ["Februar", "20"]]);
    s.accept(false);
    assert!(s.dirty);
    assert!(!serde_json::to_string(&s.book)
        .unwrap()
        .contains(&p.to_string_lossy().replace('\\', "\\\\")));
    crate::xlsx::export(
        &parse("Daten", "Monat;Wert\nMärz;30").unwrap(),
        &p.join("03.xlsx"),
    )
    .unwrap();
    let ctx = eframe::egui::Context::default();
    s.refresh_linked(&ctx, None);
    complete(&mut s);
    assert_eq!(s.book.tables[0].rows[2], ["März", "30"]);
    fs::write(p.join("00.csv"), "Wert;Monat\n100;Start").unwrap();
    s.refresh_linked(&ctx, None);
    complete(&mut s);
    assert_eq!(s.book.tables[0].rows[0], ["Start", "100"]);
    assert_eq!(s.book.tables[0].rows[3], ["März", "30"]);
    let state = serde_json::to_vec(&s.book).unwrap();
    fs::write(p.join("04.csv"), "Monat;Kunden\nApril;6").unwrap();
    s.refresh_linked(&ctx, Some(0));
    complete(&mut s);
    assert!(s.dialog == Dialog::Error && s.err.contains("04.csv"));
    assert_eq!(serde_json::to_vec(&s.book).unwrap(), state);
}

#[test]
fn folder_combines_worksheets_by_name_and_rejects_missing_sheets() {
    let dir = Folder::new("multi");
    let p = &dir.0;
    for (i, sheets) in [
        [("A.csv", "X\n1"), ("B.csv", "Z\n2")],
        [("B.csv", "Z\n3"), ("A.csv", "X\n4")],
    ]
    .iter()
    .enumerate()
    {
        fs::write(p.join(format!("{i}.zip")), tests::zip(sheets)).unwrap();
    }
    let out = read(p).unwrap();
    assert_eq!(out[0].name, "A.csv");
    assert_eq!(out[0].rows, [["1"], ["4"]]);
    assert_eq!(out[1].rows, [["2"], ["3"]]);
    fs::write(p.join("3.zip"), tests::zip(&[("B.csv", "Z\n5")])).unwrap();
    assert!(read(p).is_err());
}
#[test]
fn zip_crc_member_names_and_refresh_do_not_fall_back_to_wrong_sheet() {
    let dir = Folder::new("zip");
    let p = dir.0.join("Report.zip");
    let data = tests::zip(&[("Other/t.csv", "x\n1"), ("x.json", r#"[{"x":2}]"#)]);
    fs::write(&p, &data).unwrap();
    assert_eq!(read(&p).unwrap()[0].name, "Other/t.csv");
    assert!(!dir.0.join("Other").exists());
    let link = crate::workspace::Source::File(p.clone(), "x.json".into());
    assert_eq!(link.load().unwrap().rows, [["2"]]);
    fs::write(&p, tests::zip(&[("Other/t.csv", "x\n1")])).unwrap();
    assert!(link.load().is_err());
    let mut bad = data;
    let central = bad.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    bad[central + 16] ^= 0x40;
    assert!(sources::bundle(&bad).is_err());
    for name in ["../bad.csv", "/drive.csv", "A:\\bad.csv", "one.zip"] {
        assert!(sources::bundle(&tests::zip(&[(name, "x\n1")])).is_err());
    }
}

#[test]
fn nested_json_jsonl_and_ndjson_keep_ids_and_detect_duplicates() {
    let row = r#"{"account":{"id":1234567890123456789012345,"flags":[1,2]},"value":10.25}"#;
    let u = json_table("A", &format!("[{row},{{}}]")).unwrap();
    assert_eq!(u.columns, ["account.flags", "account.id", "value"]);
    assert_eq!(u.rows[0], ["[1,2]", "1234567890123456789012345", "10.25"]);
    for ext in ["jsonl", "ndjson"] {
        assert_eq!(
            from_bytes("A", ext, format!("\u{feff}{row}\n\n{{}}").into_bytes()).unwrap(),
            std::slice::from_ref(&u)
        );
    }
    for raw in [
        r#"{"a":{"x":1,"x":2}}"#,
        r#"{"x.y":2,"x":{"y":3}}"#,
        r#"{"a":{"x":1},"a":{"y":2}}"#,
    ] {
        assert!(sources::json_lines("", raw).is_err());
    }
    assert!(
        sources::json_lines("", &format!("{}0{}", r#"{"s":"#.repeat(32), "}".repeat(32))).is_err()
    );
}

#[test]
fn xml_attributes_sparse_nested_values_and_dtd_protection() {
    let t = sources::xml_table(
        "D",
        br#"<root>
        <r id="20"><address><city>A &amp; B</city></address><value>7</value></r>
        <r id="21"><value><![CDATA[9]]></value></r>
        </root>"#,
    )
    .unwrap();
    assert_eq!(t.columns, ["@id", "address.city", "value"]);
    assert_eq!(t.rows, [["20", "A & B", "7"], ["21", "", "9"]]);
    for text in [
        "<!DOCTYPE d><d/>",
        "<r><a/><b/></r>",
        "<r><a><x>1</x><x>2</x></a></r>",
    ] {
        assert!(sources::xml_table("E", text.as_bytes()).is_err())
    }
}

#[test]
fn ods_repetitions_dates_and_merged_cells_are_bounded() {
    let content = r#"<document><table name="Test">
    <table-row><table-cell><p>Date</p></table-cell><table-cell><p>Comment</p></table-cell><table-cell><p>Amount</p></table-cell></table-row>
    <table-row number-rows-repeated="2"><table-cell date-value="2025-01-30"><p>30.01.25</p></table-cell><table-cell><p>Hello<s c="2"/>you</p></table-cell><table-cell value="2.50"><p>2,50</p></table-cell><table-cell number-columns-repeated="16381"/></table-row>
    <table-row><covered-table-cell number-columns-repeated="2"/><table-cell value="10"/></table-row>
    <table-row number-rows-repeated="1048572"><table-cell number-columns-repeated="16384"/></table-row></table></document>"#;
    let t = &sources::ods(&tests::zip(&[("content.xml", content)])).unwrap()[0];
    assert_eq!(t.rows.len(), 3);
    assert_eq!(t.rows[1], ["2025-01-30", "Hello  you", "2.50"]);
    assert_eq!(t.rows[2], ["", "", "10"]);
    let huge = content.replace("rows-repeated=\"2\"", "rows-repeated=\"10000001\"");
    assert!(sources::ods(&tests::zip(&[("content.xml", &huge)])).is_err());
}
#[test]
fn csv_every_byte_boundary_preserves_quotes_crlf_utf8() {
    let data = "A;B;C\r\n1;\"X\r\nY\"\"z\";0\r\n2;β;9";
    let expected = parse("T", data).unwrap();
    for (offset, _) in data.char_indices() {
        let mut parser = Delimited::new(';');
        parser.feed(&data[..offset]).unwrap();
        parser.feed(&data[offset..]).unwrap();
        assert_eq!(parser.finish("T").unwrap(), expected);
    }
}
#[test]
fn streamed_csv_crosses_multibyte_boundary_and_uses_one_encoding_per_file() {
    let d = Folder::new("csv");
    let f = d.0.join("Analyse.csv");
    let mut data = "Ort;Wert\r\n".to_string();
    data.push_str(&"A;10\r\n".repeat((MIB - 40) / 6));
    data.push_str(&"X".repeat(MIB + 3 - data.len()));
    data.push_str("☀;11\r\n");
    data.push_str(&"B;12\r\n".repeat(540_000));
    fs::write(&f, &data).unwrap();
    let out = read(&f).unwrap();
    assert!(out[0].rows[(MIB - 40) / 6][0].ends_with('☀'));
    assert_eq!(out[0].rows.last().unwrap(), &["B", "12"]);
    drop(out);
    let mut raw = b"Ort;Wert\n".to_vec();
    raw.extend_from_slice(&b"H;1\n".repeat(270_000));
    raw.extend_from_slice(b"\xc4;1");
    fs::write(&f, raw).unwrap();
    assert_eq!(
        stream_csv("T", File::open(&f).unwrap(), false)
            .unwrap()
            .rows
            .last()
            .unwrap(),
        &["Ä", "1"]
    );
}
#[test]
fn worker_can_be_cancelled_before_io() {
    let p = std::sync::Arc::new(Progress::default());
    p.cancel();
    assert!(p.run(|| parse("A", "X\n10")).is_err());
    assert!(parse("A", "X\n10").is_ok());
}

#[test]
#[ignore = "large local import. Run alone with --release --ignored --nocapture"]
fn ten_million_rows_real_csv_and_card() {
    use crate::model::{Book, Chart, Kind};
    let d = Folder::new("scale");
    let p = d.0.join("Large.csv");
    for n in [1_000_000, 5_000_000, 10_000_000] {
        let mut f = BufWriter::new(File::create(&p).unwrap());
        f.write_all(b"Region;Value\r\n").unwrap();
        let data = b"A;10\r\nB;5\r\n".repeat(5000);
        for _ in 0..n / 10000 {
            f.write_all(&data).unwrap();
        }
        f.flush().unwrap();
        drop(f);
        let start = Instant::now();
        let mut b = Book::default();
        b.add(read(&p).unwrap().pop().unwrap());
        let load = start.elapsed();
        assert_eq!(b.tables[0].rows.len(), n);
        let mut c = Chart::new(Kind::Card, 0, Some(&b.tables[0]), 0);
        c.options.measure = "SUM([Value])".to_owned();
        let eval = Instant::now();
        let result = b.series(&c, &b.masks(0));
        assert_eq!(result[0].1, n as f64 * 7.5);
        let cold = eval.elapsed();
        let mark = Instant::now();
        assert_eq!(b.series(&c, &b.masks(0)), result);
        eprintln!(
            "{n} rows: load {load:?}, fresh card {cold:?}, warm {:?}, total {}",
            mark.elapsed(),
            result[0].1
        );
        b.pages[0].filters.push(crate::model::Filter {
            table: 0,
            col: 0,
            op: 1,
            term: "a".into(),
        });
        let start = Instant::now();
        assert_eq!(b.series(&c, &b.masks(0))[0].1, n as f64 * 5.);
        let first = start.elapsed();
        b.pages[0].filters[0].term = "b".into();
        let start = Instant::now();
        assert_eq!(b.series(&c, &b.masks(0))[0].1, n as f64 * 2.5);
        eprintln!(
            "{n} rows: text filter + card fresh {first:?}, warm {:?}",
            start.elapsed()
        );
        crate::model::clear_column_cache();
    }
}

#[test]
fn card_columnar_path_matches_ordinary_grouping_including_blanks_and_mixed_formulas() {
    use crate::model::{Book, Chart, Kind};
    let mut b = Book::default();
    let mut table = parse("F", "k;v\nA;1\nA;5\nA;2,31\nA;3\nA;\nA;NaN\nA;-120,25").unwrap();
    let batch = table.rows.clone();
    for _ in 0..300 {
        table.rows.extend_from_slice(&batch);
    }
    b.add(table);
    let mut c = Chart::new(Kind::Card, 0, Some(&b.tables[0]), 0);
    c.x = Some(0);
    c.y = Some(1);
    let mut masks = b.masks(0);
    for (i, m) in masks[0].iter_mut().enumerate() {
        *m = i % 5 != 0;
    }
    for agg in 0..10 {
        c.agg = agg;
        for expr in ["", "SUM([v])+COUNTROWS()", "AVERAGE([v])*COUNT([v])"] {
            c.options.measure = expr.to_owned();
            c.kind = Kind::Card;
            let single = b.series(&c, &masks);
            c.kind = Kind::Column;
            let grouped = b.series(&c, &masks);
            assert_eq!(single.len(), 1, "{agg} {expr}");
            assert_eq!(single[0].1, grouped[0].1, "{agg} {expr}");
        }
    }
}

#[test]
fn excessive_categories_report_diagnostic_instead_of_truncating_data() {
    use crate::model::{Book, Chart, Kind};
    let mut b = Book::default();
    b.add(Table {
        name: "Kategorie".into(),
        columns: vec!["ID".into()],
        rows: (0..250_001).map(|i| vec![i.to_string()]).collect(),
    });
    let mut c = Chart::new(Kind::Column, 0, Some(&b.tables[0]), 0);
    c.x = Some(0);
    c.agg = 2;
    let (series, analysis) = b.analyse(&c, &b.masks(0));
    assert!(series.is_empty());
    assert!(analysis.error.unwrap().contains("250.000"));
}

#[test]
fn folder_batch_refresh_uses_explicit_manifest_and_preserves_input() {
    let d = Folder::new("batch");
    let dir = d.0.join("Eingang");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("A.csv"), "Umsatz;Ort\n42;Köln").unwrap();
    fs::write(dir.join("B.json"), r#"[{"Ort":"Dresden","Umsatz":19}]"#).unwrap();
    let mut b = crate::model::Book::default();
    b.add(parse("Umsatz", "Ort;Umsatz\nZürich;1").unwrap());
    let input = d.0.join("report.icraft");
    let output = d.0.join("changed.icraft");
    let plan = d.0.join("plan.json");
    crate::model::save(&b, &input).unwrap();
    fs::write(&plan, r#"[{"table":"Umsatz","path":"Eingang"}]"#).unwrap();
    crate::batch::refresh(&input, &plan, &output).unwrap();
    assert_eq!(
        crate::model::open(&output).unwrap().tables[0].rows,
        [["Köln", "42"], ["Dresden", "19"]]
    );
    assert_eq!(
        crate::model::open(&input).unwrap().tables[0].rows,
        [["Zürich", "1"]]
    );
    assert!(!fs::read_to_string(output).unwrap().contains("Eingang"));
}
