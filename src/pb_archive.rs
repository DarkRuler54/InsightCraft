//! ZIP32 directory reader. Only named JSON metadata is decoded, never the
//! binary DataModel, data mashups, connection strings or custom visuals.
//! Legacy report layout examples: https://gist.github.com/Hugoberry/7c1d5ea7562064096e422aa5915c8e57
//! Enhanced report contract: https://learn.microsoft.com/power-bi/developer/projects/projects-report
use super::*;
use flate2::{read::DeflateDecoder, Crc};
use serde_json::json;
use std::{
    collections::BTreeMap,
    io::{Seek, SeekFrom},
};

fn damaged() -> &'static str {
    tr("Ungültiges, beschädigtes oder geschütztes Power-BI-Paket. Unterstützt werden ZIP32-Dateien ohne Kennwort.",
       "Invalid, damaged or protected Power BI package. An unencrypted ZIP32 container is required.")
}
fn part<const N: usize>(buf: &[u8], i: usize) -> Result<[u8; N]> {
    buf.get(i..i + N)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| damaged().into())
}
fn word(buf: &[u8], i: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(part(buf, i)?) as usize)
}
fn long(buf: &[u8], i: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(part(buf, i)?) as usize)
}

struct Entry {
    offset: usize,
    method: usize,
    flags: usize,
    size: usize,
    packed: usize,
    crc: u32,
    name: String,
}
struct Archive {
    file: fs::File,
    entries: BTreeMap<String, Entry>,
    central: usize,
    remaining: usize,
}
fn read(file: &mut fs::File, offset: usize, size: usize) -> Result<Vec<u8>> {
    let mut buffer = vec![0; size];
    file.seek(SeekFrom::Start(offset as u64))
        .and_then(|_| file.read_exact(&mut buffer))
        .map_err(|_| damaged())?;
    Ok(buffer)
}

impl Archive {
    fn open(path: &Path) -> Result<Self> {
        let mut file = fs::File::open(path).map_err(|_| damaged())?;
        let size = file.metadata().map_err(|_| damaged())?.len();
        if !(22..=u32::MAX as u64).contains(&size) {
            return Err(damaged().into());
        }
        let size = size as usize;
        let base = size.saturating_sub(65535 + 22);
        let tail = read(&mut file, base, size - base)?;
        let p = tail
            .windows(4)
            .rposition(|b| b == b"PK\x05\x06")
            .ok_or(damaged())?;
        let count = word(&tail, p + 10)?;
        let length = long(&tail, p + 12)?;
        let central = long(&tail, p + 16)?;
        if long(&tail, p + 4)? != 0
            || word(&tail, p + 8)? != count
            || p + 22 + word(&tail, p + 20)? != tail.len()
            || central + length != base + p
            || count > 8192
            || length > 8 << 20
        {
            return Err(damaged().into());
        }
        let index = read(&mut file, central, length)?;
        let mut pos = 0;
        let mut entries = BTreeMap::new();
        for _ in 0..count {
            let flags = word(&index, pos + 8)?;
            let n = word(&index, pos + 28)?;
            if long(&index, pos)? != 0x02014b50
                || flags & 0x41 != 0
                || word(&index, pos + 34)? != 0
                || n == 0
                || n > 2048
            {
                return Err(damaged().into());
            }
            let name = std::str::from_utf8(index.get(pos + 46..pos + 46 + n).ok_or(damaged())?)
                .map_err(|_| damaged())?;
            if !name
                .strip_suffix('/')
                .unwrap_or(name)
                .split('/')
                .all(normal)
            {
                return Err(damaged().into());
            }
            let entry = Entry {
                offset: long(&index, pos + 42)?,
                method: word(&index, pos + 10)?,
                flags,
                size: long(&index, pos + 24)?,
                packed: long(&index, pos + 20)?,
                crc: long(&index, pos + 16)? as u32,
                name: name.into(),
            };
            if entry.offset + 30 + entry.packed > central
                || entries.insert(name.to_ascii_lowercase(), entry).is_some()
            {
                return Err(damaged().into());
            }
            pos += 46 + n + word(&index, pos + 30)? + word(&index, pos + 32)?;
        }
        if pos != index.len() {
            return Err(damaged().into());
        }
        Ok(Self {
            file,
            entries,
            central,
            remaining: 64 << 20,
        })
    }

    fn json(&mut self, name: &str, max: usize) -> Result<Value> {
        let part = self.entries.get(name).ok_or(invalid())?;
        if part.size > max || part.size > self.remaining || part.packed > max + (1 << 20) {
            return Err(limit().into());
        }
        self.remaining -= part.size;
        let head = read(&mut self.file, part.offset, 30)?;
        let n = word(&head, 26)?;
        let start = part.offset + 30 + n + word(&head, 28)?;
        if long(&head, 0)? != 0x04034b50
            || part.flags != word(&head, 6)?
            || word(&head, 8)? != part.method
            || start + part.packed > self.central
            || n != part.name.len()
            || read(&mut self.file, part.offset + 30, n)? != part.name.as_bytes()
            || (part.flags & 8 == 0
                && (long(&head, 14)? != part.crc as usize
                    || long(&head, 18)? != part.packed
                    || long(&head, 22)? != part.size))
        {
            return Err(damaged().into());
        }
        let packed = read(&mut self.file, start, part.packed)?;
        let data = match part.method {
            0 if part.size == part.packed => packed,
            8 => {
                let mut out = Vec::new();
                let mut reader = DeflateDecoder::new(packed.as_slice());
                reader
                    .by_ref()
                    .take(part.size as u64 + 1)
                    .read_to_end(&mut out)
                    .map_err(|_| damaged())?;
                if reader.total_in() != part.packed as u64 {
                    return Err(damaged().into());
                }
                out
            }
            _ => return Err(damaged().into()),
        };
        let mut crc = Crc::new();
        crc.update(&data);
        if part.size != data.len() || part.crc != crc.sum() {
            return Err(damaged().into());
        }
        decode(&data)
    }
}

fn decode(data: &[u8]) -> Result<Value> {
    let be = data.starts_with(b"\xfe\xff") || data.first() == Some(&0);
    let parsed = if be || data.starts_with(b"\xff\xfe") || data.get(1) == Some(&0) {
        if !data.len().is_multiple_of(2) {
            return Err(damaged().into());
        }
        let chars = data.as_chunks::<2>().0.iter().map(|&pair| {
            if be {
                u16::from_be_bytes(pair)
            } else {
                u16::from_le_bytes(pair)
            }
        });
        let text = char::decode_utf16(chars)
            .collect::<std::result::Result<String, _>>()
            .map_err(|_| damaged())?;
        serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
    } else {
        serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data))
    }
    .map_err(|_| damaged())?;
    if !parsed.is_object() {
        return Err(damaged().into());
    }
    Ok(parsed)
}

pub(super) fn extract_json(path: &Path, thin: bool) -> Result<Value> {
    let mut zip = Archive::open(path)?;
    if thin {
        if zip.entries.contains_key("datamodel") || zip.entries.contains_key("datamodelschema") {
            return Err(invalid().into());
        }
        zip.json("connections", 65536)
    } else {
        zip.json("datamodelschema", 48 << 20)
    }
}
pub(super) fn load(path: &Path, layout: &mut Layout, book: &mut Book) -> Result<()> {
    let mut zip = Archive::open(path)?;
    layout.binary = zip.entries.contains_key("datamodel");
    if zip.entries.contains_key("datamodelschema") {
        let schema = zip.json("datamodelschema", 48 << 20)?;
        schema::from_json(&schema, book, layout)?;
    }
    if zip.entries.contains_key("report/definition/report.json") {
        return enhanced(&mut zip, layout, book);
    }
    if zip.entries.contains_key("report/layout") {
        return legacy(&zip.json("report/layout", 32 << 20)?, layout, book);
    }
    Err(invalid().into())
}

fn enhanced(zip: &mut Archive, layout: &mut Layout, book: &mut Book) -> Result<()> {
    zip.json("report/definition/report.json", 2 << 20)?;
    let prefix = "report/definition/pages/";
    let meta = format!("{prefix}pages.json");
    let order = if zip.entries.contains_key(&meta) {
        zip.json(&meta, 2 << 20)?
    } else {
        Value::Null
    };
    let order = order["pageOrder"].as_array();
    if order.is_some_and(|v| v.len() > 256) {
        return Err(limit().into());
    }
    let mut pages = BTreeMap::new();
    for path in zip.entries.keys() {
        let Some(tail) = path.strip_prefix(prefix) else {
            continue;
        };
        let tokens: Vec<_> = tail.split('/').collect();
        match tokens.as_slice() {
            [page, "page.json"] => {
                pages.entry(*page).or_insert(Vec::new());
            }
            [page, "visuals", _, "visual.json"] => {
                pages.entry(*page).or_default().push(path.clone());
            }
            _ => {}
        }
    }
    if pages.len() > 256 {
        return Err(limit().into());
    }
    let mut sorted = Vec::new();
    for (folder, visuals) in pages
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect::<Vec<_>>()
    {
        if visuals.len() > 512 {
            return Err(limit().into());
        }
        let page = zip.json(&format!("{prefix}{folder}/page.json"), 2 << 20)?;
        if page["isHidden"] == true || page["visibility"] == "HiddenInViewMode" {
            layout.hidden_pages += 1;
            continue;
        }
        let rank = order
            .and_then(|rows| rows.iter().position(|v| v == &page["name"]))
            .unwrap_or(usize::MAX);
        sorted.push((rank, page, visuals));
    }
    sorted.sort_by_key(|r| r.0);
    for (_, page, visuals) in sorted {
        let page = layout.page(book, &page, visuals, |_, name| zip.json(&name, 2 << 20))?;
        book.pages.push(page);
    }
    Ok(())
}

fn embedded(data: &Value) -> Result<Value> {
    match data {
        Value::String(s) if s.len() > 2 << 20 => Err(limit().into()),
        Value::String(s) if !s.trim().is_empty() => {
            serde_json::from_str(s).map_err(|_| damaged().into())
        }
        Value::Object(_) => Ok(data.clone()),
        _ => Ok(Value::Null),
    }
}

// Older PBIX stores the semantic query and the visual in separate stringified
// JSON objects. Match by queryRef/Name, then expand only the required fields.
fn query_field(q: &Value, reference: &str) -> Option<Value> {
    let select = q["Select"].as_array()?;
    if select.len() > 512 {
        return None;
    }
    let expr = select.iter().find(|field| field["Name"] == reference)?;
    let agg = expr.get("Aggregation");
    let field = agg.map_or(expr, |a| &a["Expression"]);
    let key = if field.get("Column").is_some() {
        "Column"
    } else {
        "Measure"
    };
    let field = &field[key];
    let property = label(&field["Property"])?;
    let source = &field["Expression"]["SourceRef"];
    let entity = label(&source["Entity"]).or_else(|| {
        let alias = label(&source["Source"])?;
        let from = q["From"].as_array()?;
        if from.len() > 256 {
            return None;
        }
        label(&from.iter().find(|data| data["Name"] == alias)?["Entity"])
    })?;
    let data = json!({(key):{"Expression":{"SourceRef":{"Entity":entity}},"Property":property}});
    Some(if let Some(agg) = agg {
        json!({"Aggregation":{"Function":agg["Function"].as_u64()?,"Expression":data}})
    } else {
        data
    })
}

fn container(data: &Value) -> Result<Value> {
    let mut config = embedded(&data["config"])?;
    let visual = &config["singleVisual"];
    if data["isHidden"] == true
        || config["isHidden"] == true
        || config.get("parentGroupName").is_some()
        || !visual.is_object()
        || visual_type(visual["visualType"].as_str().unwrap_or_default()).is_none()
    {
        return Ok(Value::Null);
    }
    let query = embedded(&data["query"])?;
    let command = &query["Commands"][0]["SemanticQueryDataShapeCommand"]["Query"];
    let prototype = &visual["prototypeQuery"];
    let mut state = json!({});
    if let Some(roles) = visual["projections"].as_object() {
        let mut count = 0;
        for (role, items) in roles {
            for item in items.as_array().into_iter().flatten() {
                count += 1;
                if count > 512 {
                    return Err(limit().into());
                }
                let f = label(&item["queryRef"]).and_then(|name| {
                    query_field(prototype, name).or_else(|| query_field(command, name))
                });
                if state.get(role).is_none() {
                    state[role] = json!({"projections":[]});
                }
                state[role]["projections"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"field":f}));
            }
        }
    }
    let mut pos = json!({});
    for key in ["x", "y", "z", "width", "height"] {
        pos[key] = data
            .get(key)
            .unwrap_or(&config["layouts"][0]["position"][key])
            .clone();
    }
    let visual = &mut config["singleVisual"];
    let ty = visual["visualType"].take();
    let title = visual["vcObjects"].take();
    let objects = visual["objects"].take();
    Ok(
        json!({"position":pos,"visual":{"visualType":ty,"visualContainerObjects":title,"objects":objects,"query":{"queryState":state}}}),
    )
}

pub(super) fn legacy(report: &Value, layout: &mut Layout, book: &mut Book) -> Result<()> {
    let pages = report["sections"].as_array().ok_or(invalid())?;
    if pages.is_empty() || pages.len() > 256 {
        return Err(invalid().into());
    }
    let mut pages: Vec<_> = pages.iter().collect();
    pages.sort_by_key(|p| p["ordinal"].as_u64().unwrap_or(u64::MAX));
    let mut total = 0;
    for data in pages {
        let cfg = embedded(&data["config"])?;
        if data["isHidden"] == true
            || cfg["visibility"] == 1
            || cfg["visibility"] == "HiddenInViewMode"
        {
            layout.hidden_pages += 1;
            continue;
        }
        let visuals = data["visualContainers"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        total += visuals.len();
        if visuals.len() > 512 || total > 4096 {
            return Err(limit().into());
        }
        let page = layout.page(book, data, visuals, |_, data| container(data))?;
        book.pages.push(page);
    }
    Ok(())
}
