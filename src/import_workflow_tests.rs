//! File-based import, editing, export, re-import. All fixtures are local and synthetic.
use super::*;
use crate::{date_label, number};

struct Folder(std::path::PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("Lokal-Übung-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn workbook_preserves_literal_escape_text_and_whitespace() {
    let dir = Folder::new("Excel");
    let file = dir.0.join("Prüfung.xlsx");
    let mut t = parse("Ä_x0041_", "Ort;Kennung;Kommentar\nKöln;00123;Test").unwrap();
    t.columns[0] = "Ort_x005F_".into();
    for value in [
        "_x0041_",
        "_x000D_",
        "_x005F_x0041_",
        "a_x005F__x0063_ä",
        "_x0041_x0042_",
        " \t ",
        "  Text  ",
        "x\n y",
        "=SOMME(1;2)",
    ] {
        t.rows
            .push(vec!["Mainz".into(), "000008".into(), value.into()]);
    }
    crate::xlsx::export(&t, &file).unwrap();
    let back = read(&file).unwrap();
    assert_eq!(back, [t]);
}

#[test]
fn excel_serial_dates_keep_day_and_milliseconds() {
    assert_eq!(
        date_text("25569.999999", Format::Date, false).unwrap(),
        "1970-01-01"
    );
    assert_eq!(
        date_text("25569.999999", Format::DateTime, false).unwrap(),
        "1970-01-01 23:59:59.914"
    );
    assert_eq!(
        date_text("25569.000001", Format::Time, false).unwrap(),
        "00:00:00.086"
    );
    assert_eq!(
        date_text("24107.5", Format::DateTime, true).unwrap(),
        "1970-01-01 12:00:00"
    );
    assert!(date_text("2957004", Format::Date, true).is_none());
    assert_eq!(
        date_text("1.5", custom_format("[h]:mm:ss"), false).unwrap(),
        "36:00:00"
    );
    assert_eq!(
        date_text("45292", custom_format("mmm"), false).unwrap(),
        "2024-01-01"
    );
}

#[test]
fn mixed_numeric_conventions_groupings_and_invalid_values() {
    for (txt, want) in [
        ("+1.000,75 €", 1000.75),
        ("1,000.75", 1000.75),
        ("1\u{202F}200,25", 1200.25),
        ("-1,25e-2", -0.0125),
        ("12,5 %", 0.125),
        ("1.234.567", 1234567.0),
        ("1,234,567", 1234567.0),
        ("$1,234.50", 1234.5),
        ("-€ 1.234,50", -1234.5),
        ("($1,234.50)", -1234.5),
        ("0.001", 0.001),
        ("1,234", 1.234),
        ("00123", 123.0),
    ] {
        assert_eq!(number(txt), Some(want), "{txt:?}");
    }
    for txt in [
        "1 2 3",
        "12 34,56",
        "1.2.3,45",
        "1,23.45",
        "-+5",
        "1,23%%",
        "1€$",
        "1,234,5",
        "23.04.2026",
        "1e9999",
        "NaN",
        "",
    ] {
        assert_eq!(number(txt), None, "{txt:?}");
    }
}

#[test]
fn delimited_leading_blank_lines_and_quoted_semicolons() {
    let t = parse("A", "   \r\nOrt,Wert,Kommentar\r\nBonn,1.25,\"A; B, C\"").unwrap();
    assert_eq!(t.columns, ["Ort", "Wert", "Kommentar"]);
    assert_eq!(t.rows[0], ["Bonn", "1.25", "A; B, C"]);
    let t = parse("B", "A,B;Beschreibung,C\n1,Text,2\n2,Text,3").unwrap();
    assert_eq!(t.columns, ["A", "B;Beschreibung", "C"]);
    let t = parse("C", "Ort;Preis\nBonn;1,20\nBerlin;2,40").unwrap();
    assert_eq!(t.columns, ["Ort", "Preis"]);
}

#[test]
fn text_csv_tsv_and_excel_reimports_use_current_file() {
    let dir = Folder::new("Ölpreis");
    let f = dir.0.join("März.tSv");
    let tsv = "Stadt\tDatum\tPreis\r\nKöln\t29.02.2024\t1.200,50 €\r\nWien\t2024-03-01\t0,25";
    for little in [true, false] {
        let bytes: Vec<u8> = std::iter::once(0xfeff)
            .chain(tsv.encode_utf16())
            .flat_map(|u| {
                if little {
                    u.to_le_bytes()
                } else {
                    u.to_be_bytes()
                }
            })
            .collect();
        fs::write(&f, bytes).unwrap();
        let data = read(&f).unwrap();
        assert_eq!(data[0].name, "März");
        assert_eq!(date_label(&data[0].rows[0][1], 4).unwrap(), "2024-02-29");
        assert_eq!(
            data[0]
                .rows
                .iter()
                .map(|r| number(&r[2]).unwrap())
                .sum::<f64>(),
            1200.75
        );
        let xlsx = dir.0.join("März.xlsx");
        let csv = dir.0.join("März.csv");
        crate::xlsx::export(&data[0], &xlsx).unwrap();
        let transfer = read(&xlsx).unwrap();
        export_csv(&transfer[0], &csv).unwrap();
        assert_eq!(read(&csv).unwrap(), data);
        fs::write(&f, "A\tB\n10\t20").unwrap();
        assert_eq!(read(&f).unwrap()[0].rows[0], ["10", "20"]);
    }
    fs::remove_file(&f).unwrap();
    assert!(read(&f).is_err());
    let txt = dir.0.join("Äpfel.TXT");
    fs::write(&txt, b"Artikel|Preis\r\n\xC4pfel|1,29 \x80").unwrap();
    assert_eq!(read(&txt).unwrap()[0].rows[0], ["Äpfel", "1,29 €"]);
}

#[test]
fn financial_json_input_does_not_replace_duplicate_values_or_round_ids() {
    assert!(json_table("X", r#"[{"Wert":10,"Wert":20}]"#).is_err());
    assert!(json_table("X", r#"[{"Wert":10,"W\u0065rt":20}]"#).is_err());
    let data = json_table(
        "X",
        r#"[{"Nr":999999999999999999999999,"Wert":0.123456789012345678,"Ort":"Köln"},{}]"#,
    )
    .unwrap();
    assert_eq!(data.columns, ["Nr", "Ort", "Wert"]);
    assert_eq!(
        data.rows[0],
        ["999999999999999999999999", "Köln", "0.123456789012345678"]
    );
    assert_eq!(data.rows[1], ["", "", ""]);
}

#[test]
fn date_labels_keep_local_days_without_guessing_slash_dates() {
    for s in [
        "2024-02-29T23:59:59.914+01:00",
        "2024-02-29 1:30 PM",
        "2024/2/29",
        "2/29/2024",
        "29/02/2024",
        "29.02.2024 01:23:45",
        "2024-02-29T00:02Z",
    ] {
        assert_eq!(date_label(s, 4).as_deref(), Some("2024-02-29"), "{s}");
    }
    for s in [
        "03/04/2024",
        "2024-02-29T",
        "2024-02-29T12:61",
        "2024-02-29 12:45:60",
        "2024-02-29 0:30 AM",
        "2024-02-29 broken",
        "2024-02-29+😀",
        "2024-02-29T00:00+🍂",
        "2024-+2-29",
        "2023-02-29",
    ] {
        assert_eq!(date_label(s, 4), None, "{s}");
    }
}

#[test]
fn shared_strings_and_inline_rich_text_decode_escapes_once() {
    let source = br#"<sst>
    <si><t>Artikel_x000D_2026</t></si>
    <si><r><t>_x005F_</t></r><r><t>x0041_</t></r></si>
    <si><t>_xD83D__xDCD2_</t></si></sst>"#;
    let strings = shared_strings(source).unwrap();
    assert_eq!(strings, ["Artikel\r2026", "_x0041_", "📒"]);
    let mut b = Book {
        strings,
        ..Book::default()
    };
    let raw =
        br#"<worksheet><row><c t="s"><v>0</v></c><c t="inlineStr"><is><t>Name</t></is></c></row>
    <row><c t="s"><v>1</v></c><c t="inlineStr"><is><t>_x005F_x0041_</t></is></c></row>
    <row><c t="s"><v>2</v></c><c t="b"><v>true</v></c></row></worksheet>"#;
    let t = b.sheet(raw).unwrap().finish("Demo").unwrap();
    assert_eq!(t.rows[0], ["_x0041_", "_x0041_"]);
    assert_eq!(t.rows[1], ["📒", "WAHR"]);
    assert!(b.cell("b", 0, "2".into()).is_err());
    assert!(spreadsheet_text("_xD83D_".to_owned()).is_err());
}

#[test]
fn invalid_local_or_network_inputs_fail_before_writing() {
    let t = parse("Übung", "X\n1").unwrap();
    for p in [
        r"\/server\paths\private",
        r"/\server/paths/private",
        "//server/share/data",
        "https://example.invalid/sheet",
    ] {
        assert!(read(Path::new(&format!("{p}.csv"))).is_err());
        assert!(export_csv(&t, Path::new(&format!("{p}.csv"))).is_err());
        assert!(crate::xlsx::export(&t, Path::new(&format!("{p}.xlsx"))).is_err());
    }
}

#[test]
fn csv_import_handles_units_and_quoted_values_after_padding() {
    let source = "Monitor 17\";Beschreibung;Preis\r\nSerie 24\";  \"Köln; Süd\r\nGröße \"\"M\"\"\" ;12,50\r\nB;  Text  ;2";
    let t = parse("Bestand", source).unwrap();
    assert_eq!(t.columns, ["Monitor 17\"", "Beschreibung", "Preis"]);
    assert_eq!(
        t.rows[0],
        ["Serie 24\"", "Köln; Süd\r\nGröße \"M\"", "12,50"]
    );
    assert_eq!(t.rows[1], ["B", "  Text  ", "2"]);
    let mut stream = Delimited::new(';');
    for c in source.chars() {
        stream.feed(&c.to_string()).unwrap();
    }
    assert_eq!(stream.finish("Bestand").unwrap(), t);
    assert!(parse("Bad", "Name;Umsatz\n1;   \"no end").is_err());
    let pasted = parse(
        "Auftrag",
        "Produkt, Preis, Notiz\nA, \"2,50\", \"Neu, Blau\"",
    )
    .unwrap();
    assert_eq!(pasted.rows[0], ["A", "2,50", "Neu, Blau"]);
}

#[test]
fn ods_ignores_comments_but_preserves_cell_paragraphs() {
    let content = r#"<document xmlns:office="urn:office" xmlns:text="urn:text">
       <table name="Monat"><table-row>
       <table-cell><office:annotation><text:p>Internal</text:p></office:annotation><text:p>Produkt</text:p></table-cell>
       <table-cell><text:p>Kommentar</text:p></table-cell><table-cell><text:p>Wert</text:p></table-cell>
       </table-row><table-row>
       <table-cell><text:p>A</text:p><office:annotation><text:p>Private</text:p></office:annotation></table-cell>
       <table-cell><office:annotation><text:p>Private</text:p></office:annotation></table-cell>
       <table-cell value="2"><text:p>2,00</text:p></table-cell></table-row>
       <table-row><table-cell><text:p>B</text:p></table-cell>
       <table-cell><text:p/><text:p>Text</text:p><text:p/></table-cell>
       <table-cell value="3"/></table-row></table></document>"#;
    let t = &sources::ods(&tests::zip(&[("content.xml", content)])).unwrap()[0];
    assert_eq!(t.columns, ["Produkt", "Kommentar", "Wert"]);
    assert_eq!(t.rows, [["A", "", "2"], ["B", "\nText\n", "3"]]);
}
#[test]
fn ods_rejects_uncalculated_formulas_while_allowing_empty_string_results() {
    let generate = |cell: &str| {
        let xml = format!(
            r#"<document><table name="Plan"><table-row><table-cell><p>Item</p></table-cell><table-cell><p>Total</p></table-cell></table-row><table-row><table-cell><p>A</p></table-cell>{cell}</table-row></table></document>"#
        );
        sources::ods(&tests::zip(&[("content.xml", &xml)]))
    };
    assert!(generate(r#"<table-cell formula="of:=2+3"/>"#).is_err());
    assert_eq!(
        generate(r#"<table-cell formula="of:=2+3" value="5"/>"#).unwrap()[0].rows[0],
        ["A", "5"]
    );
    assert_eq!(
        generate(r#"<table-cell formula="of:=IF(...)" value-type="string" string-value=""/>"#)
            .unwrap()[0]
            .rows[0],
        ["A", ""]
    );
}

#[test]
fn xlsx_rejects_ambiguous_values_and_missing_sheet_but_accepts_chart_sheets() {
    let fixture = |other: &str, cells: &str| {
        let links = format!(
            r#"<Relationships><Relationship Id="r1" Target="worksheets/1.xml" Type="a/worksheet"/>{other}</Relationships>"#
        );
        let sheet = format!(
            r#"<worksheet><row><c r="A1"><v>Total</v></c></row><row>{cells}</row></worksheet>"#
        );
        workbook(&tests::zip(&[
            (
                "xl/workbook.xml",
                r#"<workbook xmlns:r="urn:r"><sheets><sheet name="Plan" r:id="r1"/><sheet name="Actual" r:id="r2"/></sheets></workbook>"#,
            ),
            ("xl/_rels/workbook.xml.rels", &links),
            ("xl/worksheets/1.xml", &sheet),
        ]))
    };
    let cell = r#"<c r="A2"><v>5</v></c>"#;
    let chart = r#"<Relationship Id="r2" Target="chartsheets/1.xml" Type="a/chartsheet"/>"#;
    assert_eq!(fixture(chart, cell).unwrap()[0].rows[0], ["5"]);
    assert!(fixture("", cell).is_err());
    assert!(fixture(chart, &format!(r#"{cell}<c r="A2"><v>3</v></c>"#)).is_err());
    assert!(fixture(
        &format!(r#"{chart}<Relationship Id="r1" Target="worksheets/1.xml" Type="a/worksheet"/>"#),
        cell
    )
    .is_err());
}

#[test]
fn explicit_blank_csv_records_survive_export_and_reimport_without_spurious_lines() {
    let dir = Folder::new("BlankRecords");
    let file = dir.0.join("Export.csv");
    for raw in [
        r#"[{"Wert":1},{"Wert":null},{"Wert":"  "},{"Wert":3}]"#,
        r#"[{"ID":1,"Wert":10},{},{"Wert":"  "},{"ID":2,"Wert":4}]"#,
    ] {
        let t = json_table("Export", raw).unwrap();
        export_csv(&t, &file).unwrap();
        assert_eq!(read(&file).unwrap(), [t]);
    }
    let table = parse("x", "\"\"\r\n\r\nA;B\r\n\r\n\"\";\"\"\r\n \r\n1;2\r\n\r\n").unwrap();
    assert_eq!(table.columns, ["A", "B"]);
    assert_eq!(table.rows, [["", ""], ["1", "2"]]);
}

#[test]
fn xlsx_missing_cached_text_formula_never_silently_disappears() {
    let sheet = |cached: &str| {
        let xml = format!(
            r#"<worksheet><row><c><v>ID</v></c><c><v>Text</v></c></row>
            <row><c><v>42</v></c><c t="str"><f>IF(A2=42,"ok","")</f>{cached}</c></row></worksheet>"#
        );
        Book::default()
            .sheet(xml.as_bytes())
            .and_then(|grid| grid.finish("Source"))
    };
    assert!(sheet("").is_err());
    assert_eq!(sheet("<v/>").unwrap().rows[0], ["42", ""]);
    assert_eq!(sheet("<v>ok</v>").unwrap().rows[0], ["42", "ok"]);
}
