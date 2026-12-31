//! Dynamic visuals share the filtered analysis and the canvas export path.
use super::*;
use crate::locale::tr;

const LOSS: Color32 = Color32::from_rgb(193, 69, 49);
const TOTAL: Color32 = Color32::from_rgb(44, 66, 94);
const TARGET: Color32 = Color32::from_rgb(189, 111, 12);

fn legend_name(s: &str) -> &str {
    if s.trim().is_empty() {
        tr("(Leer)", "(Blank)")
    } else {
        s
    }
}

fn value_y(r: Rect, scale: &Scale, v: f64) -> f32 {
    r.bottom() - r.height() * scale.at(v)
}

impl Plot<'_> {
    fn plot_grid(&self, scale: &Scale, percent: bool) -> Rect {
        let w = (self.body.width() * 0.21).min(70.);
        let r = Rect::from_min_max(self.body.min + vec2(w, 7.), self.body.max - vec2(2., 21.));
        for (f, v) in scale.ticks() {
            let y = r.bottom() - f * r.height();
            self.p.line_segment(
                [pos2(r.left(), y), pos2(r.right(), y)],
                Stroke::new(1_f32, if v == 0. { ZERO } else { GRID }),
            );
            let text = if percent {
                share_label(v / 100.)
            } else {
                self.fmt(v, true)
            };
            label(
                &self.p,
                pos2(r.left() - 5., y),
                Align2::RIGHT_CENTER,
                &text,
                10.,
                MUTED,
                w - 5.,
            );
        }
        r
    }

    fn segment(&self, x: f32, width: f32, y0: f32, y1: f32, color: Color32, text: &str) -> bool {
        let r = Rect::from_center_size(
            pos2(x, (y0 + y1) / 2.),
            vec2(width, (y1 - y0).abs().max(1.)),
        );
        let hot = self.over(r);
        self.p.rect_filled(
            r,
            0.,
            if hot {
                color.gamma_multiply(0.82)
            } else {
                color
            },
        );
        if self.labels && r.height() >= 14. && measure(&self.p, text, 10.) + 4. <= width {
            label(
                &self.p,
                r.center(),
                Align2::CENTER_CENTER,
                text,
                10.,
                contrast(color),
                width - 2.,
            );
        }
        hot
    }

    pub(super) fn waterfall(
        &mut self,
        ui: &egui::Ui,
        id: usize,
        caption: &mut Option<String>,
    ) -> Option<Mark> {
        if self.body.width() < 142. || self.body.height() < 92. {
            return self.message(tr("Vergrößern", "Enlarge visual"));
        }
        let count = ((self.body.width() * 0.79 / 32.) as usize)
            .saturating_sub(2)
            .max(1);
        let (start, _) = self.pages(ui, id, count, usize::MAX);
        let end = (start + count).min(self.data.len());
        // Carry the running balance between pages. Synthetic bars never
        // supply a category ID, even if a real row shares the same name.
        let mut running: f64 = self.data[..start].iter().map(|d| d.1).sum();
        let mut bars = Vec::with_capacity(end - start + 2);
        if start > 0 {
            bars.push((None, 0., running, running, tr("Übertrag", "Carry"), TOTAL));
        }
        for i in start..end {
            let delta = self.data[i].1;
            let from = running;
            running += delta;
            if !running.is_finite() {
                return self.message(tr("Zahlenbereich überschritten", "Numeric overflow"));
            }
            let name = self.name(Mark::at(i, delta));
            bars.push((
                Some(i),
                from,
                running,
                delta,
                name,
                if delta < 0. { LOSS } else { self.color },
            ));
        }
        let total = if end == self.data.len() {
            tr("Gesamt", "Total")
        } else {
            tr("Zwischensumme", "Subtotal")
        };
        bars.push((None, 0., running, running, total, TOTAL));
        let scale = Scale::new(
            bars.iter().map(|b| b.2),
            ((self.body.height() - 28.) / 22.) as usize,
            true,
        );
        let r = self.plot_grid(&scale, false);
        let step = r.width() / bars.len() as f32;
        let width = (step * 0.68).min(96.);
        let mut hover = None;
        for (j, &(index, from, to, value, name, color)) in bars.iter().enumerate() {
            let x = r.left() + (j as f32 + 0.5) * step;
            let y = value_y(r, &scale, to);
            if j + 1 < bars.len() {
                self.p.line_segment(
                    [pos2(x + width / 2., y), pos2(x + step - width / 2., y)],
                    Stroke::new(1_f32, ZERO),
                );
            }
            if self.segment(
                x,
                width,
                value_y(r, &scale, from),
                y,
                color,
                &self.fmt(value, true),
            ) {
                *caption = Some(format!(
                    "{} · {} {}",
                    name.chars().take(100).collect::<String>(),
                    tr("Stand", "Balance"),
                    self.fmt(to, false)
                ));
                hover = Some(Mark {
                    index,
                    value,
                    fraction: None,
                });
            }
            label(
                &self.p,
                pos2(x, r.bottom() + 11.),
                Align2::CENTER_CENTER,
                name,
                10.,
                if index.is_none() { TOTAL } else { MUTED },
                step - 2.,
            );
        }
        hover
    }

    pub(super) fn stacked(
        &mut self,
        ui: &egui::Ui,
        id: usize,
        percent: bool,
        caption: &mut Option<String>,
    ) -> Option<Mark> {
        let cols = self.analysis.headers.len();
        if cols == 0 || self.analysis.matrix.len() != self.data.len() {
            return self.message(tr("Legende wählen", "Select a legend"));
        }
        if self.body.width() < 142. || self.body.height() < 108. {
            return self.message(tr("Vergrößern", "Enlarge visual"));
        }
        let count = (self.body.width() * 0.79 / 29.) as usize;
        let (start, _) = self.pages(ui, id, count, cols);
        let end = (start + count).min(self.data.len());
        let shown = ((self.body.width() / 57.) as usize).min(cols);
        let step = (self.body.width() - if shown < cols { 28. } else { 0. }) / shown as f32;
        for (j, title) in self.analysis.headers.iter().take(shown).enumerate() {
            let origin = self.body.min + vec2(step * j as f32, 7.);
            self.p
                .circle_filled(origin + vec2(5., 0.), 4., palette(j, self.color));
            label(
                &self.p,
                origin + vec2(13., 0.),
                Align2::LEFT_CENTER,
                legend_name(title),
                10.5,
                INK,
                step - 15.,
            );
        }
        if shown < cols {
            label(
                &self.p,
                self.body.right_top() + vec2(0., 7.),
                Align2::RIGHT_CENTER,
                &format!("+{}", cols - shown),
                10.,
                MUTED,
                28.,
            );
        }
        self.body.min.y += 19.;
        let scale = if percent {
            Scale::new(
                std::iter::once(100.),
                if self.body.height() > 112. { 4 } else { 2 },
                true,
            )
        } else {
            let ends = self.analysis.matrix[start..end].iter().flat_map(|row| {
                let mut limits = [0., 0.];
                for &v in row.iter().flatten() {
                    limits[usize::from(v >= 0.)] += v;
                }
                limits
            });
            Scale::new(ends, ((self.body.height() - 28.) / 21.) as usize, true)
        };
        let r = self.plot_grid(&scale, percent);
        let step = r.width() / (end - start) as f32;
        let mut hover = None;
        for i in start..end {
            let x = r.left() + step * ((i - start) as f32 + 0.5);
            let sum = self.data[i].1;
            let name = self.name(Mark::at(i, sum));
            label(
                &self.p,
                pos2(x, r.bottom() + 11.),
                Align2::CENTER_CENTER,
                name,
                10.,
                MUTED,
                step - 2.,
            );
            if percent && sum <= 0. {
                continue;
            }
            let mut offsets = [0., 0.];
            for (j, cell) in self.analysis.matrix[i].iter().enumerate() {
                let Some(v) = *cell else { continue };
                if v == 0. {
                    continue;
                }
                let fraction = percent.then(|| v / sum);
                let text = if let Some(part) = fraction {
                    share_label(part)
                } else {
                    self.fmt(v, true)
                };
                let offset = &mut offsets[usize::from(v >= 0.)];
                let base = *offset;
                *offset += fraction.map_or(v, |part| 100. * part);
                if self.segment(
                    x,
                    (step * 0.71).min(100.),
                    value_y(r, &scale, base),
                    value_y(r, &scale, *offset),
                    palette(j, self.color),
                    &text,
                ) {
                    *caption = Some(format!(
                        "{} · {}",
                        name.chars().take(100).collect::<String>(),
                        legend_name(self.analysis.headers.get(j)?)
                            .chars()
                            .take(100)
                            .collect::<String>()
                    ));
                    hover = Some(Mark {
                        index: Some(i),
                        value: v,
                        fraction,
                    });
                }
            }
        }
        hover
    }

    pub(super) fn gauge(&self, target: Option<f64>) -> Option<Mark> {
        let r = self.body;
        if r.width() < 120. || r.height() < 83. {
            return self.message(tr("Vergrößern", "Enlarge visual"));
        }
        let actual = self.data[0].1;
        let target = target.filter(|v| v.is_finite());
        let mark = target.unwrap_or(0.);
        let pad = |x: f64| if (x * 1.2).is_finite() { x * 1.2 } else { x };
        let lo = pad(actual.min(mark).min(0.));
        let hi = if actual == 0. && mark == 0. {
            1.
        } else {
            pad(actual.max(mark).max(0.))
        };
        let unit = lo.abs().max(hi.abs());
        let at = |v: f64| ((v / unit - lo / unit) / (hi / unit - lo / unit)).clamp(0., 1.) as f32;
        let footer = if target.is_some() { 19. } else { 1. };
        let radius = ((r.width() - 16.) / 2.26).min((r.height() - 17. - footer) / 1.18);
        let width = (radius * 0.18).clamp(5., 26.);
        let center = r.center() + vec2(0., (radius - 17. - footer) * 0.5 + width * 0.28);
        let point = |f: f32, offset: f32| {
            let (s, c) = (std::f32::consts::PI * f).sin_cos();
            center + vec2(-c, -s) * (radius + offset)
        };
        let arc = |a: f32, b: f32, col: Color32| {
            if a == b {
                return;
            }
            let n = ((a - b).abs() * 112.).ceil().max(2.) as usize;
            let path = (0..=n)
                .map(|i| point(a + (b - a) * i as f32 / n as f32, 0.))
                .collect();
            self.p.add(Shape::line(path, Stroke::new(width, col)));
        };
        arc(0., 1., GRID);
        arc(at(0.), at(actual), self.swatch(actual));
        if lo < 0. && hi > 0. {
            self.p.line_segment(
                [point(at(0.), -width * 0.6), point(at(0.), width * 0.6)],
                Stroke::new(1.5_f32, INK),
            );
        }
        let max_width = radius * 1.50;
        let text = self.fmt(actual, true);
        let size = (radius * 0.32).clamp(12., 35.);
        let font = (size * (max_width / measure(&self.p, &text, size)).min(1.)).max(10.);
        label(
            &self.p,
            center - vec2(0., radius * 0.26),
            Align2::CENTER_CENTER,
            &text,
            font,
            INK,
            max_width,
        );
        if self.labels {
            let at = center + vec2(0., 9.);
            label(
                &self.p,
                pos2(center.x - radius - width / 2., at.y),
                Align2::LEFT_CENTER,
                &self.fmt(lo, true),
                10.,
                MUTED,
                radius,
            );
            label(
                &self.p,
                pos2(center.x + radius + width / 2., at.y),
                Align2::RIGHT_CENTER,
                &self.fmt(hi, true),
                10.,
                MUTED,
                radius,
            );
        }
        if let Some(t) = target {
            self.p.line_segment(
                [point(at(t), -width * 0.72), point(at(t), width * 0.72)],
                Stroke::new(3_f32, TARGET),
            );
            label(
                &self.p,
                center + vec2(0., if self.labels { 25. } else { 11. }),
                Align2::CENTER_CENTER,
                &format!("{} {}", tr("Ziel", "Target"), self.fmt(t, true)),
                11.5,
                TARGET,
                r.width(),
            );
        }
        self.over(r).then_some(Mark::at(0, actual))
    }

    pub(super) fn kpi(&self, target: Option<f64>, caption: &mut Option<String>) -> Option<Mark> {
        let r = self.body;
        if r.width() < 135. || r.height() < 90. {
            return self.message(tr("Vergrößern", "Enlarge visual"));
        }
        let last = self.data.len() - 1;
        let current = self.data[last].1;
        let target = target.filter(|v| v.is_finite());
        let reference = target.or_else(|| last.checked_sub(1).map(|i| self.data[i].1));
        let color = self.swatch(current);
        let header = Mark::at(last, current);
        let size = (r.height() * 0.16).clamp(17., 31.);
        label(
            &self.p,
            r.min,
            Align2::LEFT_TOP,
            &self.fmt(current, true),
            size,
            color,
            r.width() * 0.62,
        );
        if self.labels {
            label(
                &self.p,
                r.right_top() + vec2(0., size * 0.62),
                Align2::RIGHT_CENTER,
                self.name(header),
                11.,
                MUTED,
                r.width() * 0.38,
            );
        }
        let mut top = r.top() + size + 7.;
        if let Some(base) = reference {
            let delta = current - base;
            let mut s = format!(
                "{} {}",
                if target.is_some() {
                    tr("Ziel", "Target")
                } else {
                    tr("Vorwert", "Previous")
                },
                self.fmt(base, true)
            );
            if delta.is_finite() {
                let diff = if delta > 0. {
                    format!("+{}", self.fmt(delta, true))
                } else {
                    self.fmt(delta, true)
                };
                s.push_str(&format!("  ·  Δ {diff}"));
            }
            label(
                &self.p,
                pos2(r.left(), top),
                Align2::LEFT_TOP,
                &s,
                11.,
                MUTED,
                r.width(),
            );
            top += 17.;
        }
        let spark = Rect::from_min_max(pos2(r.left() + 6., top + 6.), r.max - vec2(6., 6.));
        let scale = Scale::new(self.data.iter().map(|d| d.1).chain(target), 4, false);
        let pos = |i: usize| {
            let f = if last == 0 {
                0.5
            } else {
                i as f32 / last as f32
            };
            pos2(
                spark.left() + spark.width() * f,
                value_y(spark, &scale, self.data[i].1),
            )
        };
        if let Some(t) = target {
            let y = value_y(spark, &scale, t);
            self.p.line_segment(
                [pos2(spark.left(), y), pos2(spark.right(), y)],
                Stroke::new(1_f32, TARGET),
            );
        }
        // Keep both extrema of each pixel bucket in their original order.
        // This bounds the number of segments without erasing single-row spikes.
        if last > 0 {
            let step = self.data.len().div_ceil(spark.width() as usize);
            let mut path = vec![pos(0)];
            for start in (0..=last).step_by(step) {
                let (mut low, mut high) = (start, start);
                for i in start + 1..(start + step).min(last + 1) {
                    if self.data[i].1 < self.data[low].1 {
                        low = i;
                    }
                    if self.data[i].1 > self.data[high].1 {
                        high = i;
                    }
                }
                for i in [low.min(high), low.max(high)] {
                    if path.last() != Some(&pos(i)) {
                        path.push(pos(i));
                    }
                }
            }
            if path.last() != Some(&pos(last)) {
                path.push(pos(last));
            }
            self.p
                .add(Shape::line(path, Stroke::new(2_f32, self.color)));
        }
        self.p.circle_filled(pos(last), 4., color);
        let p = self.pointer.filter(|p| r.contains(*p))?;
        let i = if p.y < top {
            last
        } else {
            (((p.x - spark.left()) / spark.width()).clamp(0., 1.) * last as f32).round() as usize
        }
        .min(last);
        let hit = Mark::at(i, self.data[i].1);
        self.p.circle_filled(pos(i), 4., self.swatch(hit.value));
        if let Some(t) = target {
            *caption = Some(format!(
                "{} · {} {}",
                self.name(hit).chars().take(100).collect::<String>(),
                tr("Ziel", "Target"),
                self.fmt(t, false)
            ));
        }
        Some(hit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn visual(mode: usize) -> Chart {
        let kind = match mode {
            GAUGE => Kind::Card,
            KPI => Kind::Line,
            _ => Kind::Column,
        };
        let mut c = Chart::new(kind, 0, None, 0);
        c.options.mode = mode;
        c.options.target = Some(-5.);
        c
    }

    #[test]
    fn advanced_mesh_survives_extreme_values_and_repeated_pagination() {
        let ctx = egui::Context::default();
        for size in [vec2(65., 35.), vec2(157., 119.), vec2(440., 275.)] {
            for max in [0., 1., f64::MAX, f64::from_bits(1)] {
                let data: Vec<_> = (0..35)
                    .map(|i| (format!("Ort {i}"), if i % 2 == 0 { max } else { -max }))
                    .collect();
                let analysis = Analysis {
                    matrix: vec![vec![Some(max), Some(-max)]; data.len()],
                    headers: vec!["A".into(), "B".into()],
                    ..Default::default()
                };
                let rect = Rect::from_min_size(pos2(20., 20.), size);
                let frame = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        for mode in [GAUGE, KPI, WATERFALL, STACKED, STACKED_PERCENT] {
                            let mut c = visual(mode);
                            c.options.target = Some(-max);
                            draw_visual(
                                ui,
                                rect,
                                &c,
                                &data,
                                &analysis,
                                VisualInput {
                                    id: usize::MAX,
                                    hovered: false,
                                },
                                &[],
                            );
                        }
                    });
                });
                let parts = ctx.tessellate(frame.shapes, frame.pixels_per_point);
                assert!(!parts.is_empty());
                for part in parts {
                    if let egui::epaint::Primitive::Mesh(mesh) = part.primitive {
                        assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()));
                    }
                }
            }
        }
    }

    #[test]
    fn advanced_clicks_filter_real_categories_only() {
        let data = vec![("A".into(), 40.), ("B".into(), 60.)];
        let analysis = Analysis {
            matrix: vec![vec![Some(10.), Some(30.)], vec![Some(60.), None]],
            headers: vec!["Süd".into(), "West".into()],
            ..Default::default()
        };
        let rect = Rect::from_min_size(pos2(20., 20.), vec2(340., 230.));
        for (mode, position, expected) in [
            (WATERFALL, pos2(138., 180.), Some("A")),
            (WATERFALL, pos2(310., 180.), None),
            (STACKED, pos2(159., 180.), Some("A")),
            (STACKED_PERCENT, pos2(159., 83.), Some("A")),
            (KPI, pos2(42., 150.), Some("A")),
            (KPI, pos2(42., 32.), Some("B")),
            (GAUGE, pos2(156., 130.), None),
        ] {
            let ctx = egui::Context::default();
            let mut selected = None;
            for pressed in [None, Some(true), Some(false)] {
                let mut input = egui::RawInput::default();
                input.events.push(egui::Event::PointerMoved(position));
                if let Some(pressed) = pressed {
                    input.events.push(egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        selected = draw_visual(
                            ui,
                            rect,
                            &visual(mode),
                            &data,
                            &analysis,
                            VisualInput {
                                id: 1,
                                hovered: true,
                            },
                            &[],
                        );
                    });
                });
            }
            assert_eq!(selected.as_deref(), expected, "mode {mode} at {position:?}");
        }
    }
}
