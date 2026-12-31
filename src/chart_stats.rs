//! Statistical views operate on the same aggregated category series as the
//! other charts. An aggregate distribution bin never acts as a category.
use super::*;
use crate::locale::tr;

fn neutral_bar(p: &Painter, a: Pos2, b: Pos2, color: Color32, width: f32) {
    p.line_segment([a, b], Stroke::new(width, color));
}

fn unit(data: &[(String, f64)]) -> f64 {
    let max = data.iter().map(|v| v.1.abs()).fold(0., f64::max);
    if max == 0. {
        1.
    } else {
        max
    }
}
/// Least squares fit against equally spaced observation indices. Normalize
/// first so summing f64::MAX samples never produces infinite coordinates.
pub(super) fn fit(series: &[(String, f64)]) -> (f64, f64, Option<f64>) {
    if series.is_empty() {
        return (0., 0., None);
    }
    let u = unit(series);
    let len = series.len() as f64;
    let mid = (len - 1.) / 2.;
    let mean = series.iter().map(|d| d.1 / u).sum::<f64>() / len;
    let mut xx = 0.;
    let mut xy = 0.;
    for (i, d) in series.iter().enumerate() {
        let x = i as f64 - mid;
        xx += x * x;
        xy += x * (d.1 / u - mean);
    }
    let slope = if xx > 0. { xy / xx } else { 0. };
    let estimate = |x: f64| ((mean + (x - mid) * slope) * u).clamp(f64::MIN, f64::MAX);
    (
        estimate(0.),
        estimate(2. * mid),
        (series.len() > 1).then(|| estimate(len)),
    )
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let x = (sorted.len() - 1) as f64 * p;
    let frac = x.fract();
    sorted[x.floor() as usize] * (1. - frac) + sorted[x.ceil() as usize] * frac
}
fn frequencies(values: &[(String, f64)], cap: usize) -> (f64, f64, Vec<usize>) {
    let u = unit(values);
    let (a, b) = values
        .iter()
        .map(|v| v.1 / u)
        .fold((1f64, -1f64), |(a, b), v| (a.min(v), b.max(v)));
    let n = if b <= a {
        1
    } else {
        ((values.len() as f64).sqrt().ceil() as usize)
            .min(cap)
            .max(1)
    };
    let mut counts = vec![0; n];
    for (_, v) in values {
        let id = if n == 1 {
            0
        } else {
            ((v / u - a) / (b - a) * n as f64) as usize
        };
        counts[id.min(n - 1)] += 1;
    }
    (a, b, counts)
}

impl Plot<'_> {
    pub(super) fn special(
        &mut self,
        ui: &egui::Ui,
        id: usize,
        c: &Chart,
        caption: &mut Option<String>,
    ) -> Option<Mark> {
        match c.design.style {
            1 => self.histogram(caption),
            2 => self.boxplot(caption),
            3 => self.cells(ui, id, false),
            4 => self.pareto(caption),
            5 => self.radar(),
            6 => self.spark(),
            7 => self.calendar(ui, id),
            8 => self.cells(ui, id, true),
            9 => self.panels(ui, id, caption),
            10 => self.flows(caption),
            11 => self.schedule(ui, id, caption),
            _ => None,
        }
    }

    fn histogram(&self, caption: &mut Option<String>) -> Option<Mark> {
        let r = self.body;
        let u = unit(self.data);
        let (lo, hi, bins) = frequencies(self.data, ((r.width() / 24.) as usize).min(60));
        let high = *bins.iter().max()? as f32;
        let width = r.width() / bins.len() as f32;
        let bottom = r.bottom() - 17.;
        let mut hit = None;
        let edge = |i: usize| {
            self.fmt(
                (lo + (hi - lo) * i as f64 / bins.len() as f64).clamp(-1., 1.) * u,
                true,
            )
        };
        for (i, &n) in bins.iter().enumerate() {
            let col = Rect::from_min_max(
                pos2(
                    r.left() + i as f32 * width + 1.,
                    bottom - (r.height() - 32.) * n as f32 / high,
                ),
                pos2(r.left() + (i + 1) as f32 * width - 1., bottom),
            );
            let hot = self.over(col);
            self.p.rect_filled(
                col,
                2,
                if hot {
                    self.color.gamma_multiply(0.78)
                } else {
                    self.color
                },
            );
            if self.labels {
                label(
                    &self.p,
                    col.center_top() - vec2(0., 1.),
                    Align2::CENTER_BOTTOM,
                    &n.to_string(),
                    10.,
                    INK,
                    width - 2.,
                );
            }
            if hot {
                *caption = Some(format!(
                    "[{} … {}{}",
                    edge(i),
                    edge(i + 1),
                    if i + 1 == bins.len() { "]" } else { ")" }
                ));
                hit = Some(Mark {
                    index: None,
                    value: n as f64,
                    fraction: Some(n as f64 / self.data.len() as f64),
                });
            }
        }
        neutral_bar(
            &self.p,
            pos2(r.left(), bottom),
            pos2(r.right(), bottom),
            ZERO,
            1.,
        );
        label(
            &self.p,
            r.left_bottom(),
            Align2::LEFT_BOTTOM,
            &edge(0),
            11.,
            MUTED,
            r.width() / 2.,
        );
        label(
            &self.p,
            r.right_bottom(),
            Align2::RIGHT_BOTTOM,
            &edge(bins.len()),
            11.,
            MUTED,
            r.width() / 2.,
        );
        hit
    }
    fn boxplot(&self, caption: &mut Option<String>) -> Option<Mark> {
        let mut vals: Vec<_> = self.data.iter().map(|s| s.1).collect();
        vals.sort_by(f64::total_cmp);
        let q = [0., 0.25, 0.5, 0.75, 1.].map(|p| percentile(&vals, p));
        let r = self.body;
        let scale = Scale::new([q[0], q[4]].into_iter(), 5, false);
        let xs = q.map(|v| r.left() + 10. + (r.width() - 20.) * scale.at(v));
        let (y, h) = (r.center().y, (r.height() / 5.).min(45.));
        neutral_bar(&self.p, pos2(xs[0], y), pos2(xs[4], y), MUTED, 1.);
        self.p.rect_filled(
            Rect::from_min_max(pos2(xs[1], y - h), pos2(xs[3], y + h)),
            2,
            self.color.gamma_multiply(0.28),
        );
        let mut nearest = 10.;
        let mut hit = None;
        for (i, &x) in xs.iter().enumerate() {
            let dot = pos2(x, y);
            let half = if i == 0 || i == 4 { h * 0.52 } else { h };
            let cap = vec2(0., half);
            neutral_bar(
                &self.p,
                dot - cap,
                dot + cap,
                self.color,
                if i == 2 { 3. } else { 1.5 },
            );
            if self.labels {
                let anchor = if i % 2 == 0 {
                    pos2(x, y + h + 2.)
                } else {
                    pos2(x, y - h - 2.)
                };
                let align = if i % 2 == 0 {
                    Align2::CENTER_TOP
                } else {
                    Align2::CENTER_BOTTOM
                };
                let max_width = r.width() / 5.;
                let mut anchor = anchor;
                anchor.x = anchor
                    .x
                    .clamp(r.left() + max_width / 2., r.right() - max_width / 2.);
                if i < 2 || x - xs[i - 2] > max_width {
                    label(
                        &self.p,
                        anchor,
                        align,
                        &self.fmt(q[i], true),
                        10.,
                        INK,
                        max_width,
                    );
                }
            }
            if let Some(at) = self.pointer {
                if (at.x - x).abs() < nearest {
                    nearest = (at.x - x).abs();
                    *caption = Some(["Min", "Q1", "Median", "Q3", "Max"][i].into());
                    hit = Some(Mark {
                        index: None,
                        value: q[i],
                        fraction: None,
                    });
                }
            }
        }
        hit
    }
    fn cells(&mut self, ui: &egui::Ui, id: usize, bubbles: bool) -> Option<Mark> {
        let r = self.body;
        let across = ((r.width() / 74.) as usize).max(1);
        let deep = (((r.height() - 18.) / if bubbles { 68. } else { 40. }) as usize).max(1);
        let max = unit(self.data);
        self.show_page(ui, id, across * deep);
        let r = self.body;
        let cols = across.min(self.data.len());
        let rows = self.data.len().div_ceil(cols);
        let size = r.size() / vec2(cols as f32, rows as f32);
        let mut hit = None;
        for (i, (name, v)) in self.data.iter().enumerate() {
            let cell = Rect::from_min_size(
                r.min + size * vec2((i % cols) as f32, (i / cols) as f32),
                size,
            )
            .shrink(1.5);
            let t = (v.abs() / max) as f32;
            let col = if *v < 0. {
                Color32::from_rgb(180, 63, 59)
            } else {
                self.swatch(*v)
            };
            let hot = self.over(cell);
            let top = if bubbles {
                let center = cell.center() - vec2(0., 6.);
                let radius = ((cell.height() - 16.).min(cell.width()) * 0.5 * t.sqrt()).max(0.);
                self.p.circle_filled(
                    center,
                    radius,
                    col.gamma_multiply(if hot { 0.45 } else { 0.28 }),
                );
                label(
                    &self.p,
                    cell.center_bottom(),
                    Align2::CENTER_BOTTOM,
                    name,
                    10.,
                    MUTED,
                    cell.width(),
                );
                center
            } else {
                let fill = col.gamma_multiply((0.08 + 0.9 * t) * if hot { 0.72 } else { 1. });
                self.p.rect_filled(cell, 3, fill);
                let fg = contrast(col);
                let fg = if t < 0.7 || hot { INK } else { fg };
                label(
                    &self.p,
                    cell.center() - vec2(0., 7.),
                    Align2::CENTER_CENTER,
                    name,
                    10.,
                    fg,
                    cell.width() - 3.,
                );
                if self.labels {
                    label(
                        &self.p,
                        cell.center() + vec2(0., 7.),
                        Align2::CENTER_CENTER,
                        &self.fmt(*v, true),
                        11.,
                        fg,
                        cell.width() - 4.,
                    );
                }
                if hot {
                    hit = Some(Mark::at(i, *v));
                }
                continue;
            };
            if self.labels {
                label(
                    &self.p,
                    top,
                    Align2::CENTER_CENTER,
                    &self.fmt(*v, true),
                    11.,
                    INK,
                    cell.width() - 2.,
                );
            }
            if hot {
                hit = Some(Mark::at(i, *v));
            }
        }
        hit
    }
    fn pareto(&mut self, caption: &mut Option<String>) -> Option<Mark> {
        if self.data.iter().any(|d| d.1 < 0.) || self.data.iter().all(|d| d.1 == 0.) {
            return self.message(tr(
                "Positive Werte erforderlich",
                "Positive values required",
            ));
        }
        let u = unit(self.data);
        let sum = self.data.iter().map(|d| d.1 / u).sum::<f64>();
        let mut order: Vec<_> = (0..self.data.len()).collect();
        let cap = (self.body.width() / 20.) as usize;
        let n = self.limit(cap);
        let cmp =
            |&a: &usize, &b: &usize| self.data[b].1.total_cmp(&self.data[a].1).then(a.cmp(&b));
        if order.len() > n {
            order.select_nth_unstable_by(n, cmp);
            order.truncate(n);
        }
        order.sort_by(cmp);
        let r = self.body;
        let dx = r.width() / n as f32;
        let bottom = r.bottom() - 14.;
        let height = (r.height() - 27.).max(1.);
        let mut cum = 0.;
        let mut hit = None;
        let mut last = None;
        let mut points = vec![];
        for (j, &i) in order.iter().enumerate() {
            let (s, v) = &self.data[i];
            let x = r.left() + dx * (j as f32 + 0.5);
            cum += *v / u / sum;
            let col = Rect::from_min_max(
                pos2(x - dx * 0.38, bottom - height * (*v / u) as f32),
                pos2(x + dx * 0.38, bottom),
            );
            self.p.rect_filled(col, 2, self.color);
            points.push(pos2(x, bottom - height * cum as f32));
            label(
                &self.p,
                pos2(x, r.bottom()),
                Align2::CENTER_BOTTOM,
                s,
                10.,
                MUTED,
                dx - 2.,
            );
            if self
                .pointer
                .is_some_and(|p| (p.x - x).abs() < dx / 2. && r.contains(p))
            {
                *caption = Some(format!("{} · {}", s, tr("kumuliert", "cumulative")));
                hit = Some(Mark {
                    index: Some(i),
                    value: *v,
                    fraction: Some(cum),
                });
            }
        }
        let line = Color32::from_rgb(202, 109, 36);
        for point in points {
            if let Some(prev) = last {
                neutral_bar(&self.p, prev, point, line, 2.);
            }
            self.p
                .circle(point, 3., line, Stroke::new(1f32, Color32::WHITE));
            last = Some(point);
        }
        label(
            &self.p,
            r.right_top(),
            Align2::RIGHT_TOP,
            &share_label(cum),
            10.,
            line,
            r.width() / 2.,
        );
        hit
    }
    fn radar(&self) -> Option<Mark> {
        if !(3..=24).contains(&self.data.len()) || self.data.iter().any(|d| d.1 < 0.) {
            return self.message(tr(
                "3 bis 24 Kategorien ab null",
                "3–24 non-negative categories",
            ));
        }
        let r = self.body;
        let radius = ((r.width() - 54.).min(r.height() - 31.) * 0.5).max(5.);
        let mid = r.center();
        let u = unit(self.data);
        let mut hit = None;
        let mut points = Vec::new();
        for ring in [0.25, 0.5, 0.75, 1.] {
            self.p
                .circle_stroke(mid, radius * ring, Stroke::new(1f32, GRID));
        }
        for (i, (name, v)) in self.data.iter().enumerate() {
            let angle = TAU * i as f32 / self.data.len() as f32 - FRAC_PI_2;
            let spoke = vec2(angle.cos(), angle.sin());
            let point = mid + spoke * (radius * (*v / u) as f32);
            points.push(point);
            neutral_bar(&self.p, mid, mid + spoke * radius, GRID, 1.);
            let at = mid + spoke * (radius + 9.);
            label(
                &self.p,
                at,
                Align2::CENTER_CENTER,
                name,
                10.,
                MUTED,
                (r.right() - at.x).min(at.x - r.left()) * 2.,
            );
            self.p.circle_filled(point, 3., self.color);
            if self.pointer.is_some_and(|p| p.distance(point) < 8.) {
                hit = Some(Mark::at(i, *v));
            }
        }
        // Consecutive zero values project to the same point. A closed polyline
        // with degenerate edges produces NaN normals in the tessellator.
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            if a.distance(b) > 0.01 {
                neutral_bar(&self.p, a, b, self.color, 2.);
            }
        }
        hit
    }
    fn spark(&self) -> Option<Mark> {
        let n = self.data.len();
        if n > 100_000 {
            return self.message(tr(
                "Bitte auf 100.000 Punkte filtern",
                "Filter to 100,000 points",
            ));
        }
        let r = self.body.shrink(5.);
        let sy = Scale::new(self.data.iter().map(|d| d.1), 5, false);
        let at = |i: usize| {
            pos2(
                r.left() + r.width() * i as f32 / n.saturating_sub(1).max(1) as f32,
                r.bottom() - r.height() * sy.at(self.data[i].1),
            )
        };
        if n > 1 {
            self.p.add(Shape::line(
                (0..n).map(at).collect(),
                Stroke::new(2f32, self.color),
            ));
        }
        self.p.circle_filled(at(n - 1), 3.5, self.color);
        let p = self.pointer?;
        let i = (((p.x - r.left()) / r.width()).clamp(0., 1.) * (n - 1) as f32).round() as usize;
        self.p.circle_filled(at(i), 4., INK);
        Some(Mark::at(i, self.data[i].1))
    }

    fn calendar(&self, ui: &egui::Ui, id: usize) -> Option<Mark> {
        // Use the canonical ISO day for the weekday and original index for selection.
        if self.body.height() < 142. || self.body.width() < 175. {
            return self.message(tr("Vergrößern", "Enlarge visual"));
        }
        let mut months = std::collections::BTreeMap::<String, [Option<usize>; 31]>::new();
        for (i, (s, _)) in self.data.iter().enumerate() {
            let Some(day) = crate::model::date_label(s, 4) else {
                return self.message(tr("Tageswerte erforderlich", "Daily dates required"));
            };
            let d = day[8..].parse::<usize>().ok()? - 1;
            if months.entry(day[..7].to_string()).or_insert([None; 31])[d]
                .replace(i)
                .is_some()
            {
                return self.message(tr("Achse nach Tag gruppieren", "Group the axis by day"));
            }
        }
        let key = ui.id().with(("calendar", id));
        let mut page = if id == usize::MAX {
            0
        } else {
            ui.data(|d| d.get_temp::<usize>(key))
                .unwrap_or_default()
                .min(months.len() - 1)
        };
        let r = self.body;
        if months.len() > 1 {
            for (right, s) in [(false, "‹"), (true, "›")] {
                let center = pos2(
                    if right {
                        r.right() - 11.
                    } else {
                        r.left() + 11.
                    },
                    r.top() + 9.,
                );
                label(
                    &self.p,
                    center,
                    Align2::CENTER_CENTER,
                    s,
                    16.,
                    self.color,
                    22.,
                );
                if self.over(Rect::from_center_size(center, vec2(23., 18.)))
                    && ui.input(|k| k.pointer.primary_clicked())
                {
                    page = if right {
                        (page + 1).min(months.len() - 1)
                    } else {
                        page.saturating_sub(1)
                    };
                }
            }
        }
        if id != usize::MAX {
            ui.data_mut(|d| d.insert_temp(key, page));
        }
        let (month, days) = months.iter().nth(page)?;
        let caption = if months.len() > 1 {
            format!("{month}  ·  {} / {}", page + 1, months.len())
        } else {
            month.clone()
        };
        label(
            &self.p,
            r.center_top(),
            Align2::CENTER_TOP,
            &caption,
            12.,
            INK,
            r.width() - 43.,
        );
        let y = month[..4].parse::<i32>().ok()?;
        let m = month[5..].parse::<i32>().ok()?;
        let first = weekday(y, m);
        let width = r.width() / 7.;
        let height = (r.height() - 34.) / 6.;
        let u = unit(self.data);
        let mut hit = None;
        for (index, day) in tr("Mo Di Mi Do Fr Sa So", "Mo Tu We Th Fr Sa Su")
            .split_whitespace()
            .enumerate()
        {
            label(
                &self.p,
                pos2(r.left() + (index as f32 + 0.5) * width, r.top() + 19.),
                Align2::CENTER_TOP,
                day,
                10.,
                MUTED,
                width,
            );
        }
        for (i, index) in days.iter().enumerate() {
            let slot = first + i;
            let cell = Rect::from_min_size(
                r.min + vec2((slot % 7) as f32 * width, 34. + (slot / 7) as f32 * height),
                vec2(width, height),
            )
            .shrink(1.);
            if let Some(j) = *index {
                let v = self.data[j].1;
                let fill = if v < 0. {
                    Color32::from_rgb(180, 63, 59)
                } else {
                    self.color
                };
                let opacity = 0.1 + 0.9 * (v.abs() / u) as f32;
                self.p.rect_filled(cell, 2, fill.gamma_multiply(opacity));
                if self.over(cell) {
                    hit = Some(Mark::at(j, v));
                }
                let ink = if opacity > 0.72 { contrast(fill) } else { INK };
                label(
                    &self.p,
                    cell.center(),
                    Align2::CENTER_CENTER,
                    &(i + 1).to_string(),
                    10.,
                    ink,
                    width - 3.,
                );
            } else if crate::model::date_label(&format!("{month}-{:02}", i + 1), 4).is_some() {
                self.p.rect_filled(cell, 2, SOFT);
                label(
                    &self.p,
                    cell.center(),
                    Align2::CENTER_CENTER,
                    &(i + 1).to_string(),
                    10.,
                    MUTED,
                    width - 3.,
                );
            }
        }
        hit
    }
    fn panels(&mut self, ui: &egui::Ui, id: usize, caption: &mut Option<String>) -> Option<Mark> {
        let rows = self.data.len();
        let cols = self.analysis.headers.len();
        if cols == 0 || rows != self.analysis.matrix.len() {
            return self.message(tr("Spaltenfeld wählen", "Select column field"));
        }
        if self.body.width() < 118. || self.body.height() < 91. {
            return self.message(tr("Vergrößern", "Enlarge visual"));
        }
        let across = ((self.body.width() / 120.) as usize).max(1).min(cols);
        let deep = (((self.body.height() - 18.) / 86.) as usize).max(1);
        let per = deep * across;
        let l = ((self.body.width() / across as f32 - 8.) / 6.) as usize;
        let capacity = l.max(1);
        let (start, first) = self.pages(ui, id, capacity, per);
        let n = capacity.min(rows - start);
        let r = self.body;
        let size = r.size() / vec2(across as f32, per.min(cols - first).div_ceil(across) as f32);
        let mut hit = None;
        let scale = Scale::new(
            self.analysis.matrix.iter().flatten().flatten().copied(),
            4,
            true,
        );
        for col in first..(first + per).min(cols) {
            let j = col - first;
            let panel = Rect::from_min_size(
                r.min + size * vec2((j % across) as f32, (j / across) as f32),
                size,
            )
            .shrink(2.);
            self.p.rect_filled(panel, 3, SOFT);
            let name = &self.analysis.headers[col];
            label(
                &self.p,
                panel.center_top() + vec2(0., 2.),
                Align2::CENTER_TOP,
                name,
                11.,
                INK,
                panel.width() - 4.,
            );
            let plot = Rect::from_min_max(panel.min + vec2(3., 21.), panel.max - vec2(3., 5.));
            let y = |v| plot.bottom() - scale.at(v) * plot.height();
            let step = plot.width() / n as f32;
            neutral_bar(
                &self.p,
                pos2(plot.left(), y(0.)),
                pos2(plot.right(), y(0.)),
                ZERO,
                1.,
            );
            for i in start..start + n {
                let Some(v) = self.analysis.matrix[i].get(col).copied().flatten() else {
                    continue;
                };
                let x = plot.left() + (i - start) as f32 * step;
                let bar =
                    Rect::from_two_pos(pos2(x + 0.12 * step, y(0.)), pos2(x + 0.88 * step, y(v)));
                self.p.rect_filled(bar, 1, palette(col, self.color));
                if self.over(bar.expand(1.)) {
                    hit = Some(Mark::at(i, v));
                    *caption = Some(format!("{} · {name}", self.data[i].0));
                }
            }
        }
        hit
    }
    fn flows(&self, caption: &mut Option<String>) -> Option<Mark> {
        let cols = self.analysis.headers.len();
        let rows = self.data.len();
        let r = self.body;
        if rows == 0 || cols == 0 || rows != self.analysis.matrix.len() {
            return self.message(tr("Zielspalte wählen", "Choose target field"));
        }
        if rows.max(cols) > 24 || r.height() / (rows.max(cols) as f32) < 14. || r.width() < 160. {
            return self.message(tr(
                "Vergrößern oder auf je 24 Gruppen filtern",
                "Enlarge or filter to 24 nodes per side",
            ));
        }
        let mut from = vec![0.; rows];
        let mut to = vec![0.; cols];
        let mut sum = 0.;
        let largest = self
            .analysis
            .matrix
            .iter()
            .flatten()
            .flatten()
            .copied()
            .fold(0., f64::max);
        if largest == 0.
            || self
                .analysis
                .matrix
                .iter()
                .flatten()
                .flatten()
                .any(|&v| v < 0.)
        {
            return self.message(tr(
                "Positive Werte erforderlich",
                "Positive values required",
            ));
        }
        for (i, values) in self.analysis.matrix.iter().enumerate() {
            for (j, &v) in values.iter().take(cols).enumerate() {
                let v = v.unwrap_or_default() / largest;
                sum += v;
                from[i] += v;
                to[j] += v;
            }
        }
        let gap = 12.;
        let map = (r.height() - gap * rows.max(cols) as f32) / sum as f32;
        let pad = (r.width() * 0.26).min(100.);
        let x1 = r.left() + pad;
        let x2 = r.right() - pad;
        let positions = |weights: &[f64], left: bool| {
            let mut y = r.center().y - (sum as f32 * map + gap * (weights.len() - 1) as f32) / 2.;
            weights
                .iter()
                .enumerate()
                .map(|(i, &weight)| {
                    let top = y;
                    let h = weight as f32 * map;
                    let x = if left { x1 } else { x2 };
                    let name = if left {
                        &self.data[i].0
                    } else {
                        &self.analysis.headers[i]
                    };
                    let side = if left { -1. } else { 1. };
                    let align = if left {
                        Align2::RIGHT_CENTER
                    } else {
                        Align2::LEFT_CENTER
                    };
                    label(
                        &self.p,
                        pos2(x + side * 7., top + h / 2.),
                        align,
                        name,
                        10.,
                        INK,
                        pad - 8.,
                    );
                    self.p.rect_filled(
                        Rect::from_two_pos(pos2(x, top), pos2(x + side * 5., top + h)),
                        1,
                        palette(i, self.color),
                    );
                    y = top + h + gap;
                    top
                })
                .collect::<Vec<_>>()
        };
        let mut left = positions(&from, true);
        let mut right = positions(&to, false);
        let mut hit = None;
        for (i, values) in self.analysis.matrix.iter().enumerate() {
            for (j, &entry) in values.iter().take(cols).enumerate() {
                let Some(value) = entry.filter(|&v| v > 0.) else {
                    continue;
                };
                let thickness = (value / largest) as f32 * map;
                let y = |t: f32| left[i] + (right[j] - left[i]) * (3. - 2. * t) * t * t;
                let hot = self.pointer.is_some_and(|p| {
                    let t = (p.x - x1) / (x2 - x1);
                    (0.0..=1.0).contains(&t) && (0.0..=thickness).contains(&(p.y - y(t)))
                });
                let color = palette(i, self.color).gamma_multiply(if hot { 0.87 } else { 0.42 });
                let mut mesh = egui::epaint::Mesh::default();
                for k in 0..=24u32 {
                    let t = k as f32 / 24.;
                    let point = pos2(x1 + (x2 - x1) * t, y(t));
                    mesh.colored_vertex(point, color);
                    mesh.colored_vertex(point + vec2(0., thickness), color);
                    if k > 0 {
                        let a = 2 * k;
                        mesh.add_triangle(a - 2, a - 1, a);
                        mesh.add_triangle(a, a - 1, a + 1);
                    }
                }
                self.p.add(Shape::mesh(mesh));
                if hot {
                    hit = Some(Mark::at(i, value));
                    *caption = Some(format!("{} → {}", self.data[i].0, self.analysis.headers[j]));
                }
                left[i] += thickness;
                right[j] += thickness;
            }
        }
        hit
    }
    fn schedule(&mut self, ui: &egui::Ui, id: usize, caption: &mut Option<String>) -> Option<Mark> {
        if self.body.width() < 140. || self.body.height() < 86. {
            return self.message(tr("Vergrößern", "Enlarge visual"));
        }
        let ends = &self.analysis.line;
        if ends.len() != self.data.len()
            || ends
                .iter()
                .zip(self.data)
                .any(|(end, (_, start))| end.is_none_or(|v| !v.is_finite() || v < *start))
        {
            return self.message(tr(
                "Endwert muss ab Startwert liegen",
                "End must be at or after start",
            ));
        }
        let scale = Scale::new(
            self.data
                .iter()
                .map(|d| d.1)
                .chain(ends.iter().flatten().copied()),
            (self.body.width() / 80.) as usize,
            false,
        );
        let start = self.show_page(ui, id, (((self.body.height() - 36.) / 23.) as usize).max(1));
        let r = self.body;
        let gutter = (r.width() * 0.3).min(126.);
        let h = ((r.height() - 18.) / self.data.len() as f32).min(38.);
        let x = |t| r.left() + gutter + (r.width() - gutter - 12.) * t;
        for (t, v) in scale.ticks() {
            let a = pos2(x(t), r.top() + 15.);
            neutral_bar(&self.p, a, pos2(x(t), r.bottom()), GRID, 1.);
            label(
                &self.p,
                a - vec2(0., 3.),
                Align2::CENTER_BOTTOM,
                &self.fmt(v, true),
                10.,
                MUTED,
                48.,
            );
        }
        let mut hit = None;
        for (i, (name, v)) in self.data.iter().enumerate() {
            let y = r.top() + 18. + (i as f32 + 0.5) * h;
            let to = ends[start + i]?;
            label(
                &self.p,
                pos2(r.left(), y),
                Align2::LEFT_CENTER,
                name,
                10.,
                INK,
                gutter - 4.,
            );
            let a = x(scale.at(*v));
            let b = x(scale.at(to)).max(a + 2.);
            let bar = Rect::from_two_pos(pos2(a, y - h * 0.30), pos2(b, y + h * 0.30));
            self.p.rect_filled(bar, 3, self.swatch(*v));
            if self.over(bar.expand(1.)) {
                hit = Some(Mark::at(i, to - *v));
                *caption = Some(format!(
                    "{name} · {} – {}",
                    self.fmt(*v, true),
                    self.fmt(to, true)
                ));
            }
        }
        hit
    }
}
// Monday = 0 for the first of a Gregorian month.
fn weekday(year: i32, month: i32) -> usize {
    let y = year - i32::from(month < 3);
    (y + y / 4 - y / 100 + y / 400 + [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][month as usize - 1])
        .rem_euclid(7) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designer::STYLES;
    #[test]
    fn distribution_counts_and_quartiles_are_based_on_all_values() {
        let values = [-10., -5., 0., 5., 10.];
        assert_eq!(percentile(&values, 0.25), -5.);
        assert_eq!(percentile(&values[..4], 0.5), -2.5);
        let sample: Vec<_> = values.into_iter().map(|n| (String::new(), n)).collect();
        let (lo, hi, counts) = frequencies(&sample, 2);
        assert_eq!((lo, hi), (-1., 1.));
        assert_eq!(counts, [2, 3]);
        assert_eq!(frequencies(&vec![("a".into(), 9.); 31], 7).2, [31]);
    }
    #[test]
    fn trend_normalizes_extremes_and_uses_equal_spacing() {
        let data = vec![("A".into(), -2.), ("B".into(), 1.), ("C".into(), 4.)];
        assert_eq!(fit(&data), (-2., 4., Some(7.)));
        assert_eq!(fit(&data[..1]), (-2., -2., None));
        let (a, b, c) = fit(&[("a".into(), -f64::MAX), ("b".into(), f64::MAX)]);
        assert!(a.is_finite() && b.is_finite() && c.unwrap().is_finite());
    }
    #[test]
    fn gregorian_weekday_handles_leap_years() {
        assert_eq!(weekday(2024, 1), 0);
        assert_eq!(weekday(2024, 3), 4);
        assert_eq!(weekday(1900, 3), 3);
        assert_eq!(weekday(2000, 1), 5);
    }
    #[test]
    fn chart_gallery_and_trends_survive_large_ranges_and_resize() {
        let ctx = egui::Context::default();
        for size in [vec2(91., 65.), vec2(129., 90.), vec2(515., 245.)] {
            for u in [0., 1., -5., f64::MAX, f64::from_bits(1)] {
                let data: Vec<_> = (1..=6)
                    .map(|i| {
                        (
                            format!("2024-02-{i:02}"),
                            if i == 3 { 0. } else { u / i as f64 },
                        )
                    })
                    .collect();
                let analysis = Analysis {
                    matrix: vec![vec![Some(u), Some(u / 2.), Some(u / 3.)]; data.len()],
                    line: vec![Some(u); data.len()],
                    headers: vec!["A".into(), "B".into(), "C".into()],
                    ..Default::default()
                };
                let rect = Rect::from_min_size(pos2(20., 20.), size);
                for style in 0..STYLES.len() {
                    let frame = ctx.run(egui::RawInput::default(), |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let mut c = Chart::new(Kind::Column, 0, None, 0);
                            c.design.style = style;
                            if style == 0 {
                                c.design.trend = true;
                                c.design.average = true;
                                c.design.reference = Some(-u);
                            }
                            draw_visual(
                                ui,
                                rect,
                                &c,
                                &data,
                                &analysis,
                                VisualInput {
                                    id: style,
                                    hovered: true,
                                },
                                &[],
                            );
                        });
                    });
                    for prim in ctx.tessellate(frame.shapes, frame.pixels_per_point) {
                        if let egui::epaint::Primitive::Mesh(m) = prim.primitive {
                            assert!(
                                m.vertices.iter().all(|v| v.pos.is_finite()),
                                "style {style} {size:?} {u:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}
