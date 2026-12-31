//! Synthetic report packages; no customer reports, installed BI application,
//! server configuration or external credentials are needed.
use super::*;
use flate2::{write::DeflateEncoder, Compression, Crc};
use serde_json::json;
use std::io::Write;

struct Fixture(PathBuf);
impl Fixture {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("package-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn put(&self, file: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let p = self.0.join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, bytes).unwrap();
        p
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn zip(parts: &[(&str, Vec<u8>)], compressed: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut central = Vec::new();
    for (name, data) in parts {
        let mut crc = Crc::new();
        crc.update(data);
        let packed = if compressed {
            let mut deflate = DeflateEncoder::new(Vec::new(), Compression::fast());
            deflate.write_all(data).unwrap();
            deflate.finish().unwrap()
        } else {
            data.clone()
        };
        let mut common = vec![20, 0, 0, 0, if compressed { 8 } else { 0 }, 0, 0, 0, 0, 0];
        common.extend(crc.sum().to_le_bytes());
        common.extend((packed.len() as u32).to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((name.len() as u16).to_le_bytes());
        common.extend([0; 2]);
        central.extend(b"PK\x01\x02\x14\x00");
        central.extend(&common);
        central.extend([0; 10]);
        central.extend((bytes.len() as u32).to_le_bytes());
        central.extend(name.as_bytes());
        bytes.extend(b"PK\x03\x04");
        bytes.extend(common);
        bytes.extend(name.as_bytes());
        bytes.extend(packed);
    }
    let start = bytes.len() as u32;
    bytes.extend(&central);
    bytes.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        bytes.extend((parts.len() as u16).to_le_bytes());
    }
    bytes.extend((central.len() as u32).to_le_bytes());
    bytes.extend(start.to_le_bytes());
    bytes.extend([0; 2]);
    bytes
}
fn utf16(value: Value) -> Vec<u8> {
    value
        .to_string()
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn legacy(named: bool, prototype: bool) -> Value {
    let y = if named {
        json!({"Name":"Sales.Total","Measure":{"Expression":{"SourceRef":{"Source":"s"}},"Property":"Total"}})
    } else {
        json!({"Name":"Sum(Sales.Amount)","Aggregation":{"Function":0,"Expression":{"Column":{
            "Expression":{"SourceRef":{"Source":"s"}},"Property":"Amount"}}}})
    };
    let mut spec = json!({
        "layouts":[{"id":0,"position":{"x":128,"y":72,"width":640,"height":360,"z":1}}],
        "singleVisual":{
            "visualType":"clusteredBarChart",
            "projections":{"Category":[{"queryRef":"Sales.City"}],"Y":[{"queryRef":y["Name"]}]},
            "vcObjects":{"title":[{"properties":{"text":{"expr":{"Literal":{"Value":"'Größe / Betrag'"}}}}}]}
        }
    });
    let query = json!({
        "Version":2,"From":[{"Name":"s","Entity":"Sales","Type":0}],
        "Select":[y,{"Name":"Sales.City","Column":{"Expression":{"SourceRef":{"Source":"s"}},"Property":"City"}}]
    });
    let mut visual = json!({});
    if prototype {
        spec["singleVisual"]["prototypeQuery"] = query;
    } else {
        visual["query"] = json!(
            json!({"Commands":[{"SemanticQueryDataShapeCommand":{"Query":query}}]}).to_string()
        );
    }
    visual["config"] = json!(spec.to_string());
    json!({"sections":[
        {"name":"later","ordinal":2,"width":960,"height":720,"visualContainers":[]},
        {"name":"hidden","ordinal":1,"config":"{\"visibility\":1}"},
        {"name":"first","displayName":"Überblick 📈","ordinal":0,"width":1280,"height":720,"visualContainers":[visual,{"config":"{\"singleVisual\":{\"visualType\":\"customR\"}}"}]}
    ]})
}

fn schema() -> Value {
    json!({"model":{
        "tables":[
            {"name":"Sales","columns":[{"name":"City"},{"name":"Amount"},{"name":"Derived","type":"calculated","expression":"not imported"}],
             "measures":[{"name":"Total","expression":"[Base] * 2"},{"name":"Base","expression":["SUM("," Sales[Amount] )"]},{"name":"NotSupported","expression":"UNSUPPORTED('A')"}],
             "partitions":[{"source":{"expression":"never use this connection"}}]},
            {"name":"Locations","columns":[{"name":"Name"}]}
        ],
        "relationships":[
            {"fromTable":"Sales","fromColumn":"City","toTable":"Locations","toColumn":"Name"},
            {"isActive":false,"fromTable":"Sales","fromColumn":"City","toTable":"Locations","toColumn":"Name"}
        ]
    }})
}

#[test]
fn legacy_pbix_utf16_aliases_no_model_data_and_refresh() {
    let dir = Fixture::new("legacy");
    for compressed in [true, false] {
        let data = zip(
            &[
                ("Report/Layout", utf16(legacy(false, compressed))),
                ("DataModel", b"Opaque database payload".to_vec()),
                ("Connections", b"private marker".to_vec()),
            ],
            compressed,
        );
        let file = dir.put("Legacy.pbix", &data);
        let (mut b, info) = import(&file).unwrap();
        assert!(info.contains("PBIX") && info.contains("VertiPaq"));
        assert_eq!(b.pages.len(), 2);
        assert_eq!(b.pages[0].name, "Überblick 📈");
        assert_eq!(b.pages[1].size, 2);
        assert_eq!(b.pages[0].charts.len(), 1);
        let c = &b.pages[0].charts[0];
        assert_eq!(c.title, "Größe / Betrag");
        assert_eq!(c.bounds, [0.1, 0.1, 0.5, 0.5]);
        assert_eq!(c.kind, Kind::Bar);
        assert_eq!((c.x, c.y, c.agg), (Some(0), Some(1), 0));
        assert_eq!(b.tables[0].columns, ["City", "Amount"]);
        assert!(b.tables[0].rows.is_empty());
        assert!(!serde_json::to_string(&b)
            .unwrap()
            .contains("private marker"));
        let fresh = crate::import::parse("Report", "Amount;City\n12;Roma\n15;Roma").unwrap();
        crate::query::refresh(&mut b, 0, fresh).unwrap();
        let (rows, a) = b.analyse(&b.pages[0].charts[0], &b.masks(0));
        assert!(a.error.is_none());
        assert_eq!(rows, vec![("Roma".into(), 27.)]);
        assert_eq!(fs::read(file).unwrap(), data);
    }
}

#[test]
fn pbit_model_relationships_and_supported_measures_are_live() {
    let d = Fixture::new("template");
    let mut metadata = vec![0xff, 0xfe];
    metadata.extend(utf16(schema()));
    let file = d.put(
        "Template.pbit",
        zip(
            &[
                ("DataModelSchema", metadata),
                ("Report/Layout", utf16(legacy(true, true))),
            ],
            true,
        ),
    );
    let (mut book, info) = import(&file).unwrap();
    assert!(info.contains("PBIT"));
    assert_eq!(book.measures.len(), 2);
    assert_eq!(book.tables[0].columns, ["City", "Amount"]);
    assert_eq!(book.pages[0].charts[0].options.measure, "[Total]");
    assert_eq!(book.links.len(), 1);
    assert_eq!((book.links[0].from, book.links[0].to), (1, 0));
    let serialized = serde_json::to_string(&book).unwrap();
    assert!(
        !serialized.contains("never use")
            && !serialized.contains("Derived")
            && !serialized.contains("UNSUPPORTED")
    );
    let data = crate::import::parse("Fresh", "City;Amount\nKöln;7\nKöln;5").unwrap();
    crate::query::refresh(&mut book, 0, data).unwrap();
    let (rows, a) = book.analyse(&book.pages[0].charts[0], &book.masks(0));
    assert!(a.error.is_none(), "{:?}", a.error);
    assert_eq!(rows, vec![("Köln".into(), 24.)]);
}

#[test]
fn enhanced_pbix_uses_report_definition_folder_and_z_order() {
    let d = Fixture::new("enhanced");
    let parts=[
        ("Report/definition/report.json",b"{}".to_vec()),
        ("Report/definition/pages/pages.json",br#"{"pageOrder":["other","first"]}"#.to_vec()),
        ("Report/definition/pages/A/page.json",br#"{"name":"first","width":1280,"height":720}"#.to_vec()),
        ("Report/definition/pages/B/page.json",br#"{"name":"other","width":1280,"height":720}"#.to_vec()),
        ("Report/definition/pages/B/visuals/Z/visual.json",br#"{"position":{"x":0,"y":0,"width":510,"height":440,"z":0},"visual":{"visualType":"card"}}"#.to_vec()),
        ("Report/definition/pages/B/visuals/A/visual.json",br#"{"position":{"x":550,"y":0,"width":510,"height":440,"z":2},"visual":{"visualType":"lineChart"}}"#.to_vec())
    ];
    let (book, _) = import(&d.put("Enhanced.pbix", zip(&parts, true))).unwrap();
    assert_eq!(book.pages[0].name, "other");
    assert_eq!(book.pages[0].charts[0].kind, Kind::Card);
    assert_eq!(book.pages[0].charts[1].kind, Kind::Line);
    assert!(book.pages[0].charts[0].options.needs_value);
    assert!(book.tables.is_empty());
}

#[test]
fn pbip_loads_only_referenced_local_tmdl_or_bim_and_no_partition() {
    let d = Fixture::new("tmdl");
    let shortcut = d.put(
        "App.pbip",
        br#"{"artifacts":[{"report":{"path":"Plan.Report"}}]}"#,
    );
    d.put("Plan.Report/report.json", legacy(true, false).to_string());
    d.put(
        "Plan.Report/definition.pbir",
        br#"{"datasetReference":{"byPath":{"path":"../Data.SemanticModel"}}}"#,
    );
    d.put("Data.SemanticModel/definition/tables/Sales.tmdl",
        "table Sales\n\tcolumn City\n\t\tdataType: string\n\tcolumn Amount\n\t\tdataType: decimal\n\tmeasure Total =\n\t\t\tSUM(Sales[Amount])\n\t\tformatString: #,##0\n\tpartition Stage = m\n\t\tsource =\n\t\t\tprivate marker\n");
    d.put(
        "Data.SemanticModel/definition/tables/Places.tmdl",
        "table 'City Table'\n    column 'Town Name'\n        dataType: string\n",
    );
    d.put(
        "Data.SemanticModel/definition/relationships.tmdl",
        "relationship r1\n\tfromColumn: Sales.City\n\ttoColumn: 'City Table'.'Town Name'\n",
    );
    let (b, _) = import(&shortcut).unwrap();
    assert_eq!(b.tables.len(), 2);
    assert_eq!(b.links.len(), 1);
    assert_eq!(b.tables[b.links[0].from].name, "City Table");
    assert_eq!(b.measures.len(), 1);
    assert_eq!(b.pages[0].charts[0].options.measure, "[Total]");
    assert!(!serde_json::to_string(&b)
        .unwrap()
        .contains("private marker"));
    d.put("Data.SemanticModel/model.bim", schema().to_string());
    let (b, _) = import(&shortcut).unwrap();
    assert_eq!(b.measures.len(), 2);
    d.put(
        "Plan.Report/definition.pbir",
        br#"{"datasetReference":{"byPath":{"path":"../../Outside.SemanticModel"}}}"#,
    );
    let (b, _) = import(&shortcut).unwrap();
    assert!(b.measures.is_empty() && b.links.is_empty());
    assert!(b.pages[0].charts[0].options.needs_value);
}

#[test]
fn corrupt_ambiguous_encrypted_or_oversized_packages_are_rejected() {
    let dir = Fixture::new("broken");
    let layout = utf16(legacy(false, true));
    let good = zip(&[("Report/Layout", layout.clone())], false);
    let mut cases = vec![
        b"Not a ZIP".to_vec(),
        good[..good.len() - 4].to_vec(),
        zip(&[("Report/Layout", b"{".to_vec())], true),
        zip(&[("Report/Layout", vec![0xff, 0xfe, 65])], false),
        zip(
            &[
                ("Report/Layout", layout.clone()),
                ("report/layout", layout.clone()),
            ],
            true,
        ),
        zip(
            &[
                ("Report/Layout", layout.clone()),
                ("../outside", Vec::new()),
            ],
            true,
        ),
        zip(&[("DataModel", vec![1, 2, 3])], true),
    ];
    let central = good.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    for offset in [30, 43, central + 8, central + 24 + 3, central + 42 + 3] {
        let mut copy = good.clone();
        copy[offset] ^= if offset == central + 8 { 1 } else { 0x40 };
        cases.push(copy);
    }
    for (i, bad) in cases.into_iter().enumerate() {
        let path = dir.put("Bad.pbix", &bad);
        assert!(import(&path).is_err(), "case {i} was accepted");
        assert_eq!(fs::read(&path).unwrap(), bad);
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
}
