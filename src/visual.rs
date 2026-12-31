//! Custom views sharing the plot hit-test, tooltip and export path.
use super::*;

impl Plot<'_> {
    /// Paginate without creating thousands of widgets. Navigation is local
    /// to the current visual and never modifies a saved report.
    pub(super) fn pages(
        &mut self,
        ui: &egui::Ui,
        id: usize,
        rows: usize,
        columns: usize,
    ) -> (usize, usize) {
        let key = ui.id().with(("visual_pages", id));
        let extents = [
            self.data.len().div_ceil(rows).max(1),
            self.analysis.headers.len().div_ceil(columns).max(1),
        ];
        if extents == [1, 1] {
            if id != usize::MAX {
                ui.data_mut(|d| d.remove::<[usize; 2]>(key));
            }
            return (0, 0);
        }
        let mut page = if id == usize::MAX {
            [0usize; 2]
        } else {
            ui.data(|d| d.get_temp::<[usize; 2]>(key))
                .unwrap_or_default()
        };
        self.body.max.y -= 18.;
        let f = self.body.left_bottom() + vec2(0., 9.);
        let width = self.body.width() / if extents[1] > 1 { 2. } else { 1. };
        for i in 0..2 {
            if i == 1 && extents[1] == 1 {
                page[i] = 0;
                continue;
            }
            page[i] = page[i].min(extents[i] - 1);
            let start = f + vec2(i as f32 * width, 0.);
            let action = |dx: f32, sign: &str| {
                let pt = start + vec2(dx, 0.);
                let area = Rect::from_center_size(pt, vec2(20., 18.));
                let hot = self.over(area);
                if hot {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                label(
                    &self.p,
                    pt,
                    Align2::CENTER_CENTER,
                    sign,
                    14.,
                    if hot { INK } else { self.color },
                    18.,
                );
                hot && ui.input(|input| input.pointer.primary_clicked())
            };
            if action(10., "‹") {
                page[i] = page[i].saturating_sub(1);
            }
            if action(width - 10., "›") {
                page[i] = (page[i] + 1).min(extents[i] - 1);
            }
            let prefix = if width < 95. {
                ""
            } else if i == 0 {
                crate::locale::tr("Zeilen ", "Rows ")
            } else {
                crate::locale::tr("Spalten ", "Columns ")
            };
            label(
                &self.p,
                start + vec2(width / 2., 0.),
                Align2::CENTER_CENTER,
                &format!("{}{} / {}", prefix, page[i] + 1, extents[i]),
                10.,
                MUTED,
                width - 34.,
            );
        }
        if id != usize::MAX {
            ui.data_mut(|d| d.insert_temp(key, page));
        }
        (page[0] * rows, page[1] * columns)
    }
    pub(super) fn matrix(&mut self, ui: &egui::Ui, id: usize) -> Option<Mark> {
        if self.body.width() < 170. || self.body.height() < 72. {
            return self.message(crate::locale::tr("Vergrößern", "Enlarge visual"));
        }
        let n = (((self.body.height() - 40.) / 21.) as usize).max(1);
        let m = ((self.body.width() / 75.) as usize)
            .saturating_sub(2)
            .max(1);
        let (start, col) = self.pages(ui, id, n, m);
        let r = self.body;
        let shown = (self.analysis.headers.len() - col).min(m);
        let w = r.width() / (shown + 2) as f32;
        let h = ((r.height() - 1.) / (n + 1) as f32).min(27.);
        let mut hover = None;
        for j in 0..=n.min(self.data.len() - start) {
            let at = r.min + vec2(0., h * j as f32);
            let band = Rect::from_min_size(at, vec2(r.width(), h));
            if j == 0 || self.over(band) {
                self.p
                    .rect_filled(band, 2., self.color.gamma_multiply(0.13));
            } else if j % 2 == 0 {
                self.p.rect_filled(band, 0., SOFT);
            }
            let i = (start + j).saturating_sub(1);
            for k in 0..shown + 2 {
                let x = at + vec2(k as f32 * w, 0.);
                let mut color = INK;
                let text = if j == 0 {
                    if k == 0 {
                        crate::locale::tr("Zeile", "Row").into()
                    } else if k > shown {
                        crate::locale::tr("Gesamt", "Total").into()
                    } else {
                        self.analysis.headers[col + k - 1].clone()
                    }
                } else if k == 0 {
                    self.data[i].0.clone()
                } else {
                    let value = if k > shown {
                        Some(self.data[i].1)
                    } else {
                        self.analysis.matrix[i][col + k - 1]
                    };
                    if let Some(v) = value {
                        if self.threshold.is_some() || k > shown {
                            color = self.swatch(v);
                        }
                        self.fmt(v, true)
                    } else {
                        "–".into()
                    }
                };
                let (offset, align) = if k == 0 {
                    (4., Align2::LEFT_CENTER)
                } else {
                    (w - 4., Align2::RIGHT_CENTER)
                };
                label(
                    &self.p,
                    x + vec2(offset, h / 2.),
                    align,
                    &text,
                    11.,
                    color,
                    w - 8.,
                );
            }
            if j > 0 && self.over(band) {
                let field = ((self.pointer?.x - r.min.x) / w) as usize;
                let v = if field > 0 && field <= shown {
                    self.analysis.matrix[i][field + col - 1]
                } else {
                    Some(self.data[i].1)
                };
                if let Some(v) = v {
                    hover = Some(Mark::at(i, v));
                }
            }
        }
        hover
    }
    pub(super) fn slicer(
        &mut self,
        ui: &egui::Ui,
        id: usize,
        c: &Chart,
        filters: &[Filter],
    ) -> Option<Mark> {
        let cols = ((self.body.width() / 119.) as usize).clamp(1, 4);
        let rows = (((self.body.height() - 18.) / 27.) as usize).max(1);
        let (start, _) = self.pages(ui, id, rows * cols, 1);
        let w = self.body.width() / cols as f32;
        let mut hover = None;
        for (i, (s, v)) in self.data.iter().enumerate().skip(start).take(rows * cols) {
            let j = i - start;
            let at = self.body.min + vec2(w * (j % cols) as f32, 27. * (j / cols) as f32);
            let r = Rect::from_min_size(at, vec2(w - 4., 23.));
            let mark = Mark::at(i, *v);
            let selected = c
                .axis_filter(s.clone())
                .is_some_and(|f| filters.contains(&f));
            let hot = self.over(r);
            if hot {
                hover = Some(mark);
            }
            self.p.rect_filled(
                r,
                4.,
                if selected {
                    self.color
                } else if hot {
                    self.color.gamma_multiply(0.17)
                } else {
                    SOFT
                },
            );
            label(
                &self.p,
                r.left_center() + vec2(7., 0.),
                Align2::LEFT_CENTER,
                self.name(mark),
                11.5,
                if selected { contrast(self.color) } else { INK },
                w - 16.,
            );
        }
        hover
    }
    pub(super) fn map(&mut self, caption: &mut Option<String>) -> Option<Mark> {
        let n = self.limit(12000);
        let style = &self.design.map;
        let coords = &self.analysis.coords[..n.min(self.analysis.coords.len())];
        let (cx, cy, dx, dy) = map_extents(style.view, coords);
        let area = self.body;
        let scale = (area.width() / dx).min(area.height() / dy);
        let r = Rect::from_center_size(area.center(), vec2(dx, dy) * scale);
        let world = Rect::from_min_size(
            r.center() - vec2(cx + 180., 90. - cy) * scale,
            vec2(360., 180.) * scale,
        );
        let at = |lon: f64, lat: f64| world.min + vec2(lon as f32 + 180., 90. - lat as f32) * scale;
        let painter = self.p.with_clip_rect(r.intersect(self.p.clip_rect()));
        let bg = if style.night {
            Color32::from_rgb(27, 44, 58)
        } else {
            Color32::from_rgb(240, 247, 249)
        };
        let coast = if style.night {
            Color32::from_rgb(140, 179, 187)
        } else {
            Color32::from_rgb(133, 159, 166)
        };
        let grid = if style.night {
            Color32::from_rgb(51, 75, 89)
        } else {
            GRID
        };
        painter.rect_filled(r, 3, bg);
        if !style.no_grid {
            let step = if dx <= 20. {
                2
            } else if dx <= 90. {
                10
            } else {
                30
            };
            for lon in (-180..=180).step_by(step) {
                painter.line_segment(
                    [at(lon as f64, -90.), at(lon as f64, 90.)],
                    Stroke::new(0.6f32, grid),
                );
            }
            for lat in (-90..=90).step_by(step) {
                painter.line_segment(
                    [at(-180., lat as f64), at(180., lat as f64)],
                    Stroke::new(0.6f32, grid),
                );
            }
        }
        if !style.no_land {
            crate::atlas::paint(&painter, world, coast);
        }
        let mut hover = None;
        let radius = if style.radius == 0 {
            3.
        } else {
            style.radius as f32
        };
        let mut distance = (radius + 3.).max(7.);
        let visible = coords
            .iter()
            .enumerate()
            .filter_map(|(i, &(lon, lat))| {
                let p = at(lon, lat);
                r.contains(p).then_some((i, p, lon, lat))
            })
            .collect::<Vec<_>>();
        if style.layer > 0 {
            let cell = (radius * 4.).max(12.);
            let mut buckets = std::collections::BTreeMap::new();
            for (_, p, _, _) in &visible {
                let index = (*p - r.min) / cell;
                *buckets
                    .entry((index.x.floor() as i32, index.y.floor() as i32))
                    .or_insert(0usize) += 1;
            }
            let max = buckets.values().copied().max().unwrap_or(1) as f32;
            for ((x, y), count) in buckets {
                let strength = (count as f32 / max).sqrt();
                let color = Color32::from_rgb(240, (191. - strength * 121.) as u8, 47);
                let tile =
                    Rect::from_min_size(r.min + vec2(x as f32, y as f32) * cell, vec2(cell, cell))
                        .shrink(0.5);
                painter.rect_filled(tile, 2, color.gamma_multiply(0.13 + 0.69 * strength));
                if self.over(tile.intersect(r)) {
                    *caption = Some(
                        crate::locale::tr("Punkte in dieser Zelle", "Points in this cell").into(),
                    );
                    hover = Some(Mark {
                        index: None,
                        value: count as f64,
                        fraction: None,
                    });
                }
            }
        }
        if style.layer != 1 {
            for (i, p, lon, lat) in &visible {
                let d = self.pointer.map_or(f32::MAX, |m| m.distance(*p));
                if d < distance {
                    distance = d;
                    *caption = Some(format!(
                        "{} · {}°",
                        crate::locale::tr("Längengrad", "Longitude"),
                        number(*lon, false)
                    ));
                    hover = Some(Mark::at(*i, *lat));
                }
                painter.circle(
                    *p,
                    if d < radius + 3. { radius + 2. } else { radius },
                    self.color,
                    Stroke::new(0.8f32, Color32::WHITE),
                );
            }
        }
        if style.view > 0 && visible.len() != n {
            let count = format!("{} / {}", visible.len(), n);
            let area = Rect::from_min_size(r.left_top(), vec2(87f32.min(r.width()), 15.));
            painter.rect_filled(area, 1, bg);
            label(
                &painter,
                area.center(),
                Align2::CENTER_CENTER,
                &count,
                10.,
                coast,
                area.width(),
            );
        }
        hover
    }
}
fn map_extents(view: usize, coords: &[(f64, f64)]) -> (f32, f32, f32, f32) {
    match view {
        1 if !coords.is_empty() => {
            let mut lo = vec2(180., 90.);
            let mut hi = -lo;
            for &(lon, lat) in coords {
                let p = vec2(lon as f32, lat as f32);
                lo = lo.min(p);
                hi = hi.max(p);
            }
            let span = ((hi - lo) * 1.16).max(vec2(8., 6.)).min(vec2(360., 180.));
            let lim = vec2(180., 90.) - span / 2.;
            let center = ((lo + hi) / 2.).clamp(-lim, lim);
            (center.x, center.y, span.x, span.y)
        }
        2 => (14., 52., 64., 42.),
        3 => (10., 49., 18., 13.),
        4 => (-105., 45., 130., 80.),
        5 => (100., 35., 150., 110.),
        _ => (0., 0., 360., 180.),
    }
}
#[cfg(test)]
#[test]
fn offline_extents_fit_extreme_longitudes_and_a_single_point() {
    for points in [
        vec![(179., 89.)],
        vec![(-180., -90.), (180., 90.)],
        vec![(5., 47.), (11., 52.)],
    ] {
        let (x, y, w, h) = map_extents(1, &points);
        assert!(x.abs() + w / 2. <= 180. && y.abs() + h / 2. <= 90.);
        assert!(points.iter().all(
            |&(lon, lat)| (lon as f32 - x).abs() <= w / 2. && (lat as f32 - y).abs() <= h / 2.
        ));
    }
}
