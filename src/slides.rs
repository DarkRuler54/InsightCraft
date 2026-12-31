//! Self-contained, static slides. No external relationships or embedded workbook.
use crate::xlsx::Archive;
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const GROUP: &str =
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
fn part(zip: &mut Archive, name: &str, data: &[u8]) {
    let mut crc = flate2::Crc::new();
    crc.update(data);
    zip.part(name, data, &crc, 0);
}
fn links(zip: &mut Archive, name: &str, pairs: &[(&str, String)]) {
    let mut text = String::from(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for (n, (kind, target)) in pairs.iter().enumerate() {
        text += &format!(
            r#"<Relationship Id="rId{}" Type="{R}/{kind}" Target="{target}"/>"#,
            n + 1
        );
    }
    text += "</Relationships>";
    part(zip, name, text.as_bytes());
}
pub fn create(images: Vec<(f32, Vec<u8>)>) -> Result<Vec<u8>, String> {
    let mut zip = Archive::default();
    let mut types = String::from(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#,
    );
    let mut manifest = |file: &str, kind: &str| {
        types.push_str(&format!(r#"<Override PartName="/ppt/{file}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.{kind}+xml"/>"#))
    };
    manifest("presentation", "presentation.main");
    manifest("slideMasters/slideMaster1", "slideMaster");
    manifest("slideLayouts/slideLayout1", "slideLayout");
    let ns = format!(r#"xmlns:p="{P}" xmlns:a="{A}" xmlns:r="{R}""#);
    links(
        &mut zip,
        "_rels/.rels",
        &[("officeDocument", "ppt/presentation.xml".into())],
    );
    let cs = format!("<p:cSld><p:spTree>{GROUP}</p:spTree></p:cSld>");
    part(&mut zip,"ppt/slideMasters/slideMaster1.xml",format!(r#"<p:sldMaster {ns}>{cs}<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#).as_bytes());
    links(
        &mut zip,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        &[
            ("slideLayout", "../slideLayouts/slideLayout1.xml".into()),
            ("theme", "../theme/theme1.xml".into()),
        ],
    );
    let mut scheme = String::new();
    for (key, col) in [
        ("dk1", "142A37"),
        ("lt1", "FFFFFF"),
        ("dk2", "284050"),
        ("lt2", "EFF6F5"),
        ("accent1", "006B63"),
        ("accent2", "2E6FBE"),
        ("accent3", "DD9235"),
        ("accent4", "7653AB"),
        ("accent5", "199CAA"),
        ("accent6", "D66465"),
        ("hlink", "1155AF"),
        ("folHlink", "5555AC"),
    ] {
        scheme += &format!(r#"<a:{key}><a:srgbClr val="{col}"/></a:{key}>"#);
    }
    let fonts = r#"<a:latin typeface="Segoe UI"/><a:ea typeface=""/><a:cs typeface=""/>"#;
    let f = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let fill = f.repeat(3);
    let line = format!("<a:ln>{f}</a:ln>").repeat(3);
    let effects = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    part(&mut zip,"ppt/theme/theme1.xml",format!(r#"<a:theme xmlns:a="{A}" name="InsightCraft"><a:themeElements><a:clrScheme name="InsightCraft">{scheme}</a:clrScheme><a:fontScheme name="Segoe UI"><a:majorFont>{fonts}</a:majorFont><a:minorFont>{fonts}</a:minorFont></a:fontScheme><a:fmtScheme name="Standard"><a:fillStyleLst>{fill}</a:fillStyleLst><a:lnStyleLst>{line}</a:lnStyleLst><a:effectStyleLst>{effects}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#).as_bytes());
    part(
        &mut zip,
        "ppt/slideLayouts/slideLayout1.xml",
        format!(r#"<p:sldLayout {ns} type="blank" preserve="1">{cs}</p:sldLayout>"#).as_bytes(),
    );
    links(
        &mut zip,
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        &[("slideMaster", "../slideMasters/slideMaster1.xml".into())],
    );
    let mut rels = vec![("slideMaster", "slideMasters/slideMaster1.xml".into())];
    let mut slides = String::new();
    for (i, (ratio, png)) in images.into_iter().enumerate() {
        let n = i + 1;
        manifest(&format!("slides/slide{n}"), "slide");
        rels.push(("slide", format!("slides/slide{n}.xml")));
        slides += &format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 256 + i, n + 1);
        part(&mut zip, &format!("ppt/media/image{n}.png"), &png);
        links(
            &mut zip,
            &format!("ppt/slides/_rels/slide{n}.xml.rels"),
            &[
                ("slideLayout", "../slideLayouts/slideLayout1.xml".into()),
                ("image", format!("../media/image{n}.png")),
            ],
        );
        let w = 12192000f32.min(6858000. * ratio) as u32;
        let h = (w as f32 / ratio) as u32;
        let x = (12192000 - w) / 2;
        let y = 6858000u32.saturating_sub(h) / 2;
        part(&mut zip,&format!("ppt/slides/slide{n}.xml"),format!(r#"<p:sld {ns}><p:cSld><p:spTree>{GROUP}<p:pic><p:nvPicPr><p:cNvPr id="2" name="InsightCraft {n}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></p:spTree></p:cSld></p:sld>"#).as_bytes());
    }
    links(&mut zip, "ppt/_rels/presentation.xml.rels", &rels);
    part(&mut zip,"ppt/presentation.xml",format!(r#"<p:presentation {ns}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{slides}</p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#).as_bytes());
    types += "</Types>";
    part(&mut zip, "[Content_Types].xml", types.as_bytes());
    zip.finish()
}
