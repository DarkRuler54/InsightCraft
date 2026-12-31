//! Local importers. CSV is streamed in blocks. Archive members never touch the file system.
//! Spreadsheet values are imported as text. No script, formula or external link is evaluated.
use crate::locale::tr;
use crate::Table;
use flate2::{read::DeflateDecoder, Crc};
use serde::de::{Error as _, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Read, Write},
    mem,
    path::Path,
};
use xml::{
    attribute::OwnedAttribute,
    reader::{ParserConfig, XmlEvent},
};

const MIB: usize = 1 << 20;
#[path = "source_quality.rs"]
mod quality;
pub(crate) use quality::Profile;
#[path = "local_sources.rs"]
mod sources;
pub(crate) use sources::align;
#[path = "import_worker.rs"]
mod worker;
pub(crate) use worker::{Progress, Selection};
pub const EXTENSIONS: &[&str] = &[
    "csv", "txt", "tsv", "json", "xlsx", "ods", "xml", "zip", "jsonl", "ndjson",
];
const MAX_INPUT: usize = 1024 * MIB;
pub const MAX_CELLS: usize = 40_000_000;
// A worksheet has its own Grid limit. Bound the total cost of previewing a workbook too.
pub const MAX_BOOK_CELLS: usize = 60_000_000;
pub const MAX_ROWS: usize = 10_000_000;
const MAX_COLS: usize = 512;
fn limit_message() -> &'static str {
    tr("Die Tabelle ist zu groß. Bitte auf höchstens 10 Millionen Zeilen, 512 Spalten und 40 Millionen Zellen aufteilen.","This table is too large. Split it into tables of up to 10 million rows, 512 columns and 40 million cells.")
}
fn too_large_message() -> &'static str {
    tr(
        "Zu viele Daten. Bitte die Datei aufteilen oder kleinere Tabellen auswählen.",
        "Too much data. Split the file or select smaller tables.",
    )
}
fn empty_message() -> &'static str {
    tr(
        "Keine Daten gefunden. Die erste Zeile muss Spaltennamen enthalten.",
        "No data found. The first row must contain column headers.",
    )
}
fn bad_xlsx_message() -> &'static str {
    tr(
        "Ungültige Excel-Datei. Bitte erneut als XLSX ohne Kennwort speichern.",
        "Invalid Excel file. Save it as an XLSX file without a password.",
    )
}
fn unsafe_book_message() -> &'static str {
    tr(
        "Bitte eine XLSX-Datei ohne Makros und externe Datenverknüpfungen verwenden.",
        "Choose an XLSX file without macros or external data links.",
    )
}
type Res<T> = Result<T, String>;

fn local_path(path: &Path) -> Res<()> {
    if !crate::model::local(path) {
        return Err(tr(
            "Bitte die Datei auf einem lokalen Laufwerk auswählen.",
            "Select a file from a local drive.",
        )
        .into());
    }
    Ok(())
}

pub fn read(path: &Path) -> Res<Vec<Table>> {
    local_path(path)?;
    worker::check()?;
    if path.is_dir() {
        return sources::folder(path);
    }
    worker::next_file()?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Tabelle");
    match ext.as_str() {
        x if EXTENSIONS.contains(&x) => {}
        "xlsm" | "xlam" => return Err(unsafe_book_message().into()),
        "xls" | "xlsb" => {
            return Err(tr(
                "XLS und XLSB über Datei → Migrationsprüfung und Datenadapter laden oder als XLSX speichern.",
                "Use File → Migration check and data adapters for XLS and XLSB, or save as XLSX.",
            )
            .into())
        }
        _ => {
            return Err(tr(
                "Bitte CSV, TSV, TXT, JSON, JSONL, XML, XLSX, ODS oder ZIP wählen.",
                "Select a CSV, TSV, TXT, JSON, JSONL, XML, XLSX, ODS or ZIP file.",
            )
            .into())
        }
    }
    let file = File::open(path).map_err(|e| {
        if crate::locale::english() {
            format!("Could not open the file. {e}")
        } else {
            format!("Datei konnte nicht geöffnet werden. {e}")
        }
    })?;
    let limit = match ext.as_str() {
        "csv" | "tsv" | "txt" => 1024,
        "json" | "ndjson" | "jsonl" => 256,
        _ => 128,
    };
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > (limit * MIB) as u64 {
        return Err(format!("{} ({limit} MiB)", too_large_message()));
    }
    if matches!(ext.as_str(), "csv" | "tsv" | "txt") && metadata.len() > 4 * MIB as u64 {
        return Ok(vec![stream_csv(name, file, ext == "tsv")?]);
    }
    let mut bytes = Vec::new();
    file.take((limit * MIB + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| {
            if crate::locale::english() {
                format!("Could not read the file. {e}")
            } else {
                format!("Datei konnte nicht gelesen werden. {e}")
            }
        })?;
    if bytes.len() > limit * MIB {
        return Err(if crate::locale::english() {
            format!("The file exceeds the {limit} MiB limit.")
        } else {
            format!("Die Datei überschreitet die Grenze von {limit} MiB.")
        });
    }
    from_bytes(name, &ext, bytes)
}

fn from_bytes(name: &str, ext: &str, bytes: Vec<u8>) -> Res<Vec<Table>> {
    if ext == "zip" {
        return sources::bundle(&bytes);
    }
    if ext == "xml" {
        return Ok(vec![sources::xml_table(name, &bytes)?]);
    }
    if ext == "ods" {
        return sources::ods(&bytes);
    }
    if ext == "xlsx" {
        return workbook(&bytes);
    }
    let text = decode(bytes)?;
    let table = match ext {
        "jsonl" | "ndjson" => sources::json_lines(name, &text)?,
        "json" => json_table(name, text.trim_start_matches('\u{feff}'))?,
        "tsv" => delimited(name, &text, Some('\t'))?,
        _ => parse(name, &text)?,
    };
    Ok(vec![table])
}

fn decode(bytes: Vec<u8>) -> Res<String> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let little = bytes[0] == 0xff;
        if !bytes.len().is_multiple_of(2) {
            return Err(tr("Unvollständige UTF-16-Datei.", "Incomplete UTF-16 file.").into());
        }
        let words = bytes[2..].as_chunks::<2>().0.iter().map(|p| {
            if little {
                u16::from_le_bytes([p[0], p[1]])
            } else {
                u16::from_be_bytes([p[0], p[1]])
            }
        });
        return char::decode_utf16(words)
            .collect::<Result<_, _>>()
            .map_err(|_| tr("Ungültige UTF-16-Datei.", "Invalid UTF-16 file.").into());
    }
    match String::from_utf8(bytes) {
        Ok(s) => Ok(s),
        Err(e) if e.as_bytes().starts_with(b"\xef\xbb\xbf") => {
            Err(tr("Fehlerhafte UTF-8-Datei.", "Invalid UTF-8 file.").into())
        }
        Err(e) => Ok(windows_text(e.as_bytes())),
    }
}

fn windows_text(bytes: &[u8]) -> String {
    // Older German CSV exports often use Windows-1252 instead of UTF-8.
    const C1: [char; 32] = [
        '€', '�', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '�', 'Ž', '�', '�', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '�', 'ž', 'Ÿ',
    ];
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9f => C1[(b - 0x80) as usize],
            _ => b as char,
        })
        .collect()
}

/// A rectangular, bounded table. Missing values are padded only after validating the final width.
#[derive(Default)]
struct Grid {
    rows: Vec<Vec<String>>,
    width: usize,
}

impl Grid {
    fn push(&mut self, row: Vec<String>) -> Res<()> {
        if row.iter().all(|v| v.trim().is_empty()) {
            return Ok(());
        }
        self.push_record(row)
    }

    fn push_record(&mut self, row: Vec<String>) -> Res<()> {
        if self.rows.len().is_multiple_of(8192) {
            worker::advance(self.rows.len())?;
        }
        self.width = self.width.max(row.len());
        if self.width > MAX_COLS
            || self.rows.len() > MAX_ROWS
            || self.rows.len() * self.width > MAX_CELLS
        {
            return Err(limit_message().into());
        }
        self.rows.push(row);
        Ok(())
    }

    fn finish(mut self, name: &str) -> Res<Table> {
        if self.rows.is_empty() {
            return Err(empty_message().into());
        }
        let mut columns = self.rows.remove(0);
        columns.resize(self.width, String::new());
        let mut used = HashSet::new();
        for (i, col) in columns.iter_mut().enumerate() {
            if col.len() > 4096 {
                return Err(tr(
                    "Ein Spaltenname ist zu lang. Bitte die Kopfzeile prüfen.",
                    "A column name is too long. Check the header row.",
                )
                .into());
            }
            let base = if col.trim().is_empty() {
                format!("Spalte {}", i + 1)
            } else {
                col.trim().to_owned()
            };
            col.clone_from(&base);
            let mut suffix = 2;
            while !used.insert(col.to_lowercase()) {
                *col = format!("{base} ({suffix})");
                suffix += 1;
            }
        }
        for (i, row) in self.rows.iter_mut().enumerate() {
            if i.is_multiple_of(8192) {
                worker::check()?;
            }
            row.resize_with(self.width, String::new);
        }
        let name = if name.trim().is_empty() {
            "Tabelle"
        } else {
            name.trim()
        };
        Ok(Table {
            name: name.into(),
            columns,
            rows: self.rows,
        })
    }
}

/// Keep a one-column header intact even when subsequent values contain decimal
/// commas. If the header contains multiple possible delimiters, favor the one
/// producing a consistent field count across the following records.
fn detect(text: &str) -> char {
    let symbols = ['\t', ';', '|', ','];
    let mut header = [0usize; 4];
    let mut scores = [0usize; 4];
    let mut counts = [0usize; 4];
    let (mut quoted, mut rows, mut content) = (false, 0, false);
    let mut field_start = true;
    let mut chars = text.chars().chain(['\n']).peekable();
    while let Some(c) = chars.next() {
        // An inch mark in the middle of unquoted text is literal. Only an
        // opening field quote can hide subsequent separators and line breaks.
        if quoted {
            if c == '"' && chars.next_if_eq(&'"').is_none() {
                quoted = false;
            } else {
                content |= !c.is_whitespace();
            }
        } else if c == '"' && field_start {
            quoted = true;
            field_start = false;
        } else if matches!(c, '\n' | '\r') {
            if content {
                if rows == 0 {
                    header = counts;
                    if header.iter().filter(|n| **n > 0).count() <= 1 {
                        break;
                    }
                } else {
                    for i in 0..4 {
                        scores[i] += usize::from(counts[i] == header[i]);
                    }
                }
                rows += 1;
                if rows == 13 {
                    break;
                }
            }
            counts = [0; 4];
            content = false;
            field_start = true;
        } else {
            if let Some(i) = symbols.iter().position(|&s| s == c) {
                counts[i] += 1;
                field_start = true;
            } else if c != ' ' {
                content |= !c.is_whitespace();
                field_start = false;
            }
        }
    }
    (0..4)
        .filter(|&i| header[i] > 0)
        .max_by_key(|&i| (scores[i], header[i], usize::MAX - i))
        .map_or('\0', |i| symbols[i])
}

pub fn parse(name: &str, text: &str) -> Res<Table> {
    delimited(name, text, None)
}

fn delimited(name: &str, text: &str, force: Option<char>) -> Res<Table> {
    if text.len() > MAX_INPUT {
        return Err(too_large_message().into());
    }
    let (sep, text) = preamble(text, force);
    let mut parser = Delimited::new(sep);
    parser.feed(text)?;
    parser.finish(name)
}

fn preamble(text: &str, force: Option<char>) -> (char, &str) {
    let mut text = text.trim_start_matches(['\u{feff}', '\r', '\n']);
    while let Some((line, rest)) = text.split_once(['\r', '\n']) {
        if !line.trim().is_empty() {
            break;
        }
        text = rest.trim_start_matches(['\r', '\n']);
    }
    let mut delimiter = force;
    if let Some((marker, tail)) = text.split_once(['\r', '\n']) {
        let marker = marker.trim_matches('"');
        if marker.len() == 5
            && marker
                .get(..4)
                .is_some_and(|s| s.eq_ignore_ascii_case("sep="))
            && marker.ends_with([';', ',', '|', '\t'])
        {
            delimiter = marker.chars().last();
            text = tail.trim_start_matches(['\r', '\n']);
        }
    }
    let sep = delimiter.unwrap_or_else(|| detect(text));
    (sep, text)
}

struct Delimited {
    grid: Grid,
    sep: char,
    row: Vec<String>,
    cell: String,
    line: usize,
    quoted: bool,
    explicit_value: bool,
    closed: bool,
    adjacent: bool,
    cr: bool,
}
impl Delimited {
    fn new(sep: char) -> Self {
        Self {
            grid: Grid::default(),
            sep,
            row: Vec::new(),
            cell: String::new(),
            line: 1,
            quoted: false,
            explicit_value: false,
            closed: false,
            adjacent: false,
            cr: false,
        }
    }
    fn feed(&mut self, text: &str) -> Res<()> {
        if text.contains('\0') {
            return Err(tr(
                "Bitte eine Textdatei mit gültiger Zeichenkodierung wählen.",
                "Choose a text file with a valid encoding.",
            )
            .into());
        }
        for c in text.chars() {
            if mem::take(&mut self.cr) && c == '\n' {
                continue;
            }
            if self.cell.len() > MIB {
                return Err(format!(
                    "{} {} · {}",
                    tr("Zeile", "Row"),
                    self.line,
                    tr("Feld größer als 1 MiB.", "Field larger than 1 MiB.")
                ));
            }
            if self.quoted {
                if c == '"' {
                    self.quoted = false;
                    self.closed = true;
                    self.adjacent = true;
                } else {
                    self.cell.push(c);
                }
            } else if c == self.sep || c == '\n' || c == '\r' {
                if self.row.len() == MAX_COLS {
                    return Err(limit_message().into());
                }
                if self.row.is_empty() && self.row.capacity() == 0 && self.grid.width > 0 {
                    self.row.reserve_exact(self.grid.width);
                }
                self.row.push(mem::take(&mut self.cell));
                self.closed = false;
                if c != self.sep {
                    self.cr = c == '\r';
                    // Explicit quoted cells (including "" in our CSV export)
                    // represent a record. Plain blank lines are still ignored.
                    let row = mem::take(&mut self.row);
                    if mem::take(&mut self.explicit_value) && !self.grid.rows.is_empty() {
                        self.grid.push_record(row)?;
                    } else {
                        self.grid.push(row)?;
                    }
                    self.line += 1;
                }
            } else if self.closed {
                if c == '"' && self.adjacent {
                    self.quoted = true;
                    self.closed = false;
                    self.cell.push('"');
                } else if !c.is_whitespace() {
                    let line = self.line;
                    return Err(if crate::locale::english() {
                        format!(
                            "Unexpected character after the closing quotation mark in row {line}."
                        )
                    } else {
                        format!("Unerwartetes Zeichen nach dem Anführungszeichen in Zeile {line}.")
                    });
                }
                self.adjacent = false;
            } else if c == '"' && self.cell.bytes().all(|b| matches!(b, b' ' | b'\t')) {
                // Some CSV writers add padding after delimiters. Preserve
                // whitespace in ordinary cells and inside the quoted value.
                self.cell.clear();
                self.explicit_value = true;
                self.quoted = true;
            } else {
                self.cell.push(c);
            }
        }
        Ok(())
    }
    fn finish(mut self, name: &str) -> Res<Table> {
        if self.quoted {
            let line = self.line;
            return Err(if crate::locale::english() {
                format!("Unclosed quotation mark in row {line}.")
            } else {
                format!("Nicht geschlossenes Anführungszeichen in Zeile {line}.")
            });
        }
        self.feed("\n")?;
        self.grid.finish(name)
    }
}

// One encoding per file, including Win-1252 exports with an ASCII-only prefix.
// Split blocks only on valid UTF-8 boundaries. The tokenizer carries incomplete
// fields, quoted newlines, double quotes and CRLF across arbitrary block edges.
fn stream_csv(name: &str, mut file: File, tsv: bool) -> Res<Table> {
    use std::io::Seek;
    let err = |e: io::Error| e.to_string();
    let force = tsv.then_some('\t');
    let mut buf = vec![0u8; MIB + 4];
    let mut utf8 = true;
    let mut bom = false;
    let mut carry = 0;
    let mut bytes = 0;
    loop {
        worker::check()?;
        let n = file.read(&mut buf[carry..]).map_err(err)?;
        if n == 0 {
            if carry > 0 {
                utf8 = false;
            }
            break;
        }
        if bytes == 0 {
            if buf[..n].starts_with(&[0xff, 0xfe]) || buf[..n].starts_with(&[0xfe, 0xff]) {
                file.rewind().map_err(err)?;
                let mut raw = Vec::new();
                file.take((MAX_INPUT + 1) as u64)
                    .read_to_end(&mut raw)
                    .map_err(err)?;
                if raw.len() > MAX_INPUT {
                    return Err(too_large_message().into());
                }
                return delimited(name, &decode(raw)?, force);
            }
            bom = buf[..n].starts_with(b"\xef\xbb\xbf");
        }
        bytes += n;
        if bytes > MAX_INPUT {
            return Err(too_large_message().into());
        }
        let end = carry + n;
        match std::str::from_utf8(&buf[..end]) {
            Ok(_) => carry = 0,
            Err(e) if e.error_len().is_none() => {
                carry = end - e.valid_up_to();
                buf.copy_within(e.valid_up_to()..end, 0);
            }
            Err(_) => {
                utf8 = false;
                break;
            }
        }
    }
    let invalid = || tr("Fehlerhafte UTF-8-Datei.", "Invalid UTF-8 file.");
    if bom && !utf8 {
        return Err(invalid().into());
    }
    file.rewind().map_err(err)?;
    let mut parser: Option<Delimited> = None;
    bytes = 0;
    carry = 0;
    loop {
        worker::check()?;
        let n = file.read(&mut buf[carry..]).map_err(err)?;
        if n == 0 {
            if carry > 0 {
                return Err(invalid().into());
            }
            break;
        }
        bytes += n;
        if bytes > MAX_INPUT {
            return Err(too_large_message().into());
        }
        let end = carry + n;
        let decoded;
        let text = if utf8 {
            match std::str::from_utf8(&buf[..end]) {
                Ok(s) => s,
                Err(e) if e.error_len().is_none() => {
                    std::str::from_utf8(&buf[..e.valid_up_to()]).map_err(|_| invalid())?
                }
                Err(_) => return Err(invalid().into()),
            }
        } else {
            decoded = windows_text(&buf[..end]);
            &decoded
        };
        carry = if utf8 { end - text.len() } else { 0 };
        if let Some(p) = parser.as_mut() {
            p.feed(text)?;
        } else {
            let (sep, text) = preamble(text, force);
            if !text.trim().is_empty() {
                let mut p = Delimited::new(sep);
                p.feed(text)?;
                parser = Some(p);
            }
        }
        if carry > 0 {
            buf.copy_within(end - carry..end, 0);
        }
    }
    parser.ok_or(empty_message())?.finish(name)
}

// Read one object at a time. Numeric cells remain the exact source spelling,
// including very long IDs. Deserializing through Value loses both precision
// and earlier occurrences of duplicate keys.
struct JsonRecord(HashMap<String, String>);

fn json_expected() -> &'static str {
    tr(
        "JSON benötigt eine Liste aus Objekten. Verschachtelte Feldnamen müssen eindeutig bleiben.",
        "JSON must contain an array of objects. Nested paths must be unique.",
    )
}

impl<'de> Deserialize<'de> for JsonRecord {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        de.deserialize_map(Fields(0))
    }
}
struct Fields(usize);
impl<'de> Visitor<'de> for Fields {
    type Value = JsonRecord;
    fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        out.write_str(json_expected())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<JsonRecord, A::Error> {
        let mut row = HashMap::new();
        let mut names = HashSet::new();
        let duplicate = || {
            A::Error::custom(tr(
                "Doppelter Feldname im selben JSON-Objekt.",
                "Duplicate field name within one JSON object.",
            ))
        };
        while let Some(key) = map.next_key::<String>()? {
            if key.len() > 4096 || row.len() >= MAX_COLS || names.len() >= MAX_COLS {
                return Err(A::Error::custom(limit_message()));
            }
            if !names.insert(key.clone()) {
                return Err(duplicate());
            }
            if key.contains('\0') {
                return Err(A::Error::custom(json_expected()));
            }
            let raw = map.next_value::<&RawValue>()?.get();
            let value = match raw.as_bytes().first() {
                Some(b'"') => serde_json::from_str::<String>(raw).map_err(A::Error::custom)?,
                Some(b'n') => String::new(),
                Some(b'{') => {
                    if self.0 >= 16 {
                        return Err(A::Error::custom(limit_message()));
                    }
                    let mut de = serde_json::Deserializer::from_str(raw);
                    let nested = serde::Deserializer::deserialize_map(&mut de, Fields(self.0 + 1))
                        .map_err(A::Error::custom)?;
                    if nested.0.is_empty() {
                        return Err(A::Error::custom(json_expected()));
                    }
                    for (field, val) in nested.0 {
                        let path = format!("{key}.{field}");
                        if path.len() > 4096 || row.len() >= MAX_COLS {
                            return Err(A::Error::custom(limit_message()));
                        }
                        if row.insert(path, val).is_some() {
                            return Err(duplicate());
                        }
                    }
                    continue;
                }
                // Arrays stay lossless; Json.Document can expand the selected column.
                _ => raw.to_owned(),
            };
            if value.contains('\0') {
                return Err(A::Error::custom(tr(
                    "Nullzeichen in JSON-Feldern werden nicht unterstützt.",
                    "NUL characters are not supported in JSON fields.",
                )));
            }
            if row.insert(key, value).is_some() {
                return Err(duplicate());
            }
        }
        Ok(JsonRecord(row))
    }
}
struct JsonTable;
impl<'de> Visitor<'de> for JsonTable {
    type Value = Grid;
    fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        out.write_str(json_expected())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Grid, A::Error> {
        let mut records = sources::Records::default();
        while let Some(JsonRecord(row)) = sequence.next_element()? {
            records.push(row).map_err(A::Error::custom)?;
        }
        records.grid().map_err(A::Error::custom)
    }
}

fn json_table(name: &str, text: &str) -> Res<Table> {
    let mut de = serde_json::Deserializer::from_str(text);
    let parsed = serde::Deserializer::deserialize_seq(&mut de, JsonTable)
        .and_then(|grid| de.end().map(|()| grid));
    let grid = parsed.map_err(|e| {
        let mut msg = if crate::locale::english() {
            format!("Invalid JSON in line {}, column {}.", e.line(), e.column())
        } else {
            format!(
                "Ungültiges JSON in Zeile {}, Spalte {}.",
                e.line(),
                e.column()
            )
        };
        if e.is_data() {
            // Display known explanations without echoing user data in errors.
            let details = e.to_string();
            let reason = [
                limit_message(),
                empty_message(),
                tr(
                    "Doppelter Feldname im selben JSON-Objekt.",
                    "Duplicate field name within one JSON object.",
                ),
                tr(
                    "Nullzeichen in JSON-Feldern werden nicht unterstützt.",
                    "NUL characters are not supported in JSON fields.",
                ),
            ]
            .into_iter()
            .find(|s| details.starts_with(s))
            .unwrap_or_else(json_expected);
            msg.push(' ');
            msg.push_str(reason);
        }
        msg
    })?;
    grid.finish(name)
}

fn protect(s: &str) -> bool {
    let trimmed =
        s.trim_start_matches(|c: char| c.is_whitespace() || c.is_control() || c == '\u{feff}');
    let numeric = trimmed.starts_with(['+', '-'])
        && trimmed
            .chars()
            .all(|c| c.is_ascii_digit() || "+-.,eE".contains(c))
        && trimmed
            .replace(',', ".")
            .parse::<f64>()
            .is_ok_and(f64::is_finite);
    !numeric && trimmed.starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
}

fn write_csv(mut stream: impl Write, table: &Table) -> io::Result<()> {
    stream.write_all(b"\xef\xbb\xbf")?;
    for row in std::iter::once(&table.columns).chain(&table.rows) {
        for (i, field) in row.iter().enumerate() {
            if i > 0 {
                stream.write_all(b";")?;
            }
            stream.write_all(b"\"")?;
            if protect(field) {
                stream.write_all(b"'")?;
            }
            stream.write_all(field.replace('"', "\"\"").as_bytes())?;
            stream.write_all(b"\"")?;
        }
        stream.write_all(b"\r\n")?;
    }
    stream.flush()
}

pub fn export_csv(table: &Table, path: &Path) -> Res<()> {
    local_path(path)?;
    let tmp = path.with_file_name(format!(".insightcraft-{}-export.tmp", std::process::id()));
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(|e| {
            if crate::locale::english() {
                format!("Could not create the export file. {e}")
            } else {
                format!("Exportdatei konnte nicht angelegt werden. {e}")
            }
        })?;
    let result = (|| {
        let mut output = BufWriter::new(file);
        write_csv(&mut output, table)?;
        output.get_ref().sync_all()?;
        drop(output);
        fs::rename(&tmp, path)
    })();
    result.map_err(|e| {
        let _ = fs::remove_file(tmp);
        if crate::locale::english() {
            format!("Export failed. Close the destination file and check the folder. {e}")
        } else {
            format!(
            "Export fehlgeschlagen. Bitte die Zieldatei schließen und den Speicherort prüfen. {e}"
        )
        }
    })
}

// Read only the ZIP records required by Open XML. Never unpack names to the filesystem.
fn word(bytes: &[u8], offset: usize) -> Res<usize> {
    let v = bytes.get(offset..offset + 2).ok_or(bad_xlsx_message())?;
    Ok(u16::from_le_bytes([v[0], v[1]]) as usize)
}

fn dword(bytes: &[u8], offset: usize) -> Res<usize> {
    let v = bytes.get(offset..offset + 4).ok_or(bad_xlsx_message())?;
    Ok(u32::from_le_bytes([v[0], v[1], v[2], v[3]]) as usize)
}

struct Archive<'a> {
    bytes: &'a [u8],
    parts: HashMap<&'a str, usize>,
    budget: usize,
}

impl<'a> Archive<'a> {
    fn open(bytes: &'a [u8]) -> Res<Self> {
        let start = bytes.len().saturating_sub(65535 + 22);
        let end = bytes[start..]
            .windows(4)
            .rposition(|v| v == b"PK\x05\x06")
            .ok_or(bad_xlsx_message())?
            + start;
        if dword(bytes, end + 4)? != 0 || bytes.len() != end + 22 + word(bytes, end + 20)? {
            return Err(bad_xlsx_message().into());
        }
        let count = word(bytes, end + 10)?;
        if count > 8192 {
            return Err(too_large_message().into());
        }
        let mut pos = dword(bytes, end + 16)?;
        let mut parts = HashMap::new();
        for _ in 0..count {
            if dword(bytes, pos)? != 0x02014b50 || word(bytes, pos + 8)? & 1 != 0 {
                return Err(bad_xlsx_message().into());
            }
            let length = word(bytes, pos + 28)?;
            if length > 1024 {
                return Err(bad_xlsx_message().into());
            }
            let part = bytes
                .get(pos + 46..pos + 46 + length)
                .ok_or(bad_xlsx_message())?;
            let name = std::str::from_utf8(part).map_err(|_| bad_xlsx_message())?;
            let lower = name.to_ascii_lowercase();
            if lower.contains("vbaproject")
                || lower.starts_with("xl/externallinks/")
                || lower == "xl/connections.xml"
            {
                return Err(unsafe_book_message().into());
            }
            if parts.insert(name, pos).is_some() {
                return Err(bad_xlsx_message().into());
            }
            pos += 46 + length + word(bytes, pos + 30)? + word(bytes, pos + 32)?;
        }
        Ok(Self {
            bytes,
            parts,
            budget: 128 * MIB,
        })
    }

    fn read_part(&mut self, name: &str) -> Res<Vec<u8>> {
        let bytes = self.bytes;
        let &pos = self.parts.get(name).ok_or(bad_xlsx_message())?;
        let method = word(bytes, pos + 10)?;
        let length = dword(bytes, pos + 20)?;
        let decoded = dword(bytes, pos + 24)?;
        self.budget = self
            .budget
            .checked_sub(decoded)
            .ok_or(too_large_message())?;
        let header = dword(bytes, pos + 42)?;
        if dword(bytes, header)? != 0x04034b50 || word(bytes, header + 8)? != method {
            return Err(bad_xlsx_message().into());
        }
        let start = header + 30 + word(bytes, header + 26)? + word(bytes, header + 28)?;
        let raw = bytes.get(start..start + length).ok_or(bad_xlsx_message())?;
        let data = match method {
            0 if length == decoded => raw.to_vec(),
            8 => {
                let mut out = Vec::new();
                DeflateDecoder::new(raw)
                    .take((decoded + 1) as u64)
                    .read_to_end(&mut out)
                    .map_err(|_| bad_xlsx_message())?;
                out
            }
            _ => return Err(bad_xlsx_message().into()),
        };
        let mut crc = Crc::new();
        crc.update(&data);
        if data.len() != decoded || crc.sum() != dword(bytes, pos + 16)? as u32 {
            return Err(bad_xlsx_message().into());
        }
        Ok(data)
    }
}

fn events(data: &[u8], mut visit: impl FnMut(XmlEvent) -> Res<()>) -> Res<()> {
    if data.windows(9).any(|s| s == b"<!DOCTYPE") || data.contains(&0) {
        return Err(bad_xlsx_message().into());
    }
    let config = ParserConfig::new()
        .whitespace_to_characters(true)
        .cdata_to_characters(true)
        .allow_multiple_root_elements(false)
        .max_data_length(MIB)
        .max_attribute_length(64 * 1024)
        .max_name_length(512)
        .max_attributes(128)
        .max_entity_expansion_depth(1);
    let mut depth = 0;
    for event in config.create_reader(data) {
        let event = event.map_err(|_| bad_xlsx_message())?;
        match event {
            XmlEvent::StartElement { .. } => depth += 1,
            XmlEvent::EndElement { .. } => depth -= 1,
            _ => {}
        }
        if depth > 64 {
            return Err(bad_xlsx_message().into());
        }
        visit(event)?;
    }
    Ok(())
}

fn attr<'a>(attrs: &'a [OwnedAttribute], key: &str) -> &'a str {
    attrs
        .iter()
        .find(|a| a.name.local_name == key)
        .map(|a| a.value.as_str())
        .unwrap_or_default()
}

// SpreadsheetML serializes literal _xNNNN_ fragments by escaping the
// underscore. Decode once, after concatenating the rich-text runs. A second
// pass would turn escaped text (e.g. the code "_x0041_") into other data.
fn spreadsheet_text(input: String) -> Res<String> {
    if !input.contains("_x") {
        return Ok(input);
    }
    let mut buffer = Vec::with_capacity(input.len());
    let mut rest = input.as_str();
    while let Some((prefix, tail)) = rest.split_once("_x") {
        buffer.extend(prefix.encode_utf16());
        if let Some(hex) = tail.get(..4).filter(|s| {
            s.bytes().all(|b| b.is_ascii_hexdigit()) && tail.as_bytes().get(4) == Some(&b'_')
        }) {
            let code = u16::from_str_radix(hex, 16).map_err(|_| bad_xlsx_message())?;
            if code == 0 {
                return Err(bad_xlsx_message().into());
            }
            buffer.push(code);
            rest = &tail[5..];
        } else {
            buffer.extend("_x".encode_utf16());
            rest = tail;
        }
    }
    buffer.extend(rest.encode_utf16());
    String::from_utf16(&buffer).map_err(|_| bad_xlsx_message().into())
}

fn shared_strings(data: &[u8]) -> Res<Vec<String>> {
    let mut values = Vec::new();
    let mut value = String::new();
    let (mut text, mut phonetic) = (false, false);
    events(data, |event| {
        match event {
            XmlEvent::StartElement { name, .. } => match name.local_name.as_str() {
                "si" => value.clear(),
                "rPh" => phonetic = true,
                "t" => text = !phonetic,
                _ => {}
            },
            XmlEvent::Characters(s) if text => {
                value.push_str(&s);
                if value.len() > MIB {
                    return Err(too_large_message().into());
                }
            }
            XmlEvent::EndElement { name } => match name.local_name.as_str() {
                "si" => {
                    if values.len() >= MAX_BOOK_CELLS {
                        return Err(too_large_message().into());
                    }
                    values.push(spreadsheet_text(mem::take(&mut value))?);
                }
                "rPh" => phonetic = false,
                "t" => text = false,
                _ => {}
            },
            _ => {}
        }
        Ok(())
    })?;
    Ok(values)
}

#[derive(Clone, Copy, Default)]
enum Format {
    Date,
    Time,
    DateTime,
    Duration,
    #[default]
    Number,
}

fn custom_format(code: &str) -> Format {
    let mut literal = false;
    let mut bracket = false;
    let mut date = false;
    let mut time = false;
    let mut month = false;
    let mut duration = false;
    let mut it = code.chars();
    while let Some(c) = it.next() {
        match c.to_ascii_lowercase() {
            '"' => literal = !literal,
            _ if literal => {}
            '[' => {
                bracket = true;
                let spec = it.as_str().split(']').next().unwrap_or_default();
                if matches!(spec.len(), 1 | 2)
                    && matches!(
                        spec.to_ascii_lowercase().as_str(),
                        "h" | "hh" | "m" | "mm" | "s" | "ss"
                    )
                {
                    duration = true;
                }
            }
            ']' => bracket = false,
            _ if bracket => {}
            '\\' | '_' | '*' => {
                it.next();
            }
            ';' => break,
            'd' | 'y' => date = true,
            'm' => month = true,
            's' | 'h' => time = true,
            _ => {}
        }
    }
    if duration {
        return Format::Duration;
    }
    match (date || month && !time, time) {
        (true, true) => Format::DateTime,
        (true, false) => Format::Date,
        (false, true) => Format::Time,
        _ => Format::Number,
    }
}

fn styles(data: &[u8]) -> Res<Vec<Format>> {
    let mut custom = HashMap::new();
    let mut formats = Vec::new();
    let mut cells = false;
    events(data, |event| {
        match event {
            XmlEvent::StartElement {
                name, attributes, ..
            } => match name.local_name.as_str() {
                "cellXfs" => cells = true,
                "numFmt" => {
                    if let Ok(id) = attr(&attributes, "numFmtId").parse::<u16>() {
                        custom.insert(id, custom_format(attr(&attributes, "formatCode")));
                    }
                }
                "xf" if cells => {
                    let id = attr(&attributes, "numFmtId")
                        .parse::<u16>()
                        .unwrap_or_default();
                    let format = match id {
                        14..=17 | 27..=36 | 50..=58 => Format::Date,
                        18..=21 | 45 | 47 => Format::Time,
                        22 => Format::DateTime,
                        46 => Format::Duration,
                        _ => custom.get(&id).copied().unwrap_or_default(),
                    };
                    formats.push(format);
                }
                _ => {}
            },
            XmlEvent::EndElement { name } if name.local_name == "cellXfs" => cells = false,
            _ => {}
        }
        Ok(())
    })?;
    Ok(formats)
}

/// Use 400-year Gregorian cycles starting March 1 to keep February at each year's end.
fn date_text(value: &str, format: Format, epoch_1904: bool) -> Option<String> {
    if matches!(format, Format::Number) {
        return None;
    }
    let number: f64 = value.parse().ok()?;
    if !(0.0..2_958_466.0).contains(&number) {
        return None;
    }
    let day = number.trunc() as i64;
    let millis = (number.fract() * 86_400_000.0).round() as i64;
    let seconds = millis / 1000;
    let hours = if matches!(format, Format::Duration) {
        day * 24 + seconds / 3600
    } else {
        seconds / 3600 % 24
    };
    let mut time = format!("{hours:02}:{:02}:{:02}", seconds / 60 % 60, seconds % 60);
    if millis % 1000 != 0 {
        time.push_str(&format!(".{:03}", millis % 1000));
    }
    if matches!(format, Format::Time | Format::Duration) {
        return Some(time);
    }
    // A date-only cell always displays the integer day. Rounding the clock
    // should not move e.g. 23:59:59.914 to the next date.
    let serial = day + i64::from(matches!(format, Format::DateTime) && seconds >= 86400);
    if serial > if epoch_1904 { 2_957_003 } else { 2_958_465 } {
        return None;
    }
    let date = if !epoch_1904 && serial == 60 {
        // Compatibility with Excel's fictitious leap day.
        "1900-02-29".to_string()
    } else {
        let days = serial
            - if epoch_1904 {
                24107
            } else if serial < 60 {
                25568
            } else {
                25569
            };
        let shifted = days + 719468;
        let cycles = shifted / 146097;
        let span = shifted % 146097;
        let y = (span - span / 1460 + span / 36524 - span / 146096) / 365;
        let doy = span - (365 * y + y / 4 - y / 100);
        let m = (5 * doy + 2) / 153;
        let day = doy - (153 * m + 2) / 5 + 1;
        let month = if m < 10 { m + 3 } else { m - 9 };
        let year = cycles * 400 + y + i64::from(month < 3);
        format!("{year:04}-{month:02}-{day:02}")
    };
    Some(if matches!(format, Format::DateTime) {
        format!("{date} {time}")
    } else {
        date
    })
}

fn column(reference: &str) -> Res<usize> {
    let mut n = 0usize;
    for b in reference.bytes().take_while(u8::is_ascii_alphabetic) {
        n = n * 26 + (b.to_ascii_uppercase() - b'A' + 1) as usize;
        if n > 16384 {
            return Err(bad_xlsx_message().into());
        }
    }
    n.checked_sub(1).ok_or_else(|| bad_xlsx_message().into())
}

#[derive(Default)]
struct Book {
    strings: Vec<String>,
    formats: Vec<Format>,
    epoch_1904: bool,
    text_bytes: usize,
    cells: usize,
}

impl Book {
    fn cell(&mut self, token: &str, style: usize, mut raw: String) -> Res<String> {
        match token {
            "s" => {
                let index: usize = raw.trim().parse().map_err(|_| bad_xlsx_message())?;
                raw = self.strings.get(index).ok_or(bad_xlsx_message())?.clone();
            }
            "inlineStr" | "str" => raw = spreadsheet_text(raw)?,
            "b" => {
                raw = match raw.trim() {
                    "1" | "true" => "WAHR".into(),
                    "0" | "false" => "FALSCH".into(),
                    _ => return Err(bad_xlsx_message().into()),
                }
            }
            "n" | "" => {
                if let Some(&fmt) = self.formats.get(style) {
                    if let Some(date) = date_text(&raw, fmt, self.epoch_1904) {
                        raw = date;
                    }
                }
            }
            _ => {}
        }
        self.text_bytes += raw.len();
        if self.text_bytes > MAX_INPUT || raw.len() > MIB {
            return Err(too_large_message().into());
        }
        Ok(raw)
    }

    fn sheet(&mut self, data: &[u8]) -> Res<Grid> {
        let mut grid = Grid::default();
        let mut row = Vec::new();
        let mut field = String::new();
        let mut token = String::new();
        let (mut in_cell, mut text, mut formula, mut phonetic) = (false, false, false, false);
        let mut cached = false;
        let (mut index, mut style) = (0, 0);
        events(data, |event| {
            match event {
                XmlEvent::StartElement {
                    name, attributes, ..
                } => match name.local_name.as_str() {
                    "row" => {
                        row.clear();
                        index = 0;
                    }
                    "c" => {
                        in_cell = true;
                        formula = false;
                        cached = false;
                        field.clear();
                        let r = attr(&attributes, "r");
                        if !r.is_empty() {
                            index = column(r)?;
                        }
                        token = attr(&attributes, "t").to_owned();
                        style = attr(&attributes, "s").parse().unwrap_or(0);
                    }
                    "rPh" => phonetic = true,
                    "f" if in_cell => formula = true,
                    "t" | "v" if in_cell && !phonetic => {
                        text = true;
                        cached |= name.local_name == "v";
                    }
                    _ => {}
                },
                XmlEvent::Characters(s) if text => {
                    field.push_str(&s);
                    if field.len() > MIB {
                        return Err(too_large_message().into());
                    }
                }
                XmlEvent::EndElement { name } => match name.local_name.as_str() {
                    "rPh" => phonetic = false,
                    "v" | "t" => text = false,
                    "c" => {
                        if formula && field.is_empty() && (token != "str" || !cached) {
                            return Err(tr("Es fehlen berechnete Formelwerte. Bitte die Arbeitsmappe in Excel neu berechnen und speichern.","Missing cached formula results. Recalculate and save the workbook in Excel.").into());
                        }
                        if !field.is_empty() {
                            if index >= MAX_COLS {
                                return Err(limit_message().into());
                            }
                            if row.len() <= index {
                                row.resize(index + 1, String::new());
                            }
                            if !row[index].is_empty() {
                                return Err(bad_xlsx_message().into());
                            }
                            row[index] = self.cell(&token, style, mem::take(&mut field))?;
                        }
                        index += 1;
                        in_cell = false;
                    }
                    "row" => grid.push(mem::take(&mut row))?,
                    _ => {}
                },
                _ => {}
            }
            Ok(())
        })?;
        self.cells += grid.rows.len().saturating_sub(1) * grid.width;
        if self.cells > MAX_BOOK_CELLS {
            return Err(tr("Diese Arbeitsmappe enthält mehr als 60 Millionen Datenzellen in sichtbaren Blättern. Bitte teilen Sie die Mappe auf.","Visible worksheets contain more than 60 million data cells in total. Split the workbook.").into());
        }
        Ok(grid)
    }
}

fn workbook(bytes: &[u8]) -> Res<Vec<Table>> {
    let mut archive = Archive::open(bytes)?;
    let mut book = Book::default();
    let mut sheets = Vec::new();
    let mut links = HashMap::new();
    let mut relationship_ids = HashSet::new();
    let mut chart_sheets = HashSet::new();
    events(&archive.read_part("xl/workbook.xml")?, |e| {
        if let XmlEvent::StartElement {
            name, attributes, ..
        } = e
        {
            match name.local_name.as_str() {
                "workbookPr" => {
                    book.epoch_1904 = matches!(attr(&attributes, "date1904"), "1" | "true")
                }
                "sheet" if matches!(attr(&attributes, "state"), "" | "visible") => {
                    if sheets.len() >= 512 {
                        return Err(too_large_message().into());
                    }
                    sheets.push((
                        spreadsheet_text(attr(&attributes, "name").to_owned())?,
                        attr(&attributes, "id").to_owned(),
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    events(&archive.read_part("xl/_rels/workbook.xml.rels")?, |e| {
        if let XmlEvent::StartElement {
            name, attributes, ..
        } = e
        {
            if name.local_name == "Relationship" {
                let target = attr(&attributes, "Target");
                if attr(&attributes, "TargetMode").eq_ignore_ascii_case("external")
                    || target.contains("://")
                {
                    return Err(unsafe_book_message().into());
                }
                let kind = attr(&attributes, "Type");
                let id = attr(&attributes, "Id");
                if id.is_empty() || !relationship_ids.insert(id.to_owned()) {
                    return Err(bad_xlsx_message().into());
                }
                if kind.ends_with("/chartsheet") {
                    chart_sheets.insert(id.to_owned());
                } else if kind.ends_with("/worksheet") {
                    let path = if let Some(absolute) = target.strip_prefix('/') {
                        absolute.into()
                    } else {
                        format!("xl/{target}")
                    };
                    if !path.starts_with("xl/worksheets/")
                        || path.contains("..")
                        || path.contains('\\')
                    {
                        return Err(bad_xlsx_message().into());
                    }
                    links.insert(id.to_owned(), path);
                }
            }
        }
        Ok(())
    })?;
    if archive.parts.contains_key("xl/sharedStrings.xml") {
        book.strings = shared_strings(&archive.read_part("xl/sharedStrings.xml")?)?;
    }
    if archive.parts.contains_key("xl/styles.xml") {
        book.formats = styles(&archive.read_part("xl/styles.xml")?)?;
    }
    let mut tables = Vec::new();
    let mut names = HashSet::new();
    for (name, id) in sheets {
        if name.trim().is_empty() || !names.insert(name.trim().to_lowercase()) {
            return Err(bad_xlsx_message().into());
        }
        if chart_sheets.remove(&id) {
            continue;
        }
        // Never silently omit a visible worksheet or resolve its id twice.
        let link = links.remove(&id).ok_or(bad_xlsx_message())?;
        let grid = book.sheet(&archive.read_part(&link)?)?;
        if !grid.rows.is_empty() {
            tables.push(grid.finish(&name)?);
        }
    }
    if tables.is_empty() {
        return Err(tr(
            "Keine sichtbaren Tabellen mit Daten in der Arbeitsmappe.",
            "No visible worksheets with data in this workbook.",
        )
        .into());
    }
    Ok(tables)
}

#[cfg(test)]
#[path = "import_workflow_tests.rs"]
mod import_workflow_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::DeflateEncoder, Compression};

    #[test]
    fn regional_csv_and_pasted_spreadsheet() {
        let t = parse(
            "Bestand",
            "\u{feff}sep=;\r\nA;a;;B\r\n\"Zeile 1\r\n2; \"\"ok\"\"\";1,45;€\r\n",
        )
        .unwrap();
        assert_eq!(t.columns, ["A", "a (2)", "Spalte 3", "B"]);
        assert_eq!(t.rows[0], ["Zeile 1\r\n2; \"ok\"", "1,45", "€", ""]);
        let t = parse(" ", "Linke Seite\tRechte Seite\n1.000,25\tA;B").unwrap();
        assert_eq!(t.name, "Tabelle");
        assert_eq!(t.rows[0], ["1.000,25", "A;B"]);
        let t = parse("Nur Werte", "Menge\n1,25\n2,50\n").unwrap();
        assert_eq!(t.rows[1], ["2,50"]);
    }

    #[test]
    fn invalid_csv_does_not_produce_a_partial_table() {
        for s in ["", "\r\n", "a,b\n1,2\n3,\"4", "a,b\n\"a\"b,1", "a\0b"] {
            assert!(parse("", s).is_err());
        }
        assert!(parse("", &"a;".repeat(MAX_COLS)).is_err());
        assert!(parse("", &format!("A\n{}", "x".repeat(MIB + 1))).is_err());
    }

    #[test]
    fn encodings() {
        assert_eq!(
            decode(vec![0xff, 0xfe, 0x41, 0x00, 0xAC, 0x20]).unwrap(),
            "A€"
        );
        assert_eq!(decode(vec![0xfe, 0xff, 0x20, 0xAC]).unwrap(), "€");
        assert_eq!(decode(vec![0xe4, 0x80, 0xdf]).unwrap(), "ä€ß");
        assert!(decode(vec![0xff, 0xfe, 0x00]).is_err());
        assert!(decode(vec![0xef, 0xbb, 0xbf, 0xff]).is_err());
    }

    #[test]
    fn flat_json_handles_missing_keys_and_nulls() {
        let t = json_table("", r#"[{"b":2,"c":null},{"a":true,"c":"ü"},{}]"#).unwrap();
        assert_eq!(t.columns, ["a", "b", "c"]);
        assert_eq!(t.rows[0], ["", "2", ""]);
        assert_eq!(t.rows[1], ["true", "", "ü"]);
        assert_eq!(t.rows[2], ["", "", ""]);
        for invalid in [
            r#"[{"k":{}}]"#,
            "[]",
            "[1]",
            "{}",
            "[",
            r#"[{"x":{"b":1},"x.b":2}]"#,
        ] {
            assert!(json_table("", invalid).is_err());
        }
    }

    #[test]
    fn export_escapes_cells_and_protects_formula_prefixes() {
        let table = parse("", "=A;B\r\n\"a;\"\"b\"; -12,45\n\t=1;@Test\n+1+2;－3-5").unwrap();
        let mut bytes = Vec::new();
        write_csv(&mut bytes, &table).unwrap();
        assert!(bytes.starts_with(b"\xef\xbb\xbf"));
        let t = parse("", std::str::from_utf8(&bytes).unwrap()).unwrap();
        assert_eq!(t.columns, ["'=A", "B"]);
        assert_eq!(t.rows[0], ["a;\"b", " -12,45"]);
        assert_eq!(t.rows[1], ["'\t=1", "'@Test"]);
        assert_eq!(t.rows[2], ["'+1+2", "'－3-5"]);
        assert!(!protect("-1.23e-12"));
    }

    #[test]
    fn epoch_and_time_styles() {
        assert_eq!(date_text("0", Format::Date, true).unwrap(), "1904-01-01");
        assert_eq!(date_text("1", Format::Date, false).unwrap(), "1900-01-01");
        assert_eq!(date_text("61", Format::Date, false).unwrap(), "1900-03-01");
        assert_eq!(
            date_text("25569.5", custom_format("yyyy-mm-dd hh:mm"), false).unwrap(),
            "1970-01-01 12:00:00"
        );
        assert_eq!(date_text("0.75", Format::Time, false).unwrap(), "18:00:00");
        assert!(date_text("1.2", custom_format("0.00 \"days\""), false).is_none());
        assert!(date_text("NaN", Format::Date, true).is_none());
    }

    // Create a small, independent in-memory ZIP with a central directory and DEFLATE members.
    pub(super) fn zip(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut data = Vec::new();
        let mut directory = Vec::new();
        for &(name, xml) in parts {
            let mut crc = Crc::new();
            crc.update(xml.as_bytes());
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(xml.as_bytes()).unwrap();
            let payload = enc.finish().unwrap();
            let local = data.len() as u32;
            let mut common = Vec::from([20, 0, 0, 0, 8, 0, 0, 0, 0, 0]);
            common.extend(crc.sum().to_le_bytes());
            common.extend((payload.len() as u32).to_le_bytes());
            common.extend((xml.len() as u32).to_le_bytes());
            common.extend((name.len() as u16).to_le_bytes());
            common.extend([0, 0]);
            data.extend(b"PK\x03\x04");
            data.extend(&common);
            data.extend(name.as_bytes());
            data.extend(payload);
            directory.extend(b"PK\x01\x02\x14\x00");
            directory.extend(common);
            directory.extend([0; 10]);
            directory.extend(local.to_le_bytes());
            directory.extend(name.as_bytes());
        }
        let offset = data.len() as u32;
        let size = directory.len() as u32;
        data.extend(directory);
        data.extend(b"PK\x05\x06\0\0\0\0");
        for _ in 0..2 {
            data.extend((parts.len() as u16).to_le_bytes());
        }
        data.extend(size.to_le_bytes());
        data.extend(offset.to_le_bytes());
        data.extend([0, 0]);
        data
    }

    #[test]
    fn xlsx_multiple_sheets_shared_text_dates_sparse_columns_and_cached_formulas() {
        let data = zip(&[
            (
                "xl/workbook.xml",
                r#"<workbook xmlns:r="urn:rel"><sheets>
                <sheet name="Übersicht" r:id="main"/><sheet name="Plan" r:id="other"/>
                <sheet name="Archiv" state="hidden" r:id="secret"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships>
                <Relationship Id="other" Target="/xl/worksheets/2.xml" Type="a/worksheet"/>
                <Relationship Id="secret" Target="worksheets/3.xml" Type="a/worksheet"/>
                <Relationship Id="main" Target="worksheets/1.xml" Type="a/worksheet"/></Relationships>"#,
            ),
            (
                "xl/sharedStrings.xml",
                r#"<sst><si><r><t>Ort</t></r><r><t> &amp; Zeit</t></r></si></sst>"#,
            ),
            (
                "xl/styles.xml",
                r#"<styleSheet><cellXfs><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>"#,
            ),
            (
                "xl/worksheets/1.xml",
                r#"<worksheet><sheetData>
                <row><c r="A1" t="s"><v>0</v></c><c r="C1" t="inlineStr"><is><t>Ergebnis</t></is></c></row>
                <row><c s="1"><v>25569</v></c><c r="C2"><f>2+3</f><v>5</v></c></row>
                </sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/2.xml",
                r#"<worksheet><row><c t="str"><v>Offen</v></c></row><row><c t="b"><v>1</v></c></row></worksheet>"#,
            ),
        ]);
        let tables = workbook(&data).unwrap();
        assert_eq!(tables.len(), 2);
        assert_eq!(tables[0].name, "Übersicht");
        assert_eq!(tables[0].columns, ["Ort & Zeit", "Spalte 2", "Ergebnis"]);
        assert_eq!(tables[0].rows[0], ["1970-01-01", "", "5"]);
        assert_eq!(tables[1].name, "Plan");
        assert_eq!(tables[1].rows[0], ["WAHR"]);
    }

    #[test]
    fn xlsx_supports_multiple_sheets_with_a_separate_workbook_budget() {
        let xml = b"<worksheet><row><c><v>Name</v></c></row><row><c><v>1</v></c></row></worksheet>";
        let mut book = Book {
            cells: MAX_CELLS,
            ..Book::default()
        };
        assert!(book.sheet(xml).is_ok());
        assert_eq!(book.cells, MAX_CELLS + 1);
        book.cells = MAX_BOOK_CELLS;
        assert!(matches!(book.sheet(xml), Err(e) if e.contains("60 Millionen")));
    }

    #[test]
    fn reject_invalid_or_unsupported_inputs_without_io() {
        for name in [
            "xl/vbaProject.bin",
            "xl/externalLinks/1.xml",
            "xl/connections.xml",
        ] {
            assert!(matches!(workbook(&zip(&[(name,"")])), Err(e) if e == unsafe_book_message()));
        }
        let mut broken = zip(&[("a", "Broken")]);
        broken[31] ^= 0x10;
        assert!(Archive::open(&broken).unwrap().read_part("a").is_err());
        for len in 0..broken.len() {
            assert!(workbook(&broken[..len]).is_err());
        }
        assert!(shared_strings(b"<!DOCTYPE sst><sst/>").is_err());
        assert!(Book::default()
            .sheet(b"<row><c><f>2+2</f></c></row>")
            .is_err());
        assert!(Book::default()
            .sheet(br#"<row><c r="XFD1"><v>1</v></c></row>"#)
            .is_err());
        assert!(local_path(Path::new(r"\\server\share\file")).is_err());
        assert!(local_path(Path::new(r"C:\Ordner\file")).is_ok());
    }
}

#[cfg(test)]
#[path = "local_sources_tests.rs"]
mod local_sources_tests;
