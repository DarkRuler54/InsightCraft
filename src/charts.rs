//! Report visuals. All layout is in logical points. The report canvas owns dragging
//! and resizing, so these painters only inspect the pointer without registering widgets.
use crate::model::{
    Analysis, Chart, Filter, COMBO, GAUGE, GEO, KPI, MATRIX, SLICER, STACKED, STACKED_PERCENT,
    WATERFALL,
};
#[path = "advanced_charts.rs"]
mod advanced;
#[path = "chart_stats.rs"]
mod stats;
use crate::Kind;
#[path = "visual.rs"]
mod visual;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke};
use std::f32::consts::{FRAC_PI_2, TAU};

const INK: Color32 = Color32::from_rgb(34, 43, 52);
const MUTED: Color32 = Color32::from_rgb(90, 101, 113);
const GRID: Color32 = Color32::from_rgb(225, 231, 236);
const ZERO: Color32 = Color32::from_rgb(153, 165, 176);
const SOFT: Color32 = Color32::from_rgb(244, 247, 249);

fn number(value: f64, compact: bool) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let mag = value.abs();
    if !(0.0001..1e15).contains(&mag) {
        return format!("{value:.3e}").replace('.', crate::locale::tr(",", "."));
    }
    let (d, suffix) = if compact && mag >= 1e12 {
        (1e12, crate::locale::tr(" Bio.", " T"))
    } else if compact && mag >= 1e9 {
        (1e9, crate::locale::tr(" Mrd.", " B"))
    } else if compact && mag >= 1e6 {
        (1e6, crate::locale::tr(" Mio.", " M"))
    } else if compact && mag >= 1e4 {
        (1e3, crate::locale::tr(" Tsd.", " K"))
    } else {
        (1.0, "")
    };
    let rounded = if compact {
        let digits = if d > 1.0 {
            2
        } else if mag < 1.0 {
            5
        } else {
            2
        };
        let s = format!("{:.digits$}", mag / d);
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        mag.to_string()
    };
    let (int, frac) = rounded.split_once('.').unwrap_or((&rounded, ""));
    let mut out = String::new();
    if value < 0.0 {
        out.push('-');
    }
    for (i, ch) in int.chars().enumerate() {
        if i != 0 && (int.len() - i) % 3 == 0 {
            out.push(if crate::locale::english() { ',' } else { '.' });
        }
        out.push(ch);
    }
    if !frac.is_empty() {
        out.push(if crate::locale::english() { '.' } else { ',' });
        out.push_str(frac);
    }
    out.push_str(suffix);
    out
}

fn formatted(value: f64, compact: bool, design: &crate::designer::Design) -> String {
    use crate::locale::tr;
    let (scaled, suffix) = match design.format {
        1 => (value, ""),
        2 => (value, " €"),
        3 => (value, " $"),
        4 => (value * 100., " %"),
        5 => (value / 1000., tr(" Tsd.", " K")),
        6 => (value / 1_000_000., tr(" Mio.", " M")),
        7 => (value, " %"),
        _ => return number(value, compact),
    };
    if !scaled.is_finite() {
        return number(value, compact);
    }
    let precision = design.decimals.min(6);
    let mut formatted = format!("{scaled:.precision$}");
    if formatted.len() > 32 {
        formatted = format!("{scaled:.precision$e}");
    }
    if !crate::locale::english() {
        formatted = formatted.replace('.', ",");
    }
    formatted.push_str(suffix);
    formatted
}
fn share_label(fraction: f64) -> String {
    if fraction > 0.0 && fraction < 0.0005 {
        return crate::locale::tr("< 0,1 %", "< 0.1 %").to_string();
    }
    format!("{} %", number((fraction * 1000.0).round() / 10.0, true))
}

fn coordinate(s: &str) -> Option<f64> {
    crate::model::number(s)
}

/// Keep every calculation between values of similar magnitude. In particular
/// the difference between two valid finite measurements may overflow an f64.
#[derive(Debug)]
struct Scale {
    unit: f64,
    start: f64,
    step: f64,
    intervals: usize,
}

impl Scale {
    fn new(values: impl Iterator<Item = f64>, ticks: usize, zero: bool) -> Self {
        let init = if zero {
            (0.0_f64, 0.0_f64)
        } else {
            (f64::INFINITY, f64::NEG_INFINITY)
        };
        let (mut lo, mut hi) = values.fold(init, |(a, b), v| (a.min(v), b.max(v)));
        let unit = lo.abs().max(hi.abs());
        if !unit.is_finite() || unit == 0.0 {
            return Self {
                unit: 1.0,
                start: 0.0,
                step: 1.0,
                intervals: 1,
            };
        }
        lo /= unit;
        hi /= unit;
        if hi - lo < 1e-12 {
            lo -= 0.5;
            hi += 0.5;
        }
        let wanted = (hi - lo) / ticks.clamp(1, 8) as f64;
        let power = 10f64.powf((unit.log10() + wanted.log10()).floor() - unit.log10());
        let step = [1.0, 2.0, 2.5, 5.0, 10.0]
            .into_iter()
            .map(|n| n * power)
            .find(|&v| v >= wanted * (1.0 - 1e-10))
            .unwrap_or(wanted);
        let start = (lo / step + 1e-10).floor() * step;
        let intervals = (((hi - start) / step - 1e-10).ceil() as usize).max(1);
        Self {
            unit,
            start,
            step,
            intervals,
        }
    }

    fn at(&self, v: f64) -> f32 {
        ((v / self.unit - self.start) / (self.step * self.intervals as f64)).clamp(0.0, 1.0) as f32
    }

    fn ticks(&self) -> impl Iterator<Item = (f32, f64)> + '_ {
        (0..=self.intervals).filter_map(|i| {
            let scaled = self.start + self.step * i as f64;
            let value = if scaled.abs() < self.step * 1e-9 {
                0.0
            } else {
                scaled * self.unit
            };
            value
                .is_finite()
                .then_some((i as f32 / self.intervals as f32, value))
        })
    }
}

fn palette(i: usize, base: Color32) -> Color32 {
    // Keep the user's color as the first series. Separate adjacent hues.
    let swatches = [
        [62, 115, 198],
        [242, 163, 58],
        [137, 95, 188],
        [35, 177, 152],
        [214, 88, 110],
        [67, 159, 200],
        [158, 158, 50],
        [190, 96, 165],
        [58, 84, 121],
        [192, 114, 55],
        [72, 143, 92],
    ];
    if i == 0 {
        return base;
    }
    let [r, g, b] = swatches[(i - 1) % swatches.len()];
    if i == 1 && base.r().abs_diff(r) < 50 && base.g().abs_diff(g) < 50 && base.b().abs_diff(b) < 50
    {
        return Color32::from_rgb(5, 137, 120);
    }
    Color32::from_rgb(r, g, b)
}

fn contrast(fill: Color32) -> Color32 {
    if 299 * fill.r() as i32 + 587 * fill.g() as i32 + 114 * fill.b() as i32 >= 154000 {
        INK
    } else {
        Color32::WHITE
    }
}

fn measure(p: &Painter, text: &str, size: f32) -> f32 {
    p.layout_no_wrap(text.to_owned(), FontId::proportional(size), INK)
        .size()
        .x
}

fn label(p: &Painter, pos: Pos2, align: Align2, s: &str, size: f32, col: Color32, width: f32) {
    if width < 7.0 || s.is_empty() {
        return;
    }
    // Bound the text before shaping it, even for very long imported cells.
    let text = s
        .chars()
        .take(256)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional(size), col);
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    let r = align.anchor_size(pos, galley.size());
    p.galley(r.min, galley, col);
}

#[derive(Clone, Copy, Debug)]
struct Mark {
    index: Option<usize>,
    value: f64,
    fraction: Option<f64>,
}

impl Mark {
    fn at(index: usize, value: f64) -> Self {
        Self {
            index: Some(index),
            value,
            fraction: None,
        }
    }
}

/// Normalize over *all* positive values. An overflow slice has no category ID,
/// so clicking it cannot select a real category accidentally named "Weitere".
fn shares(data: &[(String, f64)], limit: usize) -> Result<Vec<Mark>, &'static str> {
    if data.iter().any(|d| d.1 < 0.0) {
        return Err(crate::locale::tr(
            "Negative Werte · Balken wählen",
            "Negative values · Choose a bar chart",
        ));
    }
    let largest = data.iter().map(|d| d.1).fold(0.0, f64::max);
    if largest == 0.0 {
        return Err(crate::locale::tr(
            "Keine positiven Werte",
            "No positive values",
        ));
    }
    let total: f64 = data.iter().map(|d| d.1 / largest).sum();
    let mut out: Vec<Mark> = Vec::new();
    for (i, (_, value)) in data.iter().enumerate() {
        if *value <= 0.0 {
            continue;
        }
        let fraction = *value / largest / total;
        if out.len() < limit {
            out.push(Mark {
                index: Some(i),
                value: *value,
                fraction: Some(fraction),
            });
        } else if let Some(rest) = out.last_mut() {
            rest.index = None;
            rest.value += value;
            rest.fraction = Some(rest.fraction.unwrap_or_default() + fraction);
        }
    }
    Ok(out)
}

struct Plot<'a> {
    p: Painter,
    body: Rect,
    data: &'a [(String, f64)],
    pointer: Option<Pos2>,
    color: Color32,
    labels: bool,
    analysis: &'a Analysis,
    threshold: Option<f64>,
    design: &'a crate::designer::Design,
}

impl Plot<'_> {
    fn fmt(&self, value: f64, compact: bool) -> String {
        formatted(value, compact, self.design)
    }
    fn swatch(&self, value: f64) -> Color32 {
        if self.threshold.is_some_and(|t| value < t) {
            Color32::from_rgb(196, 67, 48)
        } else {
            self.color
        }
    }
    fn over(&self, r: Rect) -> bool {
        self.pointer.is_some_and(|p| r.contains(p))
    }

    fn name(&self, mark: Mark) -> &str {
        match mark.index {
            Some(i) if self.data[i].0.trim().is_empty() => crate::locale::tr("(Leer)", "(Blank)"),
            Some(i) => &self.data[i].0,
            None => crate::locale::tr("Weitere", "Other"),
        }
    }

    fn message<T>(&self, s: &str) -> Option<T> {
        label(
            &self.p,
            self.body.center(),
            Align2::CENTER_CENTER,
            s,
            12.0,
            MUTED,
            self.body.width(),
        );
        None
    }

    fn limit(&mut self, cap: usize) -> usize {
        let n = cap.max(1).min(self.data.len());
        if n < self.data.len() {
            let s = if crate::locale::english() {
                format!("Showing {} of {}", n, self.data.len())
            } else {
                format!("{} von {} angezeigt", n, self.data.len())
            };
            label(
                &self.p,
                self.body.right_bottom(),
                Align2::RIGHT_BOTTOM,
                &s,
                10.0,
                MUTED,
                self.body.width(),
            );
            self.body.max.y -= 15.0;
        }
        n
    }

    fn blocks(&mut self, ui: &egui::Ui, id: usize, funnel: bool) -> Option<Mark> {
        if funnel && self.data.iter().any(|d| d.1 < 0.0) {
            return self.message(crate::locale::tr(
                "Negative Werte · Balken wählen",
                "Negative values · Choose a bar chart",
            ));
        }
        let available = self.body.height() - if funnel { 0.0 } else { 22.0 };
        let step = if funnel { 21.0 } else { 18.0 };
        let count = self.show_rows(ui, id, available, step);
        let p = &self.p;
        let mut r = self.body;
        let left = r.left();
        let right = r.right();
        let bottom = r.bottom();
        let name_w = (r.width() * 0.27).min(135.0);
        let val_w = (r.width() * 0.22).min(90.0);
        let data = &self.data[..count];
        let max = data.iter().map(|d| d.1).fold(0.0, f64::max);
        if funnel && max == 0.0 {
            return self.message(crate::locale::tr(
                "Keine positiven Werte",
                "No positive values",
            ));
        }
        let middle = ((left + name_w) + (right - val_w)) * 0.5;
        let biggest = r.width() - name_w - val_w - 8.0;
        let mut axis = None;
        if !funnel {
            r.max.y -= 19.0;
            let w = r.width() - name_w;
            let scale = Scale::new(data.iter().map(|d| d.1), (w / 68.0) as usize, true);
            let x0 = left + name_w + 6.0;
            let span = right - x0 - (w * 0.16).min(26.0);
            for (f, value) in scale.ticks() {
                let x = x0 + span * f;
                let line = Stroke::new(1.0_f32, if value == 0.0 { ZERO } else { GRID });
                p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], line);
                let width = span / scale.intervals as f32;
                label(
                    p,
                    pos2(x, bottom),
                    Align2::CENTER_BOTTOM,
                    &self.fmt(value, true),
                    10.0,
                    MUTED,
                    width.min(2.0 * (right - x)),
                );
            }
            axis = Some((scale, x0, span));
        }
        let step = r.height() / count as f32;
        let half_h = (step * 0.33).min(29.0);
        let mut hover = None;
        for (i, (_, value)) in data.iter().enumerate() {
            let mark = Mark::at(i, *value);
            let y = r.top() + step * (i as f32 + 0.5);
            let (start, end) = if let Some((scale, x0, span)) = &axis {
                let zero = x0 + span * scale.at(0.0);
                let edge = x0 + span * scale.at(*value);
                (zero.min(edge), zero.max(edge))
            } else {
                let half = (*value / max) as f32 * biggest * 0.5;
                if i + 1 < count {
                    let next = (data[i + 1].1 / max) as f32 * biggest * 0.5;
                    p.add(Shape::convex_polygon(
                        vec![
                            pos2(middle - half, y + half_h),
                            pos2(middle + half, y + half_h),
                            pos2(middle + next, y + step - half_h),
                            pos2(middle - next, y + step - half_h),
                        ],
                        self.color.gamma_multiply(0.16),
                        Stroke::NONE,
                    ));
                }
                (middle - half, middle + half)
            };
            let bar = Rect::from_min_max(pos2(start, y - half_h), pos2(end, y + half_h));
            let hot = self.over(bar.expand(2.0));
            if hot {
                hover = Some(mark);
            }
            if end > start {
                p.rect_filled(
                    bar,
                    2.0,
                    if hot {
                        self.swatch(*value).gamma_multiply(0.75)
                    } else {
                        self.swatch(*value)
                    },
                );
            }
            label(
                p,
                pos2(left, y),
                Align2::LEFT_CENTER,
                self.name(mark),
                11.0,
                INK,
                name_w - 3.0,
            );
            if !self.labels {
                continue;
            }
            let s = self.fmt(*value, true);
            let tw = measure(p, &s, 10.5);
            let (x, align, color, width) = if funnel {
                (right, Align2::RIGHT_CENTER, INK, val_w)
            } else if bar.width() > tw + 9.0 {
                (
                    end - 4.0,
                    Align2::RIGHT_CENTER,
                    contrast(self.swatch(*value)),
                    bar.width() - 6.0,
                )
            } else if end + tw + 5.0 < right {
                (end + 4.0, Align2::LEFT_CENTER, INK, right - end - 4.0)
            } else {
                (
                    start - 4.0,
                    Align2::RIGHT_CENTER,
                    INK,
                    start - left - name_w - 4.0,
                )
            };
            if width >= tw {
                label(p, pos2(x, y), align, &s, 10.5, color, width);
            }
        }
        hover
    }

    // Limit the on-screen rows, but allow access to the rest of the result.
    // Keep tooltips and click indices local to this slice too.
    fn show_rows(&mut self, ui: &egui::Ui, id: usize, available: f32, height: f32) -> usize {
        let rows = ((available / height) as usize).max(1);
        if id == usize::MAX {
            return self.limit(rows);
        }
        let capacity = if self.data.len() > rows {
            (((available - 18.) / height) as usize).max(1)
        } else {
            rows
        };
        self.show_page(ui, id, capacity);
        self.data.len()
    }
    fn show_page(&mut self, ui: &egui::Ui, id: usize, rows: usize) -> usize {
        let (start, _) = self.pages(ui, id, rows, 1);
        self.data = &self.data[start..(start + rows).min(self.data.len())];
        start
    }
    fn table(&mut self, ui: &egui::Ui, id: usize) -> Option<Mark> {
        let n = self.show_rows(ui, id, self.body.height() - 23., 22.);
        let r = self.body;
        let h = ((r.height() - 23.0) / n as f32).min(25.0);
        let mut hover = None;
        for row in 0..=n {
            let y = if row == 0 {
                r.top()
            } else {
                r.top() + 23.0 + (row - 1) as f32 * h
            };
            let band = Rect::from_min_size(
                pos2(r.left(), y),
                vec2(r.width(), if row == 0 { 23.0 } else { h }),
            );
            let (a, b) = if row == 0 {
                self.p
                    .rect_filled(band, 0.0, self.color.gamma_multiply(0.10));
                self.p.line_segment(
                    [band.left_bottom(), band.right_bottom()],
                    Stroke::new(1.5_f32, self.color),
                );
                (
                    crate::locale::tr("Kategorie", "Category"),
                    crate::locale::tr("Wert", "Value").to_owned(),
                )
            } else {
                let mark = Mark::at(row - 1, self.data[row - 1].1);
                if self.over(band) {
                    self.p
                        .rect_filled(band, 0.0, self.color.gamma_multiply(0.14));
                    hover = Some(mark);
                } else if row % 2 == 0 {
                    self.p.rect_filled(band, 0.0, SOFT);
                }
                let full = self.fmt(mark.value, false);
                let val = if measure(&self.p, &full, 11.5) <= r.width() * 0.47 {
                    full
                } else {
                    self.fmt(mark.value, true)
                };
                (self.name(mark), val)
            };
            let vw = (measure(&self.p, &b, 11.5) + 1.0).min(r.width() * 0.55);
            label(
                &self.p,
                band.left_center() + vec2(6.0, 0.0),
                Align2::LEFT_CENTER,
                a,
                11.5,
                INK,
                r.width() - vw - 18.0,
            );
            label(
                &self.p,
                band.right_center() - vec2(6.0, 0.0),
                Align2::RIGHT_CENTER,
                &b,
                11.5,
                if row > 0 && self.threshold.is_some() {
                    self.swatch(self.data[row - 1].1)
                } else {
                    INK
                },
                vw,
            );
        }
        hover
    }

    fn card(&self) -> Option<Mark> {
        let mark = Mark::at(0, self.data[0].1);
        let r = self.body;
        let mut s = self.fmt(mark.value, false);
        if measure(&self.p, &s, 20.0) > r.width() {
            s = self.fmt(mark.value, true);
        }
        let cap = if self.labels && r.height() > 54.0 {
            17.0
        } else {
            0.0
        };
        let size = ((r.height() - cap) * 0.68).clamp(12.0, 76.0);
        let size = size * (r.width() / (measure(&self.p, &s, size) + 2.0)).min(1.0);
        let center = r.center() - vec2(0.0, cap * 0.5);
        label(
            &self.p,
            center,
            Align2::CENTER_CENTER,
            &s,
            size,
            self.swatch(mark.value),
            r.width(),
        );
        if cap > 0.0 {
            label(
                &self.p,
                center + vec2(0.0, size * 0.62 + 2.0),
                Align2::CENTER_TOP,
                self.name(mark),
                12.0,
                MUTED,
                r.width(),
            );
        }
        self.over(r).then_some(mark)
    }

    fn cartesian(
        &mut self,
        ui: &egui::Ui,
        id: usize,
        kind: Kind,
        design: &crate::designer::Design,
    ) -> Option<Mark> {
        let column = kind == Kind::Column;
        let scatter = kind == Kind::Scatter;
        let cap = ((self.body.width() - 42.0) / if column { 11.0 } else { 0.6 }) as usize;
        let (start, n) = if id == usize::MAX {
            (0, self.limit(cap))
        } else {
            let start = self.show_page(ui, id, cap.max(1));
            (start, self.data.len())
        };
        let p = &self.p;
        let r = self.body;
        let data = &self.data[..n];
        let mut plot = r;
        plot.min.y += if self.labels && r.height() >= 95.0 {
            14.0
        } else {
            6.0
        };
        plot.max.y -= if r.height() > 75.0 { 29.0 } else { 19.0 };
        let trend = design.trend.then(|| stats::fit(data));
        let avg = design.average.then(|| {
            let u = data.iter().map(|d| d.1.abs()).fold(0., f64::max);
            if u == 0. {
                0.
            } else {
                (data.iter().map(|d| d.1 / u).sum::<f64>() / data.len() as f64).clamp(-1., 1.) * u
            }
        });
        let extra = [
            avg,
            design.reference,
            trend.map(|v| v.0),
            trend.map(|v| v.1),
        ];
        let sy = Scale::new(
            data.iter()
                .map(|d| d.1)
                .chain(extra.into_iter().flatten())
                .chain(
                    self.analysis
                        .line
                        .iter()
                        .skip(start)
                        .take(n)
                        .flatten()
                        .copied(),
                ),
            (plot.height() / 35.0) as usize,
            true,
        );
        let ticks: Vec<_> = sy.ticks().map(|(f, v)| (f, v, self.fmt(v, true))).collect();
        let gutter = ticks
            .iter()
            .map(|(_, _, s)| measure(p, s, 10.0))
            .fold(0.0, f32::max);
        plot.min.x += (gutter + 8.0).min(r.width() * 0.36);
        plot.max.x -= 4.0;
        let y = |v| plot.bottom() - sy.at(v) * plot.height();
        let baseline = y(0.0);
        for (f, v, s) in ticks {
            let yy = plot.bottom() - f * plot.height();
            p.line_segment(
                [pos2(plot.left(), yy), pos2(plot.right(), yy)],
                Stroke::new(1.0_f32, if v == 0.0 { ZERO } else { GRID }),
            );
            label(
                p,
                pos2(plot.left() - 6.0, yy),
                Align2::RIGHT_CENTER,
                &s,
                10.0,
                MUTED,
                plot.left() - r.left() - 6.0,
            );
        }
        let coords: Option<Vec<_>> = if scatter {
            data.iter().map(|d| coordinate(&d.0)).collect()
        } else {
            None
        };
        let step = plot.width() / n as f32;
        let mut points = Vec::with_capacity(n);
        if let Some(xs) = coords {
            let sx = Scale::new(xs.iter().copied(), (plot.width() / 72.0) as usize, false);
            let pad = (plot.width() * 0.2).min(28.0);
            let span = plot.width() - pad * 2.0;
            let x = |f| plot.left() + pad + f * span;
            for (f, v) in sx.ticks() {
                let xx = x(f);
                p.line_segment(
                    [pos2(xx, plot.top()), pos2(xx, plot.bottom())],
                    Stroke::new(0.75_f32, GRID),
                );
                label(
                    p,
                    pos2(xx, r.bottom()),
                    Align2::CENTER_BOTTOM,
                    &number(v, true),
                    10.0,
                    MUTED,
                    (span / sx.intervals as f32).min(2.0 * pad),
                );
            }
            for (i, &v) in xs.iter().enumerate() {
                points.push(pos2(x(sx.at(v)), y(data[i].1)));
            }
        } else {
            let stride = ((44.0 / step).ceil() as usize).max(1);
            for (i, (_, value)) in data.iter().enumerate() {
                let xx = plot.left() + (i as f32 + 0.5) * step;
                points.push(pos2(xx, y(*value)));
                if i % stride == 0 {
                    let width =
                        (step * stride as f32 - 3.0).min(2.0 * (r.right() - xx).min(xx - r.left()));
                    label(
                        p,
                        pos2(xx, r.bottom()),
                        Align2::CENTER_BOTTOM,
                        self.name(Mark::at(i, *value)),
                        10.5,
                        MUTED,
                        width,
                    );
                }
            }
        }
        let mut hover = None;
        let mut nearest = if scatter { 9.0 } else { 15.0 };
        if !column {
            if let Some(cursor) = self.pointer {
                for (i, point) in points.iter().enumerate() {
                    let distance = point.distance(cursor);
                    if distance <= nearest {
                        nearest = distance;
                        hover = Some(Mark::at(i, data[i].1));
                    }
                }
            }
            if let Some(m) = hover {
                let x = points[m.index.unwrap_or(0)].x;
                p.line_segment(
                    [pos2(x, plot.top()), pos2(x, plot.bottom())],
                    Stroke::new(1.0_f32, ZERO),
                );
            }
            if kind == Kind::Area && n > 1 {
                // Insert a point at each crossing of the zero line. This keeps
                // the fill from overlapping itself when the sign changes.
                let mut mesh = egui::epaint::Mesh::default();
                let mut prev = points[0];
                for &pt in &points {
                    if (pt.y - baseline) * (prev.y - baseline) < 0.0 {
                        let u = (baseline - prev.y) / (pt.y - prev.y);
                        add_strip(
                            &mut mesh,
                            pos2(prev.x + u * (pt.x - prev.x), baseline),
                            baseline,
                            self.color,
                        );
                    }
                    add_strip(&mut mesh, pt, baseline, self.color);
                    prev = pt;
                }
                p.add(Shape::mesh(mesh));
            }
            if !scatter && n > 1 {
                p.add(Shape::line(
                    points.clone(),
                    Stroke::new(2.2_f32, self.color),
                ));
            }
        }
        for (i, &point) in points.iter().enumerate() {
            let mark = Mark::at(i, data[i].1);
            let hot = hover.is_some_and(|m| m.index == Some(i));
            if column {
                let half = (step * 0.35).min(49.0);
                let bar = Rect::from_two_pos(
                    pos2(point.x - half, baseline),
                    pos2(point.x + half, point.y),
                );
                let over = self.over(bar.expand(2.0));
                if over {
                    hover = Some(mark);
                }
                if bar.height() > 0.0 {
                    p.rect_filled(
                        bar,
                        2.0,
                        if over {
                            self.swatch(mark.value).gamma_multiply(0.75)
                        } else {
                            self.swatch(mark.value)
                        },
                    );
                }
            } else if scatter || step > 11.0 || hot || n == 1 {
                let radius = if scatter { 4.0 } else { 3.5 };
                if hot {
                    p.circle_filled(point, radius + 4.0, self.color.gamma_multiply(0.22));
                }
                p.circle(
                    point,
                    radius,
                    self.swatch(mark.value),
                    Stroke::new(1.0_f32, Color32::WHITE),
                );
            }
            if self.labels && r.height() > 78.0 && step >= 19.0 && (!scatter || hot) {
                let s = self.fmt(mark.value, true);
                let w = measure(p, &s, 10.5);
                if w + 2.0 <= step {
                    let offset = if column { 3.0 } else { 5.0 };
                    let (dy, align) = if mark.value < 0.0 {
                        (offset, Align2::CENTER_TOP)
                    } else {
                        (-offset, Align2::CENTER_BOTTOM)
                    };
                    label(p, point + vec2(0.0, dy), align, &s, 10.5, INK, step);
                }
            }
        }
        let line_color = Color32::from_rgb(167, 82, 16);
        let mut last = None;
        for (i, (line, point)) in self
            .analysis
            .line
            .iter()
            .skip(start)
            .zip(&points)
            .enumerate()
        {
            let Some(v) = *line else {
                last = None;
                continue;
            };
            let point = pos2(point.x, y(v));
            if let Some(from) = last {
                p.line_segment([from, point], Stroke::new(2_f32, line_color));
            }
            p.circle(point, 3.8, line_color, Stroke::new(1_f32, Color32::WHITE));
            if self.pointer.is_some_and(|at| at.distance(point) < 7.) {
                hover = Some(Mark::at(i, v));
            }
            last = Some(point);
        }
        for (v, color, name) in [
            (avg, Color32::from_rgb(99, 60, 158), "Ø"),
            (
                design.reference,
                Color32::from_rgb(193, 76, 45),
                crate::locale::tr("Ziel", "Goal"),
            ),
        ] {
            if let Some(v) = v {
                let yy = y(v);
                self.p.line_segment(
                    [pos2(plot.left(), yy), pos2(plot.right(), yy)],
                    Stroke::new(1.5f32, color),
                );
                let at = pos2(plot.right(), yy);
                let caption = format!("{name} {}", self.fmt(v, true));
                let width = measure(p, &caption, 10.).min(plot.width());
                let baseline = if yy < plot.top() + 11. {
                    Align2::RIGHT_TOP
                } else {
                    Align2::RIGHT_BOTTOM
                };
                label(p, at, baseline, &caption, 10., color, width);
            }
        }
        if let Some((a, b, Some(next))) = trend {
            let color = Color32::from_rgb(210, 107, 13);
            let line = [pos2(points[0].x, y(a)), pos2(points[n - 1].x, y(b))];
            self.p.line_segment(line, Stroke::new(2.2f32, color));
            let legend = format!(
                "{} {}",
                crate::locale::tr("Linear · nächster Wert", "Linear · next value"),
                self.fmt(next, true)
            );
            let width = (measure(p, &legend, 10.) + 6.).min(plot.width());
            let back = Rect::from_min_size(pos2(plot.right() - width, r.top()), vec2(width, 12.));
            p.rect_filled(back, 2, Color32::WHITE.gamma_multiply(0.90));
            label(
                p,
                back.center(),
                Align2::CENTER_CENTER,
                &legend,
                10.,
                color,
                width,
            );
        }
        hover
    }

    fn round(&self, ring: bool) -> Option<Mark> {
        let p = &self.p;
        let r = self.body;
        let legend = if r.width() > 205.0 {
            (r.width() * 0.41).min(190.0)
        } else {
            0.0
        };
        let cap = if legend > 0.0 {
            (r.height() / 18.0) as usize
        } else {
            10
        };
        let parts = match shares(self.data, cap.clamp(2, 12)) {
            Ok(parts) => parts,
            Err(error) => return self.message(error),
        };
        let mut pie = r;
        pie.max.x -= legend;
        if legend == 0.0 && parts.last().is_some_and(|m| m.index.is_none()) {
            label(
                p,
                r.center_bottom(),
                Align2::CENTER_BOTTOM,
                crate::locale::tr("Rest gebündelt", "Remaining items grouped"),
                10.0,
                MUTED,
                r.width(),
            );
            pie.max.y -= 13.0;
        }
        let center = pie.center();
        let radius = (pie.width().min(pie.height()) * 0.48 - 2.0).max(2.0);
        let inner = if ring { radius * 0.62 } else { 0.0 };
        let pointer_angle = self.pointer.and_then(|mouse| {
            let delta = mouse - center;
            let d = delta.length();
            (d >= inner && d <= radius + 1.0).then(|| (delta.angle() + FRAC_PI_2).rem_euclid(TAU))
        });
        let legend_h = (r.height() / parts.len() as f32).min(23.0);
        let legend_top = r.center().y - parts.len() as f32 * legend_h * 0.5;
        let mut start = 0.0;
        let mut hover = None;
        for (i, &part) in parts.iter().enumerate() {
            let fraction = part.fraction.unwrap_or_default();
            let end = if i + 1 == parts.len() {
                TAU
            } else {
                (start + TAU * fraction as f32).min(TAU)
            };
            let col = if part.index.is_none() {
                ZERO
            } else {
                palette(i, self.color)
            };
            let item = Rect::from_min_size(
                pos2(pie.right(), legend_top + i as f32 * legend_h),
                vec2(legend, legend_h),
            );
            let hot = pointer_angle.is_some_and(|a| a >= start && a < end)
                || (legend > 0.0 && self.over(item));
            if hot {
                hover = Some(part);
            }
            let outer = if hot { radius + 2.0 } else { radius };
            let step_count = ((end - start) * radius / 3.0).ceil().clamp(2.0, 360.0) as u32;
            let mut mesh = egui::epaint::Mesh::default();
            for k in 0..=step_count {
                let at = start + (end - start) * k as f32 / step_count as f32 - FRAC_PI_2;
                let dir = egui::Vec2::angled(at);
                mesh.colored_vertex(center + dir * inner, col);
                mesh.colored_vertex(center + dir * outer, col);
                if k > 0 {
                    let j = 2 * k;
                    mesh.add_triangle(j - 2, j - 1, j + 1);
                    mesh.add_triangle(j - 2, j + 1, j);
                }
            }
            p.add(Shape::mesh(mesh));
            if parts.len() > 1 {
                let dir = egui::Vec2::angled(start - FRAC_PI_2);
                p.line_segment(
                    [center + dir * inner, center + dir * outer],
                    Stroke::new(1.4_f32, Color32::WHITE),
                );
            }
            let pct = share_label(fraction);
            if self.labels && legend == 0.0 && fraction > 0.16 && radius > 62.0 {
                let dir = egui::Vec2::angled((start + end) / 2.0 - FRAC_PI_2);
                let mid = center + dir * radius * if ring { 0.80 } else { 0.55 };
                let s = format!("{:.0}%", fraction * 100.0);
                label(p, mid, Align2::CENTER_CENTER, &s, 10.0, contrast(col), 42.0);
            }
            if legend > 0.0 {
                if hot {
                    p.rect_filled(item, 3.0, SOFT);
                }
                p.circle_filled(item.left_center() + vec2(9.0, 0.0), 4.5, col);
                let pct_w = if self.labels && legend >= 106.0 {
                    label(
                        p,
                        item.right_center() - vec2(2.0, 0.0),
                        Align2::RIGHT_CENTER,
                        &pct,
                        10.5,
                        MUTED,
                        53.0,
                    );
                    53.0
                } else {
                    0.0
                };
                label(
                    p,
                    item.left_center() + vec2(19.0, 0.0),
                    Align2::LEFT_CENTER,
                    self.name(part),
                    11.0,
                    INK,
                    legend - pct_w - 22.0,
                );
            }
            start = end;
        }
        if ring && inner > 18.0 {
            if let Some(total) = self.analysis.total {
                let s = self.fmt(total, true);
                let cap = inner >= 36.0;
                let size = (inner * 0.32).clamp(12.0, 25.0);
                let size = size * (inner * 1.65 / (measure(p, &s, size) + 1.0)).min(1.0);
                label(
                    p,
                    center - vec2(0.0, if cap { 7.0 } else { 0.0 }),
                    Align2::CENTER_CENTER,
                    &s,
                    size,
                    INK,
                    inner * 1.8,
                );
                if cap {
                    label(
                        p,
                        center + vec2(0.0, 10.0),
                        Align2::CENTER_CENTER,
                        crate::locale::tr("Gesamt", "Total"),
                        10.0,
                        MUTED,
                        inner * 1.8,
                    );
                }
            }
        }
        hover
    }

    fn treemap(&self) -> Option<Mark> {
        let mut r = self.body;
        let cap = ((r.width() * r.height() / 1050.0) as usize).clamp(3, 32);
        let parts = match shares(self.data, cap) {
            Ok(parts) => parts,
            Err(error) => return self.message(error),
        };
        if parts.last().is_some_and(|v| v.index.is_none()) {
            label(
                &self.p,
                r.right_bottom(),
                Align2::RIGHT_BOTTOM,
                crate::locale::tr("Rest gebündelt", "Remaining items grouped"),
                10.0,
                MUTED,
                r.width(),
            );
            r.max.y -= 14.0;
        }
        let mut tiles = Vec::new();
        split_tiles(r, &parts, &mut tiles);
        let mut hover = None;
        for (i, (tile, mark)) in tiles.into_iter().enumerate() {
            let block = tile.shrink(1.0);
            if !block.is_positive() {
                continue;
            }
            let fill = if mark.index.is_some() {
                palette(i, self.color)
            } else {
                ZERO
            };
            let hot = self.over(block);
            if hot {
                hover = Some(mark);
            }
            self.p.rect_filled(
                block,
                2.0,
                if hot { fill.gamma_multiply(0.78) } else { fill },
            );
            let tx = contrast(fill);
            let inner = block.shrink(5.0);
            if inner.height() >= 12.0 {
                label(
                    &self.p,
                    inner.min,
                    Align2::LEFT_TOP,
                    self.name(mark),
                    11.0,
                    tx,
                    inner.width(),
                );
            }
            if self.labels && inner.height() >= 30.0 && mark.value.is_finite() {
                let s = self.fmt(mark.value, true);
                if measure(&self.p, &s, 12.0) <= inner.width() {
                    label(
                        &self.p,
                        inner.left_bottom(),
                        Align2::LEFT_BOTTOM,
                        &s,
                        12.0,
                        tx,
                        inner.width(),
                    );
                }
            }
        }
        hover
    }
}

fn add_strip(mesh: &mut egui::epaint::Mesh, point: Pos2, base: f32, color: Color32) {
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(point, color.gamma_multiply(0.34));
    mesh.colored_vertex(pos2(point.x, base), color.gamma_multiply(0.06));
    if i != 0 {
        mesh.add_triangle(i - 2, i - 1, i);
        mesh.add_triangle(i - 1, i, i + 1);
    }
}

fn split_tiles(rect: Rect, parts: &[Mark], out: &mut Vec<(Rect, Mark)>) {
    if parts.len() == 1 {
        out.push((rect, parts[0]));
        return;
    }
    let sum: f64 = parts.iter().map(|p| p.fraction.unwrap_or_default()).sum();
    if sum == 0.0 || !rect.is_positive() {
        return;
    }
    let mut split = 1;
    let mut ratio = parts[0].fraction.unwrap_or_default() / sum;
    for (i, entry) in parts.iter().enumerate().take(parts.len() - 1).skip(1) {
        let next = ratio + entry.fraction.unwrap_or_default() / sum;
        if (next - 0.5).abs() >= (ratio - 0.5).abs() {
            break;
        }
        ratio = next;
        split = i + 1;
    }
    let mut a = rect;
    let mut b = rect;
    if rect.width() >= rect.height() {
        a.max.x = rect.left() + rect.width() * ratio as f32;
        b.min.x = a.max.x;
    } else {
        a.max.y = rect.top() + rect.height() * ratio as f32;
        b.min.y = a.max.y;
    }
    split_tiles(a, &parts[..split], out);
    split_tiles(b, &parts[split..], out);
}

fn tooltip(
    ui: &egui::Ui,
    pointer: Pos2,
    id: usize,
    category: &str,
    mark: Mark,
    design: &crate::designer::Design,
) {
    let p = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        ui.id().with(("point", id)),
    ));
    let screen = ui.ctx().screen_rect().shrink(4.0);
    let mut value = if mark.value.is_finite() {
        if design.style == 1 {
            number(mark.value, false)
        } else {
            formatted(mark.value, false, design)
        }
    } else {
        String::new()
    };
    if let Some(f) = mark.fraction {
        if !value.is_empty() {
            value.push_str("   ·   ");
        }
        value.push_str(&share_label(f));
    }
    let s = category
        .chars()
        .take(256)
        .collect::<String>()
        .replace(['\n', '\r'], " ");
    let width = (measure(&p, &s, 11.5).max(measure(&p, &value, 13.0)) + 22.0)
        .clamp(78.0, 340.0)
        .min(screen.width());
    let mut pos = pointer + vec2(14.0, 14.0);
    if pos.x + width > screen.right() {
        pos.x = pointer.x - width - 10.0;
    }
    if pos.y + 49.0 > screen.bottom() {
        pos.y = pointer.y - 59.0;
    }
    let r = Rect::from_min_size(pos.max(screen.min), vec2(width, 49.0));
    p.rect_filled(r, 5.0, INK);
    label(
        &p,
        r.min + vec2(10.0, 7.0),
        Align2::LEFT_TOP,
        &s,
        11.5,
        GRID,
        width - 20.0,
    );
    label(
        &p,
        r.min + vec2(10.0, 24.0),
        Align2::LEFT_TOP,
        &value,
        13.0,
        Color32::WHITE,
        width - 20.0,
    );
}

#[cfg(test)]
fn paint(
    ui: &mut egui::Ui,
    rect: Rect,
    kind: Kind,
    data: &[(String, f64)],
    color: Color32,
    labels: bool,
    id: usize,
) -> Option<String> {
    let mut c = Chart::new(kind, 0, None, 0);
    c.color = [color.r(), color.g(), color.b()];
    c.labels = labels;
    draw_visual(
        ui,
        rect,
        &c,
        data,
        &Analysis::default(),
        VisualInput { id, hovered: true },
        &[],
    )
}

pub struct VisualInput {
    pub id: usize,
    pub hovered: bool,
}

pub fn draw_visual(
    ui: &mut egui::Ui,
    rect: Rect,
    c: &Chart,
    data: &[(String, f64)],
    analysis: &Analysis,
    input: VisualInput,
    filters: &[Filter],
) -> Option<String> {
    let kind = if c.options.mode == COMBO {
        Kind::Column
    } else {
        c.kind
    };
    let [red, green, blue] = c.color;
    let color = Color32::from_rgb(red, green, blue);
    let labels = c.labels;
    if !ui.is_rect_visible(rect) || !rect.is_positive() || kind == Kind::Text {
        return None;
    }
    let VisualInput { id, hovered } = input;
    let pointer = if hovered && id != usize::MAX && ui.rect_contains_pointer(rect) {
        ui.input(|i| i.pointer.hover_pos())
    } else {
        None
    };
    let mut plot = Plot {
        p: ui.painter_at(rect),
        body: rect.shrink(5.0),
        data,
        color,
        pointer,
        labels,
        analysis,
        threshold: c.options.conditional.then_some(c.options.threshold),
        design: &c.design,
    };
    if let Some(msg) = &analysis.error {
        let mut job = egui::text::LayoutJob::simple(
            msg.clone(),
            FontId::proportional(12.),
            MUTED,
            plot.body.width().max(1.),
        );
        job.halign = egui::Align::Center;
        let galley = plot.p.layout_job(job);
        plot.p.galley(
            plot.body.center() - vec2(0., galley.size().y * 0.5),
            galley,
            MUTED,
        );
        return None;
    }
    if data.is_empty() {
        return plot.message(crate::locale::tr("Keine Daten", "No data"));
    }
    if data.iter().any(|d| !d.1.is_finite()) {
        return plot.message(crate::locale::tr(
            "Zahlenbereich überschritten",
            "Numeric overflow",
        ));
    }
    if plot.body.width() < 64.0
        || plot.body.height() < 30.0
        || (kind != Kind::Card && (plot.body.width() < 92.0 || plot.body.height() < 63.0))
    {
        return plot.message(crate::locale::tr("Vergrößern", "Enlarge visual"));
    }
    let mut caption = None;
    let hit = if c.design.style > 0 {
        plot.special(ui, id, c, &mut caption)
    } else {
        match c.options.mode {
            MATRIX => plot.matrix(ui, id),
            SLICER => plot.slicer(ui, id, c, filters),
            GEO => plot.map(&mut caption),
            GAUGE => plot.gauge(c.options.target),
            KPI => plot.kpi(c.options.target, &mut caption),
            WATERFALL => plot.waterfall(ui, id, &mut caption),
            STACKED | STACKED_PERCENT => {
                plot.stacked(ui, id, c.options.mode == STACKED_PERCENT, &mut caption)
            }
            _ => match kind {
                Kind::Card => plot.card(),
                Kind::Table => plot.table(ui, id),
                Kind::Column | Kind::Line | Kind::Area | Kind::Scatter => {
                    plot.cartesian(ui, id, kind, &c.design)
                }
                Kind::Bar | Kind::Funnel => plot.blocks(ui, id, kind == Kind::Funnel),
                Kind::Pie | Kind::Ring => plot.round(kind == Kind::Ring),
                Kind::Treemap => plot.treemap(),
                Kind::Text => None,
            },
        }
    }?;
    let base = caption.as_deref().unwrap_or_else(|| plot.name(hit));
    let custom = (!c.design.tip.trim().is_empty()).then(|| {
        let tip = &c.design.tip;
        if tip.contains("{key}") || tip.contains("{value}") {
            let formatted = if c.design.style == 1 || c.options.mode == GEO {
                number(hit.value, false)
            } else {
                plot.fmt(hit.value, false)
            };
            crate::designer::expand_text(tip, &[("{key}", base), ("{value}", &formatted)])
        } else {
            crate::designer::expand_text("{tip} · {key}", &[("{tip}", tip), ("{key}", base)])
        }
    });
    tooltip(
        ui,
        pointer?,
        id,
        custom.as_deref().unwrap_or(base),
        hit,
        &c.design,
    );
    if kind != Kind::Card && c.options.mode != GAUGE && hit.index.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if ui.input(|i| i.pointer.primary_clicked()) {
            return Some(plot.data[hit.index?].0.clone());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_geometry_stays_finite_when_resized() {
        let ctx = egui::Context::default();
        let data: Vec<_> = (0..40)
            .map(|i| (format!("Kategorie {i}"), f64::from(i + 1)))
            .collect();
        let signed = vec![("1".into(), -5.0), ("2".into(), 5.0), ("3".into(), -0.5)];
        for size in [vec2(104.0, 76.0), vec2(312.0, 183.0)] {
            for series in [&data, &signed] {
                let frame = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        for (id, kind) in [
                            Kind::Column,
                            Kind::Bar,
                            Kind::Line,
                            Kind::Area,
                            Kind::Pie,
                            Kind::Ring,
                            Kind::Table,
                            Kind::Card,
                            Kind::Scatter,
                            Kind::Funnel,
                            Kind::Treemap,
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let rect = Rect::from_min_size(pos2(20.0, 20.0), size);
                            assert_eq!(paint(ui, rect, kind, series, INK, true, id), None);
                        }
                    });
                });
                let primitives = ctx.tessellate(frame.shapes, frame.pixels_per_point);
                assert!(!primitives.is_empty());
                for primitive in primitives {
                    if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                        assert!(mesh
                            .vertices
                            .iter()
                            .all(|v| v.pos.x.is_finite() && v.pos.y.is_finite()));
                    }
                }
            }
        }
    }

    #[test]
    fn table_click_returns_exact_category_without_renaming_it() {
        let ctx = egui::Context::default();
        let data = vec![("München".to_owned(), 3.0), ("Bonn".to_owned(), 2.0)];
        let pos = pos2(55.0, 57.0);
        let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(260.0, 145.0));
        let mut selected = None;
        for pressed in [None, Some(true), Some(false)] {
            let mut input = egui::RawInput::default();
            input.events.push(egui::Event::PointerMoved(pos));
            if let Some(pressed) = pressed {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    selected = paint(ui, rect, Kind::Table, &data, INK, true, 1);
                });
            });
        }
        assert_eq!(selected.as_deref(), Some("München"));
    }

    #[test]
    fn numbers_are_localized() {
        assert_eq!(number(-12345.625, false), "-12.345,625");
        assert_eq!(number(3_500_000.0, true), "3,5 Mio.");
        assert_eq!(number(-0.0, true), "0");
        assert_eq!(coordinate("1.234,75"), Some(1234.75));
        assert_eq!(coordinate("NaN"), None);
        assert_eq!(coordinate("Nord"), None);
    }

    #[test]
    fn scales_handle_signed_extremes() {
        for (min, max) in [
            (-27.0, 0.0),
            (-f64::MAX, f64::MAX),
            (0.0, f64::from_bits(1)),
            (0.0, 0.0),
        ] {
            let scale = Scale::new([min, max].into_iter(), 5, true);
            assert!((0.0..=1.0).contains(&scale.at(0.0)));
            assert!(scale.at(min) <= scale.at(0.0) && scale.at(max) >= scale.at(0.0));
            assert!(scale.intervals < 12);
            assert!(scale.ticks().all(|(f, v)| f.is_finite() && v.is_finite()));
        }
    }

    #[test]
    fn grouping_preserves_total_and_tile_areas() {
        let data = vec![
            ("Weitere".into(), 5.0),
            ("B".into(), 3.0),
            ("C".into(), 2.0),
            ("D".into(), 0.0),
        ];
        let parts = shares(&data, 2).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].index, Some(0));
        assert_eq!(parts[1].index, None);
        assert_eq!(parts[1].value, 5.0);
        let mut tiles = Vec::new();
        split_tiles(
            Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0)),
            &parts,
            &mut tiles,
        );
        assert_eq!(tiles.len(), 2);
        assert_eq!(tiles[0].0.area(), 10000.0);
        assert_eq!(tiles[1].0.area(), 10000.0);
        assert!(shares(&[("x".into(), -2.0)], 2).is_err());
        assert!(shares(&[("x".into(), 0.0)], 2).is_err());
    }
}
