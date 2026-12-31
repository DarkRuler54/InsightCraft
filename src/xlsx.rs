//! Single-sheet Office Open XML export. Text is always an inline string, never
//! an Excel formula or link. No expression, query or connection leaves the app.
use crate::locale::tr;
use crate::Table;
use flate2::{write::DeflateEncoder, Compression, Crc};
use std::{
    fmt::Write as _,
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

type Result<T> = std::result::Result<T, String>;
const MAX_FILE: usize = 64 << 20;
const MAX_SHEET: usize = 127 << 20;
fn too_large() -> &'static str {
    tr(
        "Die Excel-Datei ist zu groß. Bitte weniger Zeilen oder Spalten auswählen.",
        "The Excel file is too large. Select fewer rows or columns.",
    )
}
fn io_error() -> &'static str {
    tr(
        "Excel-Export fehlgeschlagen. Bitte die Zieldatei schließen und den Speicherort prüfen.",
        "Excel export failed. Close the destination file and check the folder.",
    )
}

const TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
</Types>"#;
const ROOT: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;
const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#;
const STYLES: &str = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
<fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><color rgb="FFFFFFFF"/><sz val="11"/><name val="Calibri"/></font></fonts>
<fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FF006C68"/><bgColor indexed="64"/></patternFill></fill></fills>
<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>
<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
<cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1"/></cellXfs>
<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>
</styleSheet>"#;

// ZIP32, with a fixed set of part names. Metadata is stored and sheet XML
// compressed using the same flate2 dependency as the workbook reader.
#[derive(Default)]
pub(crate) struct Archive {
    bytes: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

fn short(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}
fn word(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

impl Archive {
    fn metadata(&mut self, name: &str, data: &str) {
        let mut crc = Crc::new();
        crc.update(data.as_bytes());
        self.part(name, data.as_bytes(), &crc, 0);
    }

    pub(crate) fn part(&mut self, name: &str, data: &[u8], crc: &Crc, method: u16) {
        let offset = self.bytes.len() as u32;
        word(&mut self.bytes, 0x04034b50);
        word(&mut self.central, 0x02014b50);
        short(&mut self.central, 20);
        for buf in [&mut self.bytes, &mut self.central] {
            for number in [20, 0, method, 0, 0x21] {
                // DOS date 1980-01-01
                short(buf, number);
            }
            word(buf, crc.sum());
            word(buf, data.len() as u32);
            word(buf, crc.amount());
            short(buf, name.len() as u16);
            short(buf, 0);
        }
        self.bytes.extend_from_slice(name.as_bytes());
        self.bytes.extend_from_slice(data);
        self.central.extend_from_slice(&[0; 10]);
        word(&mut self.central, offset);
        self.central.extend_from_slice(name.as_bytes());
        self.count += 1;
    }

    pub(crate) fn finish(mut self) -> Result<Vec<u8>> {
        let offset = self.bytes.len() as u32;
        self.bytes.extend_from_slice(&self.central);
        word(&mut self.bytes, 0x06054b50);
        word(&mut self.bytes, 0);
        short(&mut self.bytes, self.count);
        short(&mut self.bytes, self.count);
        word(&mut self.bytes, self.central.len() as u32);
        word(&mut self.bytes, offset);
        short(&mut self.bytes, 0);
        if self.bytes.len() > MAX_FILE {
            return Err(too_large().into());
        }
        Ok(self.bytes)
    }
}

fn sheet_name(source: &str) -> String {
    let mut name = String::new();
    let mut units = 0;
    for c in source.trim().trim_matches('\'').chars() {
        if units + c.len_utf16() > 31 {
            break;
        }
        units += c.len_utf16();
        name.push(
            if c.is_control()
                || matches!(
                    c,
                    '[' | ']' | ':' | '*' | '?' | '/' | '\\' | '\u{fffe}' | '\u{ffff}'
                )
            {
                '_'
            } else {
                c
            },
        );
    }
    let name = name.trim().trim_matches('\'');
    if name.is_empty() || name.eq_ignore_ascii_case("History") {
        tr("Daten", "Data").to_owned()
    } else {
        name.to_owned()
    }
}

fn escape(out: &mut String, text: &str) -> Result<()> {
    for (offset, ch) in text.char_indices() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#13;"),
            '\t' | '\n' => out.push(ch),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {
                return Err(tr(
                    "Die Zelle enthält ein für Excel ungültiges Steuerzeichen.",
                    "The cell contains a control character not supported by Excel.",
                )
                .into());
            }
            '_' => {
                // In SpreadsheetML a literal _xNNNN_ needs its leading
                // underscore escaped to prevent Excel interpreting a codepoint.
                let tail = &text.as_bytes()[offset..];
                if tail.len() >= 7
                    && tail[1] == b'x'
                    && tail[6] == b'_'
                    && tail[2..6].iter().all(u8::is_ascii_hexdigit)
                {
                    out.push_str("_x005F_");
                } else {
                    out.push('_');
                }
            }
            _ => out.push(ch),
        }
    }
    Ok(())
}

fn column(mut n: usize) -> String {
    let mut text = String::new();
    while n > 0 {
        n -= 1;
        text.insert(0, char::from(b'A' + (n % 26) as u8));
        n /= 26;
    }
    text
}

// Avoid converting codes like 00123 and numbers beyond Excel's 15 digits.
// Currency, dates and regionally ambiguous text stay exactly as supplied.
fn numeric(raw: &str) -> bool {
    let text = raw.strip_prefix('-').unwrap_or(raw);
    let (left, right) = text.split_once('.').unwrap_or((text, ""));
    !left.is_empty()
        && !text.ends_with('.')
        && (left.len() == 1 || !left.starts_with('0'))
        && left.len() + right.len() <= 15
        && left
            .bytes()
            .chain(right.bytes())
            .all(|b| b.is_ascii_digit())
}

fn cell(xml: &mut String, col: &str, row: usize, value: &str) -> Result<()> {
    if value.is_empty() {
        return Ok(());
    }
    if value.encode_utf16().take(32_768).count() > 32_767 {
        return Err(format!(
            "{col}{row} – {}",
            tr(
                "Excel unterstützt höchstens 32.767 Zeichen pro Zelle.",
                "Excel supports at most 32,767 characters per cell."
            )
        ));
    }
    if row > 1 && numeric(value) {
        write!(xml, r#"<c r="{col}{row}"><v>{value}</v></c>"#).unwrap();
    } else {
        let style = if row == 1 { r#" s="1""# } else { "" };
        write!(
            xml,
            r#"<c r="{col}{row}"{style} t="inlineStr"><is><t xml:space="preserve">"#
        )
        .unwrap();
        escape(xml, value).map_err(|e| format!("{col}{row} – {e}"))?;
        xml.push_str("</t></is></c>");
    }
    Ok(())
}

pub(crate) fn workbook(table: &Table) -> Result<Vec<u8>> {
    let width = table.columns.len();
    if !(1..=16_384).contains(&width) || table.rows.len() > 1_048_575 {
        return Err(too_large().into());
    }
    let mut name = String::new();
    escape(&mut name, &sheet_name(&table.name))?;
    let workbook = format!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="{name}" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    );
    let mut archive = Archive::default();
    archive.metadata("[Content_Types].xml", TYPES);
    archive.metadata("_rels/.rels", ROOT);
    archive.metadata("xl/workbook.xml", &workbook);
    archive.metadata("xl/_rels/workbook.xml.rels", RELS);
    archive.metadata("xl/styles.xml", STYLES);

    let letters: Vec<_> = (1..=width).map(column).collect();
    let range = format!("A1:{}{}", letters[width - 1], table.rows.len() + 1);
    let mut xml = format!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension ref="{range}"/><sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><sheetFormatPr defaultColWidth="18" defaultRowHeight="15"/>"#
    );
    xml.push_str("<cols>");
    // Fit long labels and common data to the first viewport, keeping wide notes bounded.
    for (i, column) in table.columns.iter().enumerate() {
        let w = std::iter::once(column)
            .chain(table.rows.iter().take(256).filter_map(|row| row.get(i)))
            .map(|s| s.chars().take(56).count())
            .max()
            .unwrap_or_default();
        let col = i + 1;
        write!(
            xml,
            r#"<col min="{col}" max="{col}" width="{}" customWidth="1"/>"#,
            (w + 4).clamp(12, 60)
        )
        .unwrap();
    }
    xml.push_str("</cols><sheetData>");
    let mut crc = Crc::new();
    let mut stream = DeflateEncoder::new(Vec::new(), Compression::fast());
    let mut flush = |xml: &mut String| -> Result<()> {
        if crc.amount() as usize + xml.len() > MAX_SHEET || stream.get_ref().len() > MAX_FILE {
            return Err(too_large().into());
        }
        crc.update(xml.as_bytes());
        stream.write_all(xml.as_bytes()).map_err(|_| io_error())?;
        xml.clear();
        Ok(())
    };
    for (i, row) in std::iter::once(&table.columns)
        .chain(&table.rows)
        .enumerate()
    {
        let num = i + 1;
        if row.len() != width {
            return Err(format!(
                "{} {num} – {}",
                tr("Zeile", "Row"),
                tr(
                    "Abweichende Spaltenanzahl.",
                    "Unexpected number of columns."
                )
            ));
        }
        write!(xml, r#"<row r="{num}">"#).unwrap();
        for (c, value) in letters.iter().zip(row) {
            cell(&mut xml, c, num, value)?;
            if xml.len() >= 128 * 1024 {
                flush(&mut xml)?;
            }
        }
        xml.push_str("</row>");
    }
    write!(
        xml,
        r#"</sheetData><autoFilter ref="{range}"/></worksheet>"#
    )
    .unwrap();
    flush(&mut xml)?;
    let data = stream.finish().map_err(|_| io_error())?;
    archive.part("xl/worksheets/sheet1.xml", &data, &crc, 8);
    archive.finish()
}

pub fn export(table: &Table, path: &Path) -> Result<()> {
    if !crate::model::local(path)
        || !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("xlsx"))
    {
        return Err(tr(
            "Bitte eine lokale Datei mit der Endung .xlsx wählen.",
            "Choose a local file ending in .xlsx.",
        )
        .into());
    }
    let bytes = workbook(table)?;
    let tmp = path.with_extension(format!("xlsx.{}.tmp", std::process::id()));
    let mut file = File::create_new(&tmp).map_err(|e| format!("{} {e}", io_error()))?;
    let result: io::Result<()> = (|| {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    result.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("{} {e}", io_error())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn path(name: &str) -> std::path::PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        fs::create_dir_all(&root).unwrap();
        root.join(format!("export-{name}-{}.xlsx", std::process::id()))
    }

    #[test]
    fn workbook_round_trip_unicode_numbers_and_literals() {
        let file = path("März");
        let mut table = Table {
            name: "Umsatz & Ertrag".into(),
            columns: vec!["Stadt".into(), "Betrag".into(), "Wortlaut".into()],
            rows: vec![
                vec!["Köln".into(), "-12.75".into(), "=SUM(A2)".into()],
                vec![
                    "  東京 🧾 ".into(),
                    "12,75".into(),
                    "abc & <tag> \"\r\n  z".into(),
                ],
                vec!["".into(), "00123".into(), "+123".into()],
            ],
        };
        for n in 4..=28 {
            table.columns.push(format!("Spalte {n}"));
            for row in &mut table.rows {
                row.push(format!("Zelle {n}"));
            }
        }
        export(&table, &file).unwrap();
        let data = crate::import::read(&file).unwrap();
        assert_eq!(data, vec![table]);
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn many_rows_cross_compression_buffers_without_truncating() {
        let file = path("mehrere-bloecke");
        let table = Table {
            name: "Daten".into(),
            columns: vec!["Nummer".into(), "Währung".into(), "Anmerkung".into()],
            rows: (0..4096)
                .map(|i| {
                    vec![
                        i.to_string(),
                        format!("{i}.50"),
                        format!("Zeile {i} & Überschrift <Jahr>"),
                    ]
                })
                .collect(),
        };
        export(&table, &file).unwrap();
        let imported = crate::import::read(&file).unwrap();
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].rows.len(), table.rows.len());
        assert!(imported[0] == table);
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn formula_text_and_ids_stay_literal_and_sheet_names_are_valid() {
        let mut xml = String::new();
        for (i, text) in [
            "=1+2",
            "00001",
            "+34",
            "1000000000000001",
            "@test",
            "-42.75",
            "_x0041_",
        ]
        .iter()
        .enumerate()
        {
            cell(&mut xml, "A", i + 2, text).unwrap();
        }
        assert!(!xml.contains("<f>"));
        assert_eq!(xml.matches("inlineStr").count(), 6);
        assert!(xml.contains("<v>-42.75</v>"));
        assert!(xml.contains("_x005F_x0041_"));
        assert_eq!(column(16_384), "XFD");
        assert_eq!(sheet_name("'A:B/2026'"), "A_B_2026");
        assert!(sheet_name(&"🧾".repeat(32)).encode_utf16().count() <= 31);
    }

    #[test]
    fn invalid_or_interrupted_export_keeps_original() {
        let file = path("bereits-vorhanden");
        let tmp = file.with_extension(format!("xlsx.{}.tmp", std::process::id()));
        File::create_new(&file)
            .unwrap()
            .write_all(b"Original")
            .unwrap();
        let mut table = Table {
            name: "Daten".into(),
            columns: vec!["Wert".into()],
            rows: vec![vec!["x".repeat(32_768)]],
        };
        assert!(export(&table, &file).is_err());
        table.rows[0][0] = "A\0B".into();
        assert!(export(&table, &file).is_err());
        table.rows[0][0] = "ok".into();
        assert!(export(&table, Path::new(r"\\server\share\Test.xlsx")).is_err());
        File::create_new(&tmp).unwrap();
        assert!(export(&table, &file).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"Original");
        fs::remove_file(&tmp).unwrap();
        export(&table, &file).unwrap();
        assert_eq!(crate::import::read(&file).unwrap(), [table]);
        assert!(!tmp.exists());
        fs::remove_file(file).unwrap();
    }
}
