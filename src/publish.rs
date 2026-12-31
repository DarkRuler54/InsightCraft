//! Exports are generated from the same masks and model as the active report.
use crate::*;
use std::io::Write;

#[derive(Default)]
pub struct Pages {
    pub restore: Option<(usize, Option<usize>, f32)>,
    pub images: Vec<Printed>,
}
pub struct Printed {
    w: u32,
    h: u32,
    bytes: Vec<u8>,
}
impl Printed {
    pub fn from_image(image: &image::RgbaImage) -> Result<Self, String> {
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast());
        let mut rgb = Vec::with_capacity(image.width() as usize * 3);
        for row in image.rows() {
            rgb.clear();
            for px in row {
                rgb.extend_from_slice(&px.0[..3]);
            }
            z.write_all(&rgb).map_err(|e| e.to_string())?;
        }
        Ok(Self {
            w: image.width(),
            h: image.height(),
            bytes: z.finish().map_err(|e| e.to_string())?,
        })
    }
}
pub fn pdf(images: &[Printed], path: &Path) -> Result<(), String> {
    if images.is_empty() {
        return Err(crate::locale::tr("Keine Seiten ausgewählt.", "No pages selected.").into());
    }
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = vec![];
    let kids: Vec<_> = (0..images.len())
        .map(|i| format!("{} 0 R", i * 3 + 3))
        .collect();
    let mut object = |header: &str, stream: Option<&[u8]>| {
        offsets.push(out.len());
        writeln!(out, "{} 0 obj\n{header}", offsets.len()).unwrap();
        if let Some(data) = stream {
            out.extend_from_slice(b"stream\n");
            out.extend_from_slice(data);
            out.extend_from_slice(b"\nendstream\n");
        }
        out.extend_from_slice(b"endobj\n");
    };
    object("<< /Type /Catalog /Pages 2 0 R >>", None);
    object(
        &format!(
            "<< /Type /Pages /Count {} /Kids [{}] >>",
            images.len(),
            kids.join(" ")
        ),
        None,
    );
    for (i, page) in images.iter().enumerate() {
        let h = 842. * page.h as f64 / page.w as f64;
        let stream = format!("q 842 0 0 {h:.3} 0 0 cm /Img Do Q");
        object(&format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 842 {h:.3}] /Resources << /XObject << /Img {} 0 R >> >> /Contents {} 0 R >>",4+3*i,5+3*i),None);
        object(&format!("<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>",page.w,page.h,page.bytes.len()),Some(&page.bytes));
        object(
            &format!("<< /Length {} >>", stream.len()),
            Some(stream.as_bytes()),
        );
    }
    let start = out.len();
    let size = offsets.len() + 1;
    writeln!(out, "xref\n0 {size}\n0000000000 65535 f ").unwrap();
    for offset in offsets {
        writeln!(out, "{offset:010} 00000 n ").unwrap();
    }
    writeln!(
        out,
        "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
    )
    .unwrap();
    workspace::atomic(path, &out)
}

impl Studio {
    pub fn begin_pdf(&mut self, p: PathBuf) {
        self.print.restore = Some((self.page, self.selected, self.zoom));
        self.print.images.clear();
        self.export = Some(p);
        self.export_frames = 0;
        self.switch_page(0);
    }
    pub fn finish_export(&mut self, msg: Result<(), String>) {
        if let Some((page, sel, z)) = self.print.restore.take() {
            self.switch_page(page);
            self.selected = sel;
            self.zoom = z;
        }
        self.print.images.clear();
        self.export = None;
        self.export_frames = 0;
        match msg {
            Ok(()) => {
                self.status = crate::locale::tr("Export abgeschlossen", "Export complete").into()
            }
            Err(e) => self.message(&e),
        }
    }
    pub fn capture_page(&mut self, img: &ColorImage, clip: Rect) -> Result<(), String> {
        let path = self
            .export
            .clone()
            .ok_or(crate::locale::tr("Dateiname fehlt.", "Missing file name."))?;
        if self.print.restore.is_none() {
            output(img, Some(clip), &path)?;
        } else {
            let frame = crop(img, Some(clip))?;
            self.print.images.push(Printed::from_image(&frame)?);
            if self
                .print
                .images
                .iter()
                .map(|p| p.bytes.len())
                .sum::<usize>()
                > 256 * 1024 * 1024
            {
                return Err(crate::locale::tr(
                    "PDF zu groß. Bitte weniger Seiten exportieren.",
                    "PDF too large. Export fewer pages.",
                )
                .into());
            }
            if self.page + 1 < self.book.pages.len() {
                self.switch_page(self.page + 1);
                self.export_frames = 0;
                return Ok(());
            }
            pdf(&self.print.images, &path)?;
        }
        self.finish_export(Ok(()));
        Ok(())
    }
    pub fn export_table(&self, mode: usize, idx: usize) -> Result<Table, String> {
        let masks = self.book.masks(self.page);
        if mode == 3 {
            let c = self
                .selected
                .and_then(|n| self.book.pages[self.page].charts.get(n))
                .ok_or(crate::locale::tr(
                    "Bitte ein Visual auswählen.",
                    "Select a visual.",
                ))?;
            if c.kind == Kind::Text {
                return Err(crate::locale::tr(
                    "Ein Textfeld enthält keine Daten.",
                    "A text box contains no data.",
                )
                .into());
            }
            return self.book.result_table_page(c, &masks, Some(self.page));
        }
        let t = self
            .book
            .tables
            .get(idx)
            .ok_or(crate::locale::tr("Tabelle fehlt.", "Missing table."))?;
        let search = if mode == 2 && idx == self.tab && self.view == 5 {
            self.search_data.trim().to_lowercase()
        } else {
            String::new()
        };
        let rows = t
            .rows
            .iter()
            .zip(&masks[idx])
            .filter(|(r, b)| {
                mode == 0
                    || (**b
                        && (search.is_empty()
                            || r.iter().any(|v| v.to_lowercase().contains(&search))))
            })
            .map(|(r, _)| r.clone())
            .collect();
        Ok(Table {
            name: t.name.clone(),
            columns: t.columns.clone(),
            rows,
        })
    }
    pub fn export_csv(&mut self) {
        if self.book.tables.is_empty() {
            self.dialog = Dialog::Sources;
            return;
        }
        self.hub.visual = None;
        self.hub.row_count = None;
        self.hub.scope = if self.view == 5 { 2 } else { 1 };
        self.hub.table = self.tab;
        self.hub.sheet = false;
        self.hub.panel = workspace::Panel::Export;
        self.hub.excluded.clear();
    }
    pub fn export_ui(&mut self, ui: &mut Ui) -> Result<(), String> {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.hub.sheet, false, "CSV");
            ui.selectable_value(&mut self.hub.sheet, true, "Excel (.xlsx)");
        });
        let names: Vec<_> = self.book.tables.iter().map(|t| t.name.as_str()).collect();
        ui.label(crate::locale::tr("Tabelle", "Table"));
        if combo(ui, "exp_table", &names, &mut self.hub.table) {
            self.hub.excluded.clear();
            self.hub.scope = 1;
            self.hub.row_count = None;
        }
        ui.separator();
        let s = &mut self.hub.scope;
        let before = *s;
        ui.radio_value(
            s,
            0,
            crate::locale::tr(
                "Gesamte Tabelle einschließlich ausgefilterter Zeilen",
                "Entire table including hidden rows",
            ),
        );
        ui.radio_value(
            s,
            1,
            crate::locale::tr(
                "Daten mit den Filtern der aktuellen Berichtsseite",
                "Data with the current page filters",
            ),
        );
        if self.view == 5 && self.tab == self.hub.table {
            ui.radio_value(
                s,
                2,
                if crate::locale::english() {
                    format!("Visible rows including search “{}”", self.search_data)
                } else {
                    format!("Sichtbare Zeilen inklusive Suche „{}“", self.search_data)
                },
            );
        }
        if self.selected.is_some() && self.view == 2 {
            ui.radio_value(
                s,
                3,
                crate::locale::tr(
                    "Dargestellte Werte des ausgewählten Visuals",
                    "Results of the selected visual",
                ),
            );
        }
        if before != *s {
            self.hub.excluded.clear();
            self.hub.row_count = None;
        }
        let scope = *s;
        let tab = self.hub.table;
        if scope == 3 && self.hub.visual.is_none() {
            self.hub.visual = Some(self.export_table(3, tab)?)
        }
        let t = if scope == 3 {
            self.hub.visual.as_ref().unwrap()
        } else {
            &self.book.tables[tab]
        };
        ui.collapsing(
            crate::locale::tr("Spalten auswählen", "Choose columns"),
            |ui| {
                ScrollArea::vertical()
                    .id_salt("fields_exp")
                    .max_height(122.)
                    .show(ui, |ui| {
                        for (i, c) in t.columns.iter().enumerate() {
                            let mut include = !self.hub.excluded.contains(&i);
                            if ui.checkbox(&mut include, c).changed() {
                                if include {
                                    self.hub.excluded.remove(&i);
                                } else {
                                    self.hub.excluded.insert(i);
                                }
                            }
                        }
                    });
            },
        );
        let count = if let Some(n) = self.hub.row_count {
            n
        } else if scope == 3 || scope == 0 {
            t.rows.len()
        } else {
            if self.cache.is_none() {
                self.cache = Some(self.book.masks(self.page));
            }
            let q = self.search_data.trim().to_lowercase();
            t.rows
                .iter()
                .zip(&self.cache.as_ref().unwrap()[tab])
                .filter(|(r, b)| {
                    **b && (scope != 2
                        || q.is_empty()
                        || r.iter().any(|v| v.to_lowercase().contains(&q)))
                })
                .count()
        };
        self.hub.row_count = Some(count);
        let cols = t.columns.len().saturating_sub(self.hub.excluded.len());
        ui.strong(if crate::locale::english() {
            format!("{}   ·   {count} rows   ·   {cols} columns", t.name)
        } else {
            format!("{}   ·   {count} Zeilen   ·   {cols} Spalten", t.name)
        });
        ui.label(crate::locale::tr("Der Export enthält unverschlüsselte Werte. Prüfen Sie vor der Weitergabe Auswahl und Speicherort.","The export contains unencrypted values. Check the selection and destination before sharing."));
        if ui
            .add_enabled(
                cols > 0,
                Button::new(crate::locale::tr("Exportieren …", "Export …")),
            )
            .clicked()
        {
            let ext = if self.hub.sheet { "xlsx" } else { "csv" };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(ext, &[ext])
                .set_file_name(if crate::locale::english() {
                    format!("Data.{ext}")
                } else {
                    format!("Daten.{ext}")
                })
                .save_file()
            {
                if !extension(&path, ext) || !model::local(&path) {
                    return Err(crate::locale::tr(
                        "Bitte einen lokalen Pfad mit passender Dateiendung wählen.",
                        "Choose a local path with the correct extension.",
                    )
                    .into());
                }
                let mut data = self.export_table(scope, tab)?;
                for row in std::iter::once(&mut data.columns).chain(data.rows.iter_mut()) {
                    let mut n = 0;
                    row.retain(|_| {
                        let keep = !self.hub.excluded.contains(&n);
                        n += 1;
                        keep
                    });
                }
                if self.hub.sheet {
                    xlsx::export(&data, &path)?
                } else {
                    import::export_csv(&data, &path)?
                }
                self.status = if crate::locale::english() {
                    format!("{count} rows exported")
                } else {
                    format!("{count} Zeilen exportiert")
                };
                self.hub.cancel();
            }
        }
        Ok(())
    }
}
