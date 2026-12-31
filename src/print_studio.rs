//! Window-independent render passes, shared by print preview, export and jobs.
use crate::*;
use locale::tr;
use std::collections::BTreeSet;
use std::io::Write;
#[path = "slides.rs"]
mod slides;
#[path = "vector.rs"]
mod vector;
use vector::{Drawing, Fonts};
#[derive(Clone)]
pub struct Options {
    format: usize,
    all: bool,
    header: String,
    footer: String,
    width: u32,
    append: bool,
    preview: Option<TextureHandle>,
}
impl Options {
    pub fn clear_preview(&mut self) {
        self.preview = None;
    }
}
impl Default for Options {
    fn default() -> Self {
        Self {
            format: 0,
            all: true,
            header: String::new(),
            footer: String::new(),
            width: 1920,
            append: false,
            preview: None,
        }
    }
}
fn pdf(pages: Vec<(f32, Vec<u8>)>, opacities: BTreeSet<u8>) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = vec![];
    let kids = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + 2 * i))
        .collect::<Vec<_>>()
        .join(" ");
    let mut add = |head: String, data: Option<Vec<u8>>| {
        offsets.push(out.len());
        writeln!(out, "{} 0 obj\n{head}", offsets.len()).unwrap();
        if let Some(b) = data {
            out.extend(b"stream\n");
            out.extend(b);
            out.extend(b"\nendstream\n");
        }
        out.extend(b"endobj\n");
    };
    add("<< /Type /Catalog /Pages 2 0 R >>".into(), None);
    add(
        format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", pages.len()),
        None,
    );
    let states = 3 + pages.len() * 2;
    for (i, (h, data)) in pages.into_iter().enumerate() {
        add(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 842 {h:.3}] /Resources << /ExtGState {states} 0 R >> /Contents {} 0 R >>",4+2*i),None);
        add(
            format!("<< /Length {} /Filter /FlateDecode >>", data.len()),
            Some(data),
        );
    }
    let mut dictionary = String::from("<< ");
    for alpha in opacities {
        let factor = alpha as f32 / 255.;
        dictionary.push_str(&format!(
            "/A{alpha} << /Type /ExtGState /ca {factor:.6} /CA {factor:.6} >> "
        ));
    }
    dictionary.push_str(">>");
    add(dictionary, None);
    let at = out.len();
    let count = offsets.len() + 1;
    writeln!(out, "xref\n0 {count}\n0000000000 65535 f ").unwrap();
    for off in offsets {
        writeln!(out, "{off:010} 00000 n ").unwrap();
    }
    writeln!(
        out,
        "trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF"
    )
    .unwrap();
    out
}
struct Section<'a> {
    table: &'a Table,
    row: usize,
    col: usize,
}
fn appendix_charts(page: &Page) -> impl Iterator<Item = &Chart> {
    page.charts
        .iter()
        .filter(|c| c.kind != Kind::Text && !c.design.hidden)
}
fn sections(table: &Table) -> impl Iterator<Item = (usize, usize)> + '_ {
    (0..table.columns.len()).step_by(6).flat_map(move |col| {
        (0..table.rows.len().max(1))
            .step_by(30)
            .map(move |row| (col, row))
    })
}
fn preview_number(book: &Book, current: usize, opt: &Options) -> Result<usize, String> {
    if !opt.all || opt.format >= 2 {
        return Ok(1);
    }
    let mut n = current + 1;
    if opt.format == 0
        && opt.append
        && (opt.header.contains("{page}") || opt.footer.contains("{page}"))
    {
        for (i, page) in book.pages.iter().take(current).enumerate() {
            let masks = book.masks(i);
            for chart in appendix_charts(page) {
                let table = book.result_table_page(chart, &masks, Some(i))?;
                n += sections(&table).count();
            }
        }
    }
    Ok(n)
}
fn paint_table(p: &Painter, r: Rect, s: &Section<'_>) {
    let table = &s.table;
    let x = r.left() + 24.;
    let y = r.top() + 60.;
    let w = (r.width() - 48.) / (table.columns.len() - s.col).min(6) as f32;
    bold(
        p,
        pos2(x, r.top() + 28.),
        Align2::LEFT_CENTER,
        &table.name,
        19.,
        ink(),
    );
    for line in 0..=30 {
        let Some(row) = (if line == 0 {
            Some(&table.columns)
        } else {
            table.rows.get(s.row + line - 1)
        }) else {
            break;
        };
        let bg = rect(x, y + 24. * line as f32, r.width() - 48., 24.);
        fill(
            p,
            bg,
            if line == 0 {
                TEAL
            } else if line % 2 == 1 {
                SOFT
            } else {
                WHITE
            },
        );
        for (c, v) in row.iter().skip(s.col).take(6).enumerate() {
            let cell = rect(x + w * c as f32, bg.min.y, w, 24.).shrink(4.);
            let painter = p.with_clip_rect(cell);
            txt(
                &painter,
                cell.left_center(),
                Align2::LEFT_CENTER,
                v.replace(['\r', '\n'], " "),
                12.,
                if line == 0 { WHITE } else { INK },
            );
        }
    }
}
fn render(
    studio: &mut Studio,
    opt: &Options,
    fonts: &Fonts,
    section: Option<Section<'_>>,
    n: usize,
) -> Result<Drawing, String> {
    let ctx = Context::default();
    ui::style(&ctx);
    let (w, h) = if section.is_some() {
        (1200., 848.)
    } else {
        studio.book.pages[studio.page].dimensions()
    };
    let top = if opt.header.is_empty() { 0. } else { 38. };
    let bot = if opt.footer.is_empty() { 0. } else { 38. };
    let size = vec2(w, h + top + bot);
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| {
        CentralPanel::default()
            .frame(Frame::NONE.fill(WHITE))
            .show(ctx, |ui| {
                let r = rect(0., top, w, h);
                if let Some(s) = &section {
                    paint_table(ui.painter(), r, s);
                } else {
                    studio.render_canvas(ui, r, true);
                }
                for (s, y) in [(&opt.header, 19.), (&opt.footer, h + top + 19.)] {
                    if s.is_empty() {
                        continue;
                    }
                    let label = s
                        .replace("{page}", &n.to_string())
                        .replace("{name}", &studio.book.pages[studio.page].name);
                    txt(
                        ui.painter(),
                        pos2(16., y),
                        Align2::LEFT_CENTER,
                        label,
                        14.,
                        TEAL,
                    );
                }
            });
    });
    Drawing::from_shapes(size, out.shapes, fonts)
}
pub fn publish(book: Book, current: usize, path: &Path, opt: &Options) -> Result<Vec<u8>, String> {
    let svg = extension(path, "svg");
    let png = extension(path, "png");
    let slides = extension(path, "pptx");
    if !local(path)
        || !(svg || png || slides || extension(path, "pdf"))
        || current >= book.pages.len()
    {
        return Err("Expected PDF, PPTX, SVG or PNG".into());
    }
    book.validate()?;
    let mut s = Studio::new(None);
    s.book = book;
    let fonts = Fonts::load();
    let mut parts = vec![];
    let mut opacities = BTreeSet::new();
    let mut total = 0;
    let mut append = |drawing: Drawing| -> Result<(), String> {
        let bytes = if slides {
            drawing.png(opt.width)?
        } else {
            opacities.extend(drawing.pdf_opacities());
            let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast());
            z.write_all(&drawing.vector(false)?)
                .map_err(|e| e.to_string())?;
            z.finish().map_err(|e| e.to_string())?
        };
        total += bytes.len();
        if total > 128 << 20 || parts.len() >= 1024 {
            return Err(tr(
                "Zu viele Seiten oder Daten. Bitte eingrenzen.",
                "Too many pages or too much data. Narrow the selection.",
            )
            .into());
        }
        parts.push((
            if slides {
                drawing.w / drawing.h
            } else {
                842. * drawing.h / drawing.w
            },
            bytes,
        ));
        Ok(())
    };
    let mut n = 1;
    for i in 0..s.book.pages.len() {
        if i != current && (!opt.all || png || svg) {
            continue;
        }
        s.switch_page(i);
        let d = render(&mut s, opt, &fonts, None, n)?;
        if svg {
            return d.vector(true);
        }
        if png {
            return d.png(opt.width);
        }
        append(d)?;
        n += 1;
        if opt.append && !slides {
            let masks = s.book.masks(i);
            let charts = appendix_charts(&s.book.pages[i])
                .cloned()
                .collect::<Vec<_>>();
            for c in &charts {
                let mut table = s.book.result_table_page(c, &masks, Some(i))?;
                table.name = if c.title.is_empty() {
                    c.published_heading(&s.book)
                } else {
                    s.book.pages[i].display_title(c, &s.book)
                };
                for (col, row) in sections(&table) {
                    append(render(
                        &mut s,
                        opt,
                        &fonts,
                        Some(Section {
                            table: &table,
                            row,
                            col,
                        }),
                        n,
                    )?)?;
                    n += 1;
                }
            }
        }
    }
    if slides {
        slides::create(parts)
    } else {
        Ok(pdf(parts, opacities))
    }
}
impl Studio {
    pub fn print_options(&mut self, ui: &mut Ui) -> Result<(), String> {
        let o = &mut self.local_tools.print;
        ui.strong(tr("Seiten und Ausgabe", "Pages and output"));
        let mut changed = ui
            .horizontal(|ui| {
                let mut changed = false;
                for (i, s) in ["PDF", "PowerPoint", "SVG", "PNG"].iter().enumerate() {
                    changed |= ui.selectable_value(&mut o.format, i, *s).changed();
                }
                changed
            })
            .inner;
        if o.format < 2 {
            changed |= ui
                .checkbox(&mut o.all, tr("Alle Berichtsseiten", "All pages"))
                .changed();
        } else {
            ui.small(tr("Aktuelle Berichtsseite", "Current report page"));
        }
        if o.format == 0 {
            changed |= ui
                .checkbox(
                    &mut o.append,
                    tr(
                        "Ergebnistabellen als Anhang mit wiederholten Überschriften",
                        "Append result tables with repeated column headers",
                    ),
                )
                .changed();
            ui.small(tr("Je Blatt bis zu 30 Zeilen × 6 Spalten. Lange Zelltexte können abgeschnitten sein. Für vollständige Zellinhalte Excel verwenden.","Up to 30 rows × 6 columns per sheet. Long cell text may be clipped. Use Excel for complete cell contents."));
        }
        if o.format == 1 || o.format == 3 {
            ui.add(
                Slider::new(&mut o.width, 640..=7680)
                    .text(tr("Breite in Pixeln", "Width in pixels")),
            );
        }
        let a = ui.add(
            TextEdit::singleline(&mut o.header)
                .hint_text(tr("Kopfzeile · {name}", "Header · {name}"))
                .char_limit(180)
                .desired_width(f32::INFINITY),
        );
        let b = ui.add(
            TextEdit::singleline(&mut o.footer)
                .hint_text(tr("Fußzeile · Seite {page}", "Footer · Page {page}"))
                .char_limit(180)
                .desired_width(f32::INFINITY),
        );
        if a.changed() || b.changed() || changed {
            o.preview = None;
        }
        ui.small(tr("Vektorpfade für PDF und SVG. PowerPoint enthält pro Seite ein Bild. Alle Ausgaben sind unverschlüsselt.","Vector paths for PDF and SVG. PowerPoint uses one image per page. All outputs are unencrypted."));
        if ui
            .button(tr("Vorschau der aktuellen Seite", "Preview current page"))
            .clicked()
        {
            let mut temp = Studio::new(None);
            temp.book = self.book.clone();
            temp.page = self.page;
            let number = preview_number(&temp.book, temp.page, o)?;
            let data = render(&mut temp, o, &Fonts::load(), None, number)?.png(960)?;
            let rgba = image::load_from_memory(&data)
                .map_err(|e| e.to_string())?
                .to_rgba8();
            let img = ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                rgba.as_raw(),
            );
            o.preview = Some(
                ui.ctx()
                    .load_texture("print-preview", img, TextureOptions::LINEAR),
            );
        }
        if let Some(texture) = &o.preview {
            ui.add(Image::new(texture).max_size(vec2(ui.available_width(), 245.)));
        }
        if primary(ui, tr("Neue Datei speichern …", "Save new file …")) {
            let ext = ["pdf", "pptx", "svg", "png"][o.format];
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(ext, &[ext])
                .set_file_name(format!("InsightCraft.{ext}"))
                .save_file()
            {
                if path.exists() || !local(&path) || !extension(&path, ext) {
                    return Err(tr(
                        "Neuen lokalen Dateinamen wählen.",
                        "Choose a new local filename.",
                    )
                    .into());
                }
                let mut opts = o.clone();
                opts.preview = None;
                let b = self.book.clone();
                let i = self.page;
                self.run_worker(ui.ctx(), move || {
                    publish(b, i, &path, &opts).map(|d| workspace::Load::Publication(path, d))
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report() -> Book {
        serde_json::from_str(include_str!("../docs/training.icraft")).unwrap()
    }
    #[test]
    fn pdf_layers_retain_transparency_without_fading_the_next_shape() {
        let size = vec2(100., 100.);
        let clip_rect = Rect::from_min_size(Pos2::ZERO, size);
        let shapes = [Color32::BLACK, Color32::from_white_alpha(128), TEAL]
            .into_iter()
            .map(|color| epaint::ClippedShape {
                clip_rect,
                shape: Shape::rect_filled(clip_rect, 0, color),
            })
            .collect();
        let drawing = Drawing::from_shapes(size, shapes, &Fonts::load()).unwrap();
        let data = String::from_utf8(drawing.vector(false).unwrap()).unwrap();
        assert_eq!(data.matches("q /A128 gs ").count(), 1);
        assert_eq!(data.matches("f\nQ\n").count(), 2);
        let bytes = pdf(vec![(100., vec![])], drawing.pdf_opacities().collect());
        let wrapper = String::from_utf8_lossy(&bytes);
        assert!(wrapper.contains("/ExtGState 5 0 R"));
        assert!(wrapper.contains("5 0 obj\n<< /A128 << /Type /ExtGState /ca 0.501961 /CA 0.501961"));
    }
    #[test]
    fn report_pages_are_turned_into_vectors_and_real_png() {
        let mut b = report();
        b.pages[0].paper_size = Some([1000, 500]);
        let opt = Options {
            width: 1280,
            ..Default::default()
        };
        let png = publish(b.clone(), 0, Path::new("x.png"), &opt).unwrap();
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (1280, 640));
        assert!(img.pixels().filter(|p| p[0] < 100).count() > 15000);
        let svg =
            String::from_utf8(publish(b.clone(), 0, Path::new("x.svg"), &opt).unwrap()).unwrap();
        assert!(svg.contains("<path") && !svg.contains("data:") && !svg.contains("<image"));
        let pdf = publish(b, 1, Path::new("file.pdf"), &opt).unwrap();
        assert!(pdf.windows(8).any(|w| w == b"/Count 2"));
        assert!(!pdf.windows(6).any(|w| w == b"/Image"));
    }
    #[test]
    fn appendix_has_repeating_headers_and_all_groups() {
        let mut b = report();
        let mut chart = b.pages[0].charts[3].clone();
        chart.options = Default::default();
        b.pages[0].charts = vec![chart];
        Arc::make_mut(&mut b.tables[0]).rows = (0..61)
            .map(|i| vec![format!("row{i}"), "1".into(), "9".into(), "3".into()])
            .collect();
        let opt = Options {
            append: true,
            all: false,
            header: "{name}".into(),
            footer: "Seite {page}".into(),
            ..Default::default()
        };
        assert_eq!(preview_number(&b, 1, &opt).unwrap(), 1);
        let mut all = Options {
            all: true,
            ..opt.clone()
        };
        assert_eq!(preview_number(&b, 1, &all).unwrap(), 5);
        all.format = 1;
        assert_eq!(preview_number(&b, 1, &all).unwrap(), 2);
        all.format = 2;
        assert_eq!(preview_number(&b, 1, &all).unwrap(), 1);
        let pdf = publish(b, 0, Path::new("file.pdf"), &opt).unwrap();
        assert!(pdf.windows(8).any(|w| w == b"/Count 4"));
    }
    #[test]
    fn invalid_or_network_paths_are_rejected() {
        for p in [
            "a.zip",
            r"\\server\export\file.pdf",
            "file.docx",
            "https://example.invalid/x.png",
        ] {
            assert!(publish(report(), 0, Path::new(p), &Default::default()).is_err());
        }
    }
}
