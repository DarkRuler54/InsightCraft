//! Canvas editor. Only visual properties belong to the book.
use crate::locale::tr;
use crate::*;
use serde::{Deserialize, Serialize};
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MapStyle {
    pub view: usize,
    pub layer: usize,
    pub night: bool,
    pub no_grid: bool,
    pub no_land: bool,
    pub radius: u8,
}
impl MapStyle {
    fn valid(&self) -> bool {
        self.view <= 5 && self.layer <= 2 && self.radius <= 12
    }
    fn configure(&mut self, ui: &mut Ui) {
        ui.collapsing(tr("Offline-Karte","Offline map"),|ui|{
            ui.label(tr("Ausschnitt","Region"));
            combo(ui,"map_view",&[tr("Welt","World"),tr("Daten einpassen","Fit data"),tr("Europa","Europe"),tr("Mitteleuropa","Central Europe"),tr("Nordamerika","North America"),tr("Asien","Asia")],&mut self.view);
            ui.label(tr("Darstellung","Layer"));
            combo(ui,"map_layer",&[tr("Punkte","Points"),tr("Dichte","Density"),tr("Dichte und Punkte","Density and points")],&mut self.layer);
            ui.checkbox(&mut self.night,tr("Dunkel","Dark"));
            ui.checkbox(&mut self.no_grid,tr("Ohne Gradnetz","Hide grid"));
            ui.checkbox(&mut self.no_land,tr("Ohne Küstenlinien","Hide coastline"));
            ui.add(DragValue::new(&mut self.radius).range(0..=12).prefix(tr("Radius ","Radius ")));
            ui.small(tr("Radius 0 verwendet den Standardwert. Dichte zählt sichtbare Koordinaten pro Rasterzelle.","Radius 0 uses the default. Density counts visible points per grid cell."));
        });
    }
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    pub visual_id: u32,
    pub skip: Vec<u32>,
    pub click_op: Option<usize>,
    pub map: MapStyle,
    pub format: usize,
    pub decimals: usize,
    pub hidden: bool,
    pub locked: bool,
    pub group: u32,
    pub style: usize,
    pub top: usize,
    pub reference: Option<f64>,
    pub average: bool,
    pub trend: bool,
    pub tip: String,
    pub mute: bool,
    pub sync: bool,
    pub target_page: String,
    pub switch_metric: bool,
}
impl Design {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub fn valid(&self) -> bool {
        !self.skip.contains(&0)
            && self
                .click_op
                .is_none_or(|o| o == 0 || (7..=10).contains(&o))
            && self.map.valid()
            && self.style < STYLES.len()
            && self.format < 8
            && self.decimals <= 6
            && self.reference.is_none_or(f64::is_finite)
            && self.top <= 10000
            && self.tip.len() <= 2048
    }
    pub fn reset_plot(&mut self) {
        self.style = 0;
        self.top = 0;
        self.reference = None;
        self.average = false;
        self.trend = false;
        self.sync = false;
        self.click_op = None;
        self.switch_metric = false;
    }
}
pub const STYLES: [(&str, &str); 12] = [
    ("Standard", "Default"),
    ("Histogramm", "Histogram"),
    ("Boxplot", "Box plot"),
    ("Heatmap", "Heat map"),
    ("Pareto", "Pareto"),
    ("Radar", "Radar"),
    ("Sparkline", "Sparkline"),
    ("Kalender", "Calendar"),
    ("Blasen", "Bubbles"),
    ("Kleine Vielfache", "Small multiples"),
    ("Sankey", "Sankey"),
    ("Gantt", "Gantt"),
];
/// Expand only placeholders in the original template. Titles and filter
/// values can be external data containing literal braces or long text.
pub fn expand_text(template: &str, fields: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while !rest.is_empty() && out.len() < 4096 {
        if let Some((token, value)) = fields.iter().find(|(token, _)| rest.starts_with(*token)) {
            let bytes = 4096 - out.len();
            out.push_str(&value[..value.floor_char_boundary(bytes)]);
            if value.len() > bytes {
                break;
            }
            rest = &rest[token.len()..];
        } else {
            let ch = rest.chars().next().unwrap();
            if out.len() + ch.len_utf8() > 4096 {
                break;
            }
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}
impl Page {
    pub fn dimensions(&self) -> (f32, f32) {
        self.paper_size
            .map(|[w, h]| (w as f32, h as f32))
            .unwrap_or(SIZES[self.size])
    }
    pub fn display_title(&self, c: &Chart, book: &Book) -> String {
        if c.title.is_empty() {
            return c.heading(book);
        }
        self.expand_title(c, book, &self.filters, false)
    }
    pub(crate) fn expand_title(
        &self,
        c: &Chart,
        book: &Book,
        filters: &[Filter],
        published: bool,
    ) -> String {
        if !c.title.contains('{') {
            return c.title.clone();
        }
        let terms = filters
            .iter()
            .map(|f| f.term.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let table = book.tables.get(c.table).map_or("", |t| t.name.as_str());
        let category = c.axis_name(book).unwrap_or_default();
        let metric = if !c.options.measure.is_empty() {
            if published {
                tr("Kennzahl", "Measure")
            } else {
                c.options.measure.as_str()
            }
        } else {
            book.tables
                .get(c.table)
                .and_then(|t| t.columns.get(c.y?))
                .map_or("", String::as_str)
        };
        expand_text(
            &c.title,
            &[
                ("{page}", &self.name),
                ("{table}", table),
                ("{axis}", &category),
                ("{metric}", metric),
                (
                    "{filter}",
                    if terms.is_empty() {
                        tr("Alle", "All")
                    } else {
                        &terms
                    },
                ),
            ],
        )
    }
}
impl Book {
    pub fn visible_report(&self) -> std::borrow::Cow<'_, Book> {
        if self
            .pages
            .iter()
            .flat_map(|p| &p.charts)
            .any(|c| c.design.hidden)
        {
            let mut clone = self.clone();
            for p in &mut clone.pages {
                p.charts.retain(|c| !c.design.hidden);
            }
            std::borrow::Cow::Owned(clone)
        } else {
            std::borrow::Cow::Borrowed(self)
        }
    }
}
type Bounds = [f32; 4];
type Palette = [[u8; 3]; 6];
const OCEAN: Palette = [
    [19, 124, 141],
    [47, 117, 207],
    [117, 78, 174],
    [218, 138, 39],
    [39, 148, 91],
    [188, 75, 92],
];
const EARTH: Palette = [
    [50, 100, 77],
    [196, 104, 51],
    [114, 118, 65],
    [128, 77, 64],
    [63, 113, 139],
    [207, 155, 52],
];
const VIOLET: Palette = [
    [106, 62, 171],
    [46, 112, 189],
    [185, 74, 128],
    [76, 154, 144],
    [183, 120, 54],
    [77, 78, 145],
];
type Paint = ([u8; 3], bool, bool, f64, usize, usize);
struct Drag {
    from: Pos2,
    origin: Vec<(usize, Bounds)>,
}
#[derive(Default)]
pub struct Designer {
    pub calendar_day: Option<i64>,
    pub scenario: crate::scenario::Scenario,
    pub search: crate::relative::Search,
    pub open: bool,
    primary: Option<(usize, usize)>,
    many: Vec<usize>,
    format: Option<Paint>,
    drag: Option<Drag>,
    pub marquee: Option<Pos2>,
    palette: Option<Palette>,
    snap: bool,
    guides: bool,
}
impl Designer {
    pub fn clear(&mut self) {
        self.primary = None;
        self.many.clear();
        self.release();
    }
    pub fn release(&mut self) {
        self.drag = None;
        self.marquee = None;
    }
}
fn extent(items: &[(usize, Bounds)]) -> Bounds {
    let (mut lo, mut hi) = (Vec2::splat(1.), Vec2::ZERO);
    for (_, [x, y, w, h]) in items {
        lo = lo.min(vec2(*x, *y));
        hi = hi.max(vec2(x + w, y + h));
    }
    [lo.x, lo.y, hi.x, hi.y]
}
fn shift(items: &[(usize, Bounds)], delta: Vec2, charts: &mut [Chart]) {
    let [x, y, r, b] = extent(items);
    let delta = delta.max(-vec2(x, y)).min(vec2(1. - r, 1. - b));
    for &(j, [x, y, w, h]) in items {
        charts[j].bounds = [(x + delta.x).max(0.), (y + delta.y).max(0.), w, h];
    }
}
fn next_group(charts: &[Chart]) -> u32 {
    let used: std::collections::HashSet<_> = charts.iter().map(|c| c.design.group).collect();
    (1..=u32::MAX).find(|n| !used.contains(n)).unwrap()
}
fn available_visual_ids(charts: &[Chart]) -> impl Iterator<Item = u32> {
    let used: std::collections::HashSet<_> = charts
        .iter()
        .flat_map(|c| std::iter::once(c.design.visual_id).chain(c.design.skip.iter().copied()))
        .collect();
    (1..=u32::MAX).filter(move |id| !used.contains(id))
}
impl Studio {
    fn active_ids(&self) -> Vec<usize> {
        let Some(i) = self.selected else {
            return Vec::new();
        };
        let charts = &self.book.pages[self.page].charts;
        if i >= charts.len() {
            return Vec::new();
        }
        let mut ids = if self.designer.primary == Some((self.page, i)) {
            self.designer.many.clone()
        } else if charts[i].design.group != 0 {
            // Undo discards the temporary selection, but may restore a group.
            (0..charts.len()).filter(|&j| self.on_canvas(j)).collect()
        } else {
            vec![i]
        };
        ids.retain(|&j| j < charts.len());
        ids.sort_unstable();
        ids.dedup();
        ids
    }
    pub fn on_canvas(&self, i: usize) -> bool {
        let Some(j) = self.selected else { return false };
        if j == i {
            return true;
        }
        if self.designer.primary == Some((self.page, j)) {
            return self.designer.many.contains(&i);
        }
        let charts = &self.book.pages[self.page].charts;
        charts
            .get(j)
            .zip(charts.get(i))
            .is_some_and(|(active, other)| {
                active.design.group != 0
                    && active.design.group == other.design.group
                    && !other.design.hidden
            })
    }
    fn pick_ids(&mut self, mut ids: Vec<usize>) {
        ids.retain(|&j| j < self.book.pages[self.page].charts.len());
        self.selected = ids.last().copied();
        self.designer.primary = self.selected.map(|i| (self.page, i));
        self.designer.many = ids;
        if let Some(i) = self.selected {
            self.tab = self.book.pages[self.page].charts[i].table;
        }
    }
    pub fn select_chart(&mut self, i: usize, toggle: bool, dragging: bool) {
        if dragging && self.on_canvas(i) {
            return;
        }
        let mut ids = if toggle {
            self.active_ids()
        } else {
            Vec::new()
        };
        let charts = &self.book.pages[self.page].charts;
        let group = charts[i].design.group;
        let belongs = |j: usize| {
            i == j || (group != 0 && charts[j].design.group == group && !charts[j].design.hidden)
        };
        let add = !toggle || !ids.contains(&i);
        ids.retain(|&j| !belongs(j));
        if add {
            ids.extend((0..charts.len()).filter(|&j| j != i && belongs(j)));
            ids.push(i)
        }
        self.pick_ids(ids);
    }
    pub fn pick_box(&mut self, r: Rect, page: Rect) {
        let charts = &self.book.pages[self.page].charts;
        let mut ids = Vec::new();
        for (i, c) in charts.iter().enumerate() {
            let [x, y, w, h] = c.bounds;
            if !c.design.hidden
                && r.intersects(Rect::from_min_size(
                    page.min + page.size() * vec2(x, y),
                    page.size() * vec2(w, h),
                ))
            {
                ids.push(i);
            }
        }
        let groups: Vec<_> = ids
            .iter()
            .map(|&i| charts[i].design.group)
            .filter(|&g| g != 0)
            .collect();
        ids.extend(
            (0..charts.len())
                .filter(|&j| !charts[j].design.hidden && groups.contains(&charts[j].design.group)),
        );
        ids.sort_unstable();
        ids.dedup();
        self.pick_ids(ids);
    }
    pub fn remove_selection(&mut self) {
        let ids = self.active_ids();
        if ids.is_empty()
            || ids
                .iter()
                .any(|&i| self.book.pages[self.page].charts[i].design.locked)
        {
            return;
        }
        self.mark();
        let charts = &mut self.book.pages[self.page].charts;
        for &i in ids.iter().rev() {
            charts.remove(i);
        }
        let alive: std::collections::HashSet<_> =
            charts.iter().map(|c| c.design.visual_id).collect();
        for c in charts {
            c.design.skip.retain(|id| alive.contains(id));
            if c.design.skip.is_empty() {
                c.design.click_op = None;
            }
        }
        self.designer.clear();
        self.selected = None;
    }
    pub fn duplicate_selection(&mut self) {
        self.copy_selection_to(self.page);
    }
    fn copy_selection_to(&mut self, page: usize) {
        let ids = self.active_ids();
        if ids.is_empty() {
            return;
        }
        self.mark();
        let mut copies: Vec<_> = ids
            .iter()
            .map(|&j| self.book.pages[self.page].charts[j].clone())
            .collect();
        let charts = &mut self.book.pages[page].charts;
        let first = charts.len();
        if page == self.page {
            if copies.len() == 1 {
                let c = &mut copies[0];
                for j in 0..2 {
                    c.bounds[j] = (c.bounds[j] + 0.04).min((1. - c.bounds[j + 2]).max(0.));
                }
                c.place(charts);
            } else {
                let origin: Vec<_> = copies
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (i, c.bounds))
                    .collect();
                shift(&origin, Vec2::splat(0.035), &mut copies);
            }
        }
        let mut new_ids = std::collections::HashMap::new();
        let mut targets = std::collections::HashMap::new();
        let mut available = available_visual_ids(charts);
        for mut c in copies {
            c.design.locked = false;
            c.design.visual_id = if page == self.page && c.design.visual_id != 0 {
                let fresh = available.next().unwrap();
                targets.insert(c.design.visual_id, fresh);
                fresh
            } else {
                0
            };
            c.design.click_op = None;
            if page != self.page {
                c.design.skip.clear();
            }
            c.design.hidden = false;
            if c.design.group != 0 {
                c.design.group = *new_ids
                    .entry(c.design.group)
                    .or_insert_with(|| next_group(charts));
            }
            charts.push(c);
        }
        // Preserve the filter behavior of a duplicated comparison visual. Its
        // new identifier lets users edit the two targets independently.
        if !targets.is_empty() {
            for c in charts.iter_mut() {
                let extra: Vec<_> = c
                    .design
                    .skip
                    .iter()
                    .filter_map(|id| targets.get(id).copied())
                    .collect();
                c.design.skip.extend(extra);
            }
        }
        let ids = (first..charts.len()).collect();
        if page != self.page {
            self.switch_page(page);
        }
        self.pick_ids(ids);
    }
    fn group_selection(&mut self, set: bool) {
        let ids = self.active_ids();
        if ids.is_empty() || (set && ids.len() < 2) {
            return;
        }
        let g = if set {
            next_group(&self.book.pages[self.page].charts)
        } else {
            0
        };
        self.mark();
        for j in ids {
            self.book.pages[self.page].charts[j].design.group = g;
        }
    }
    fn origins(&self) -> Vec<(usize, Bounds)> {
        let charts = &self.book.pages[self.page].charts;
        self.active_ids()
            .into_iter()
            .filter(|&j| !charts[j].design.locked && !charts[j].design.hidden)
            .map(|j| (j, charts[j].bounds))
            .collect()
    }
    pub fn drag_layout(&mut self, ui: &Ui, page: Rect, i: usize, resize: bool) {
        let Some(pt) = ui.input(|s| s.pointer.interact_pos()) else {
            return;
        };
        if self.designer.drag.is_none() {
            if self.book.pages[self.page].charts[i].design.locked {
                return;
            }
            let origin = self.origins();
            if origin.is_empty() {
                return;
            }
            self.mark();
            self.cache = Some(self.book.masks(self.page));
            let count = self.book.pages[self.page].charts.len();
            self.series.resize_with(count, || None);
            self.analyses.resize_with(count, Analysis::default);
            let from = ui.input(|s| s.pointer.press_origin()).unwrap_or(pt);
            self.designer.drag = Some(Drag { origin, from });
        }
        let d = self.designer.drag.as_ref().unwrap();
        let Some(&(_, b)) = d.origin.iter().find(|(j, _)| *j == i) else {
            return;
        };
        let mut delta = (pt - d.from) / page.size();
        let paper = self.book.pages[self.page].dimensions();
        let charts = &mut self.book.pages[self.page].charts;
        for axis in 0..2 {
            let base = b[axis] + if resize { b[axis + 2] } else { 0. };
            if self.designer.snap {
                let grid = 8. / [paper.0, paper.1][axis];
                delta[axis] = ((base + delta[axis]) / grid).round() * grid - base;
            }
            if self.designer.guides {
                let mut best = 5. / page.size()[axis];
                let mut line_at = None;
                let anchors = if resize {
                    vec![base]
                } else {
                    vec![base, base + b[axis + 2] / 2., base + b[axis + 2]]
                };
                let edges = [0., 0.5, 1.].into_iter().chain(
                    charts
                        .iter()
                        .enumerate()
                        .filter(|(k, c)| !c.design.hidden && !d.origin.iter().any(|(j, _)| j == k))
                        .flat_map(|(_, c)| {
                            let a = c.bounds[axis];
                            let w = c.bounds[axis + 2];
                            [a, a + w / 2., a + w]
                        }),
                );
                for edge in edges {
                    for &anchor in &anchors {
                        let shift = edge - anchor;
                        let error = (delta[axis] - shift).abs();
                        if error < best {
                            best = error;
                            line_at = Some((edge, shift));
                        }
                    }
                }
                if let Some((edge, shift)) = line_at {
                    delta[axis] = shift;
                    let mut seg = [page.min, page.max];
                    for pt in &mut seg {
                        pt[axis] = page.min[axis] + edge * page.size()[axis];
                    }
                    ui.ctx()
                        .layer_painter(LayerId::new(Order::Foreground, ui.id().with("guides")))
                        .with_clip_rect(ui.clip_rect())
                        .line_segment(seg, Stroke::new(1f32, Color32::from_rgb(189, 66, 156)));
                }
            }
        }
        if resize {
            let [x, y, w, h] = b;
            charts[i].bounds = [
                x,
                y,
                (w + delta.x).clamp(0.1, (1. - x).max(0.1)),
                (h + delta.y).clamp(0.08, (1. - y).max(0.08)),
            ];
        } else {
            shift(&d.origin, delta, charts);
        }
    }
    fn align_layout(&mut self, axis: usize, mode: usize) {
        let mut items = self.origins();
        if items.len() < 2 {
            return;
        }
        let bbox = extent(&items);
        let left = bbox[axis];
        let right = bbox[axis + 2];
        if mode == 3 {
            items.sort_by(|a, b| a.1[axis].total_cmp(&b.1[axis]));
            let free = right - left - items.iter().map(|(_, b)| b[axis + 2]).sum::<f32>();
            if free < -0.0001 {
                self.message(tr(
                    "Zu wenig Platz für gleichmäßige Abstände.",
                    "Not enough room for equal spacing.",
                ));
                return;
            }
            let gap = free.max(0.) / (items.len() - 1) as f32;
            let mut x = left;
            for (_, b) in &mut items {
                b[axis] = x;
                x += b[axis + 2] + gap;
            }
        } else {
            for (_, b) in &mut items {
                let offset = (right - left - b[axis + 2]).max(0.);
                b[axis] = left + offset * mode as f32 * 0.5;
            }
        }
        self.mark();
        for (j, b) in items {
            self.book.pages[self.page].charts[j].bounds = b;
        }
    }
    pub fn design_key(&mut self, ctx: &Context) -> bool {
        let key = |m, k| ctx.input_mut(|s| s.consume_key(m, k));
        if key(Modifiers::CTRL, Key::L) {
            self.designer.open = !self.designer.open;
        } else if key(Modifiers::CTRL, Key::A) {
            let ids = self.book.pages[self.page]
                .charts
                .iter()
                .enumerate()
                .filter_map(|(i, c)| (!c.design.hidden).then_some(i))
                .collect();
            self.pick_ids(ids);
        } else if key(Modifiers::CTRL | Modifiers::SHIFT, Key::G) {
            self.group_selection(false);
        } else if key(Modifiers::CTRL, Key::G) {
            self.group_selection(true);
        } else {
            return false;
        }
        true
    }

    fn file_palette(&mut self, write: bool) {
        let dlg = rfd::FileDialog::new().add_filter("InsightCraft · JSON", &["json"]);
        let Some(p) = (if write {
            dlg.set_file_name("InsightCraft.json").save_file()
        } else {
            dlg.pick_file()
        }) else {
            return;
        };
        let mut run = || -> Result<(), String> {
            if !local(&p) || !extension(&p, "json") {
                return Err(tr("Lokale JSON-Datei wählen.", "Choose a local JSON file.").into());
            }
            if write {
                let data = serde_json::to_vec_pretty(&self.designer.palette.unwrap_or(OCEAN))
                    .map_err(|e| e.to_string())?;
                write_new(&p, &data)
            } else {
                use std::io::Read;
                let mut data = Vec::new();
                fs::File::open(&p)
                    .and_then(|f| f.take(4097).read_to_end(&mut data))
                    .map_err(|e| e.to_string())?;
                if data.len() > 4096 {
                    return Err(tr("Datei zu groß.", "File too large.").into());
                }
                self.designer.palette = Some(serde_json::from_slice(&data).map_err(|_| {
                    tr(
                        "Sechs RGB-Farben im JSON-Format erforderlich.",
                        "Expected six RGB colors in JSON format.",
                    )
                })?);
                Ok(())
            }
        };

        if let Err(e) = run() {
            self.message(&e);
        }
    }
    fn design_palette(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let p = self.designer.palette.get_or_insert(OCEAN);
            for (name, colors) in [
                (tr("Meer", "Ocean"), OCEAN),
                (tr("Erde", "Earth"), EARTH),
                (tr("Violett", "Violet"), VIOLET),
            ] {
                if ui.selectable_label(*p == colors, name).clicked() {
                    *p = colors;
                }
            }
        });
        ui.horizontal(|ui| {
            for c in self.designer.palette.get_or_insert(OCEAN) {
                ui.color_edit_button_srgb(c);
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (all, text) in [
                (false, tr("Auf Seite anwenden", "Apply to page")),
                (true, tr("Alle Seiten", "All pages")),
            ] {
                if ui.button(text).clicked() {
                    let pal = self.designer.palette.unwrap_or(OCEAN);
                    self.mark();
                    for (n, page) in self.book.pages.iter_mut().enumerate() {
                        if all || self.page == n {
                            for (i, c) in page.charts.iter_mut().enumerate() {
                                if !c.design.locked {
                                    c.color = pal[i % pal.len()];
                                }
                            }
                        }
                    }
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Palette laden", "Load palette")).clicked() {
                self.file_palette(false);
            }
            if ui.button(tr("Palette speichern", "Save palette")).clicked() {
                self.file_palette(true);
            }
        });
    }
    fn design_layers(&mut self, ui: &mut Ui) {
        ui.label(tr(
            "Vorderste Ebene oben. Das Schloss schützt Position, Größe und Löschen.",
            "Front layer first. Locks protect geometry and prevent deletion.",
        ));
        for i in (0..self.book.pages[self.page].charts.len()).rev() {
            let c = &self.book.pages[self.page].charts[i];
            let mut hidden = c.design.hidden;
            let mut locked = c.design.locked;
            let mut title = c.heading(&self.book).replace(['\n', '\r'], " ");
            if c.design.group > 0 {
                title = format!("G{} · {title}", c.design.group);
            }
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    let lock_changed = ui.toggle_value(&mut locked, tr("Fest", "Lock")).changed();
                    let hide_changed = ui.toggle_value(&mut hidden, tr("Aus", "Hide")).changed();
                    if lock_changed || hide_changed {
                        self.mark();
                        let d = &mut self.book.pages[self.page].charts[i].design;
                        d.hidden = hidden;
                        d.locked = locked;
                        if hidden && self.on_canvas(i) {
                            self.pick_ids(vec![]);
                        }
                    }
                    if ui
                        .add(Button::new(title).selected(self.on_canvas(i)).truncate())
                        .clicked()
                        && !hidden
                    {
                        self.select_chart(i, ui.input(|s| s.modifiers.ctrl), false);
                    }
                });
            });
        }
    }
    fn design_active(&mut self, ui: &mut Ui, i: usize) {
        let ids = self.active_ids();
        let c = &self.book.pages[self.page].charts[i];
        let (w, h) = self.book.pages[self.page].dimensions();
        let [x, y, a, b] = c.bounds;
        let mut values = [x * w, y * h, a * w, b * h];
        let mut geometry = false;
        ui.strong(format!("{} {}", ids.len(), tr("ausgewählt", "selected")));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(ids.len() >= 2, Button::new(tr("Gruppieren", "Group")))
                .clicked()
            {
                self.group_selection(true);
            }
            if ui.button(tr("Aufheben", "Ungroup")).clicked() {
                self.group_selection(false);
            }
            if ui.button(tr("Duplizieren", "Duplicate")).clicked() {
                self.duplicate_selection();
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Format kopieren", "Copy format")).clicked() {
                let c = &self.book.pages[self.page].charts[i];
                self.designer.format = Some((
                    c.color,
                    c.labels,
                    c.options.conditional,
                    c.options.threshold,
                    c.design.format,
                    c.design.decimals,
                ));
            }
            if ui
                .add_enabled(
                    self.designer.format.is_some(),
                    Button::new(tr("Übertragen", "Apply format")),
                )
                .clicked()
            {
                let (color, labels, conditional, threshold, fmt, decimals) =
                    self.designer.format.unwrap();
                self.mark();
                for &j in &ids {
                    let c = &mut self.book.pages[self.page].charts[j];
                    c.color = color;
                    c.labels = labels;
                    c.options.conditional = conditional;
                    c.options.threshold = threshold;
                    c.design.format = fmt;
                    c.design.decimals = decimals;
                }
            }
        });
        ui.add_enabled_ui(!self.book.pages[self.page].charts[i].design.locked, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (j, prefix) in ["X ", "Y ", tr("B ", "W "), "H "].iter().enumerate() {
                    let max = [w - a * w, h - b * h, w - x * w, h - y * h][j];
                    let min = [0., 0., 0.1 * w, 0.08 * h][j];
                    geometry |= ui
                        .add(
                            DragValue::new(&mut values[j])
                                .range(min..=max.max(min))
                                .prefix(*prefix)
                                .max_decimals(1),
                        )
                        .changed();
                }
            });
        });
        if geometry {
            self.mark();
            let nw = (values[2] / w).clamp(0.1, 1.);
            let nh = (values[3] / h).clamp(0.08, 1.);
            self.book.pages[self.page].charts[i].bounds = [
                (values[0] / w).clamp(0., 1. - nw),
                (values[1] / h).clamp(0., 1. - nh),
                nw,
                nh,
            ];
        }
        if ids.len() > 1 {
            for (axis, line) in [
                [
                    tr("Links", "Left"),
                    tr("Mitte", "Center"),
                    tr("Rechts", "Right"),
                    tr("Abstand X", "Space X"),
                ],
                [
                    tr("Oben", "Top"),
                    tr("Mitte", "Center"),
                    tr("Unten", "Bottom"),
                    tr("Abstand Y", "Space Y"),
                ],
            ]
            .iter()
            .enumerate()
            {
                ui.horizontal_wrapped(|ui| {
                    for (mode, &label) in line.iter().enumerate() {
                        if ui.small_button(label).clicked() {
                            self.align_layout(axis, mode);
                        }
                    }
                });
            }
        }
        ui.horizontal_wrapped(|ui| {
            for (front, text) in [
                (true, tr("Ganz nach vorn", "Bring to front")),
                (false, tr("Ganz nach hinten", "Send to back")),
            ] {
                if ui.button(text).clicked() {
                    self.mark();
                    let charts = &mut self.book.pages[self.page].charts;
                    let moved: Vec<_> = ids.iter().rev().map(|&j| charts.remove(j)).collect();
                    let at = if front { charts.len() } else { 0 };
                    charts.splice(at..at, moved.into_iter().rev());
                    self.pick_ids((at..at + ids.len()).collect());
                }
            }
        });
        if self.book.pages.len() > 1 {
            ui.menu_button(tr("Auf andere Seite kopieren", "Copy to page"), |ui| {
                for n in 0..self.book.pages.len() {
                    if n != self.page && ui.button(&self.book.pages[n].name).clicked() {
                        self.copy_selection_to(n);
                        ui.close_menu();
                        break;
                    }
                }
            });
        }
    }
    pub fn design_window(&mut self, ctx: &Context) {
        let mut open = self.designer.open;
        if !open || self.dialog != Dialog::None || self.hub.panel != workspace::Panel::None {
            return;
        }
        Window::new(tr("Layout und Ebenen","Layout and layers")).id(Id::new("design17")).open(&mut open)
            .default_width(308.).default_pos(pos2(72.,170.)).min_width(243.).max_height((ctx.screen_rect().height()-110.).max(230.)).vscroll(true).show(ctx,|ui|{
            ui.small(tr("Strg + Klick erweitert die Auswahl. Ein Rahmen auf freier Fläche markiert mehrere Objekte.","Ctrl + click extends the selection. Drag on empty space to select visuals."));
            ui.horizontal_wrapped(|ui|{
                ui.checkbox(&mut self.designer.snap,tr("8-px-Raster","8 px grid"));
                ui.checkbox(&mut self.designer.guides,tr("Hilfslinien","Smart guides"));
            });
            ui.separator();
            if let Some(i)=self.selected{self.design_active(ui,i);if let Some(active)=self.selected{self.scenario_ui(ui,active);}ui.separator();}
            CollapsingHeader::new(tr("Ebenen","Layers")).default_open(true).show(ui,|ui|self.design_layers(ui));
            ui.collapsing(tr("Seitenmaße","Page dimensions"),|ui|{
                let p=&self.book.pages[self.page];
                let (w,h)=p.dimensions();
                let mut dims=[w as u32,h as u32];
                ui.horizontal_wrapped(|ui|{
                    let mut changed=false;
                    for (s,n) in [tr("Breite ","Width "),tr("Höhe ","Height ")].iter().zip(&mut dims){changed|=ui.add(DragValue::new(n).prefix(*s).range(240..=8192)).changed();}
                    let reset=ui.button("Standard").clicked();
                    if changed||reset{self.mark();self.book.pages[self.page].paper_size=(!reset).then_some(dims);self.zoom=0.;}
                });
            });
            ui.collapsing(tr("Farbpaletten","Color palettes"),|ui|self.design_palette(ui));
        });
        self.designer.open = open;
    }
    pub fn insight_format(&self, ui: &mut Ui, c: &mut Chart) -> bool {
        let d = &mut c.design;
        let old = d.clone();
        if c.options.mode == GEO {
            d.map.configure(ui);
        }
        if c.kind != Kind::Text && !matches!(c.options.mode, SLICER | GEO) {
            ui.label(tr("Zahlenformat", "Number format"));
            if combo(
                ui,
                "visual_format",
                &[
                    tr("Automatisch", "Auto"),
                    tr("Dezimal", "Decimal"),
                    "EUR",
                    "USD",
                    "% (×100)",
                    tr("Tausend", "Thousands"),
                    tr("Millionen", "Millions"),
                    "% (×1)",
                ],
                &mut d.format,
            ) && d.format > 0
            {
                d.decimals = 2;
            }
            if d.format > 0 {
                ui.add(
                    DragValue::new(&mut d.decimals)
                        .range(0..=6)
                        .suffix(tr(" Stellen", " places")),
                );
            }
        }
        ui.collapsing(tr("Interaktion","Interactions"),|ui|{
            ui.small(tr("Im Titel oder Text ersetzen {page} und {filter} den Seitennamen und die Filterwerte.","Use {page} and {filter} in titles or text to show page name and filter values."));
            if c.kind!=Kind::Text{
                ui.checkbox(&mut d.mute,tr("Klick ohne Filter","Disable click filter"));
                ui.checkbox(&mut d.sync,tr("Alle Seiten filtern","Filter all pages"));
                if c.options.mode==0 && !c.options.raw_points{
                    ui.checkbox(&mut d.switch_metric,tr("Kennzahlen im Viewer wechseln","Switch measures in Viewer"));
                }
                ui.label(tr("Tooltip · {key} {value}","Tooltip · {key} {value}"));
                ui.add(TextEdit::singleline(&mut d.tip).char_limit(240));
            }
            ui.label(if c.kind==Kind::Text{tr("Seitenknopf","Page button")}else{tr("Detailseite","Drillthrough page")});
            let mut choices=vec![tr("Keine","None")];
            choices.extend(self.book.pages.iter().map(|p|p.name.as_str()));
            let mut selected=choices.iter().position(|&n|n==d.target_page).unwrap_or_default();
            if combo(ui,"target_page",&choices,&mut selected){
                d.target_page=if selected==0{String::new()}else{choices[selected].to_string()};
            }
            if !d.target_page.is_empty(){ui.small(tr("Im Entwurf mit Alt + Klick öffnen.","Alt + click opens the page in design mode."));}
        });
        if c.options.mode == 0
            && !matches!(c.kind, Kind::Card | Kind::Text)
            && !c.options.raw_points
        {
            ui.collapsing(tr("Rang und Linien", "Ranking and lines"), |ui| {
                ui.label(tr("Top N · 0 = alle", "Top N · 0 = all"));
                ui.add(DragValue::new(&mut d.top).range(0..=10000));
                if matches!(c.kind, Kind::Column | Kind::Area | Kind::Line) && d.style == 0 {
                    ui.checkbox(&mut d.average, tr("Durchschnitt", "Mean line"));
                    ui.checkbox(&mut d.trend, tr("Linearer Trend", "Linear trend"));
                    let mut show = d.reference.is_some();
                    if ui
                        .checkbox(&mut show, tr("Referenzlinie", "Reference line"))
                        .changed()
                    {
                        d.reference = show.then_some(0.);
                    }
                    if let Some(reference) = &mut d.reference {
                        ui.add(DragValue::new(reference).speed(0.1));
                    }
                }
            });
        }
        *d != old
    }
    pub fn chart_gallery(&mut self, ui: &mut Ui) {
        let selected = self
            .selected
            .map_or(0, |i| self.book.pages[self.page].charts[i].design.style);
        let (de, en) = STYLES[selected];
        let label = if selected == 0 {
            tr("Weitere Diagramme", "More charts")
        } else {
            tr(de, en)
        };
        ui.menu_button(label, |ui| {
            for (style, &(de, en)) in STYLES.iter().enumerate().skip(1) {
                if ui.selectable_label(selected == style, tr(de, en)).clicked() {
                    let matrix = matches!(style, 9 | 10);
                    self.add_chart(if matrix { Kind::Table } else { Kind::Column }, true);
                    let c = &mut self.book.pages[self.page].charts[self.selected.unwrap()];
                    c.design.style = style;
                    if matrix {
                        c.options.mode = MATRIX;
                        if let Some(t) = self.book.tables.get(c.table) {
                            c.options.detail =
                                (0..t.columns.len()).find(|&j| Some(j) != c.y && Some(j) != c.x);
                        }
                    }
                    if style == 11 {
                        c.options.mode = COMBO;
                        c.options.agg2 = 4;
                        if let Some(t) = self.book.tables.get(c.table) {
                            c.options.detail = (0..t.columns.len())
                                .find(|&j| Some(j) != c.y && Some(j) != c.x && t.numeric(j));
                        }
                    }
                    if style == 7 {
                        c.options.period = 4;
                    }
                    ui.close_menu();
                }
            }
        });
        if selected != 0 {
            ui.small(match selected {
                1 | 2 => tr(
                    "Verteilung der aggregierten Kategorienwerte.",
                    "Distribution of category aggregates.",
                ),
                7 => tr(
                    "Datumsachse mit Tageswerten wählen.",
                    "Use daily dates on the x-axis.",
                ),
                9 | 10 => tr(
                    "Zwei Kategorien und einen Wert wählen.",
                    "Choose two categories and a value.",
                ),
                11 => tr(
                    "Start und Ende als Zahlen, z. B. Projekttage.",
                    "Use numeric start and end, e.g. project days.",
                ),
                _ => tr(
                    "Basis sind die angezeigten Kategorien.",
                    "Based on displayed categories.",
                ),
            });
        }
    }
}

impl Page {
    // Commands write one selection per field/level. The owner is cleared
    // when the same field is changed manually, by navigation or by sync.
    pub fn own_click(&mut self, f: &Filter, source: Option<usize>) {
        for (i, c) in self.charts.iter_mut().enumerate() {
            if c.axis_table() == f.table && c.x == Some(f.col) && c.design.click_op == Some(f.op) {
                c.design.click_op = None;
            }
            if source == Some(i) && !c.design.skip.is_empty() {
                c.design.click_op = Some(f.op);
            }
        }
    }
    pub fn reset_clicks(&mut self) {
        for c in &mut self.charts {
            c.design.click_op = None;
        }
    }
    pub fn set_target(&mut self, source: usize, target: usize, enabled: bool) {
        if source == target {
            return;
        }
        let mut id = self.charts[target].design.visual_id;
        if id == 0 {
            if enabled {
                return;
            }
            id = available_visual_ids(&self.charts).next().unwrap();
            self.charts[target].design.visual_id = id;
        }
        let d = &mut self.charts[source].design;
        d.skip.retain(|&v| v != id);
        if !enabled {
            d.skip.push(id);
        }
        if d.skip.is_empty() {
            d.click_op = None;
        }
    }
    fn bypass(&self, c: &Chart) -> Vec<usize> {
        let id = c.design.visual_id;
        if id == 0 {
            return vec![];
        }
        self.charts
            .iter()
            .filter(|s| !s.design.hidden && s.design.skip.contains(&id))
            .filter_map(|s| {
                let op = s.design.click_op?;
                // Only a category click or its date hierarchy level can be
                // exempted. Never bypass numeric, relative or text predicates.
                if op != 0 && !(7..=10).contains(&op) {
                    return None;
                }
                self.filters
                    .iter()
                    .position(|f| f.op == op && f.table == s.axis_table() && Some(f.col) == s.x)
            })
            .collect()
    }
}
impl Book {
    pub fn interaction_context(&self, c: &Chart, page: Option<usize>) -> Option<Self> {
        let p = page?;
        let mut skip = self.pages.get(p)?.bypass(c);
        if skip.is_empty() {
            return None;
        }
        skip.sort_unstable();
        skip.dedup();
        let mut local = self.clone();
        let target = &mut local.pages[p];
        for i in skip.into_iter().rev() {
            target.filters.remove(i);
        }
        target.reset_clicks();
        if c.options.mode == SLICER {
            target.filters.retain(|f| {
                f.table != c.axis_table()
                    || Some(f.col) != c.x
                    || f.op
                        != if c.options.period == 0 {
                            0
                        } else {
                            6 + c.options.period
                        }
            });
        }
        Some(local)
    }
}
impl Studio {
    pub fn interaction_picker(&mut self, ui: &mut Ui, i: usize) {
        let page = &self.book.pages[self.page];
        let c = &page.charts[i];
        if c.x.is_none()
            || c.design.mute
            || matches!(c.kind, Kind::Text | Kind::Card)
            || page.charts.len() < 2
        {
            return;
        }
        let mut update = None;
        ui.collapsing(tr("Filterziele","Filter targets"),|ui|{
            ui.small(tr("Markierte Visuals übernehmen den nächsten Klick auf dieser Seite. Manuelle Filter gelten weiterhin.","Checked visuals respond to the next click on this page. Manual filters still apply."));
            for (j,other) in page.charts.iter().enumerate(){
                if j==i||other.kind==Kind::Text{continue;}
                let mut enabled=!c.design.skip.contains(&other.design.visual_id);
                let label=format!("{} · {}",j+1,other.heading(&self.book));
                if ui.checkbox(&mut enabled,label).changed(){update=Some((j,enabled));}
            }
        });
        if let Some((j, enabled)) = update {
            self.mark();
            self.book.pages[self.page].set_target(i, j, enabled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_template_replacements_are_literal_and_utf8_bounded() {
        assert_eq!(
            expand_text("{value} · {key}", &[("{value}", "{key}"), ("{key}", "北")]),
            "{key} · 北"
        );
        let s = expand_text(&"{value}".repeat(8192), &[("{value}", &"€".repeat(9000))]);
        assert_eq!(s.len(), 4095);
        assert!(s.ends_with('€'));
    }
    fn report() -> Studio {
        let mut s = Studio::new(None);
        s.book
            .add(import::parse("T", "Kategorie;Wert\nA;3\nB;5\nC;2\nD;5").unwrap());
        for i in 0..3 {
            s.add_chart(Kind::Column, false);
            s.book.pages[0].charts[i].bounds =
                [0.1 + 0.29 * i as f32, 0.1 + 0.2 * i as f32, 0.16, 0.20];
        }
        s
    }
    #[test]
    fn layout_groups_align_duplicate_remove_and_undo_atomically() {
        let mut s = report();
        s.select_chart(0, false, false);
        s.select_chart(1, true, false);
        s.group_selection(true);
        s.select_chart(1, false, false);
        assert_eq!(s.active_ids(), [0, 1]);
        s.align_layout(1, 1);
        assert!(s.book.pages[0]
            .charts
            .iter()
            .take(2)
            .all(|c| (c.bounds[1] - 0.2).abs() < 0.0001));
        s.duplicate_selection();
        assert_eq!(s.active_ids(), [3, 4]);
        let charts = &s.book.pages[0].charts;
        assert_ne!(charts[0].design.group, charts[4].design.group);
        assert_eq!(charts[3].design.group, charts[4].design.group);
        s.remove_selection();
        assert_eq!(s.book.pages[0].charts.len(), 3);
        s.undo(false);
        assert_eq!(s.book.pages[0].charts.len(), 5);
        s.book.validate().unwrap();
    }
    #[test]
    fn layout_preserves_locks_and_group_geometry_near_edges() {
        let mut s = report();
        s.pick_ids(vec![0, 1, 2]);
        s.book.pages[0].charts[0].design.locked = true;
        let items = s.origins();
        shift(&items, vec2(5., -4.), &mut s.book.pages[0].charts);
        let c = &s.book.pages[0].charts;
        assert_eq!(c[0].bounds, [0.1, 0.1, 0.16, 0.2]);
        assert!((c[2].bounds[0] - c[1].bounds[0] - 0.29).abs() < 0.0001);
        assert!((c[2].bounds[0] + c[2].bounds[2] - 1.).abs() < 0.0001);
        s.remove_selection();
        assert_eq!(s.book.pages[0].charts.len(), 3);
        s.book.validate().unwrap();
    }
    #[test]
    fn layout_distribution_and_copy_between_pages_preserve_bindings() {
        let mut s = report();
        s.book.pages[0].charts[1].bounds[0] = 0.32;
        s.pick_ids(vec![0, 1, 2]);
        s.align_layout(0, 3);
        assert!((s.book.pages[0].charts[1].bounds[0] - 0.39).abs() < 0.0001);
        s.book.pages.push(Page {
            name: "Detail".into(),
            ..Default::default()
        });
        s.copy_selection_to(1);
        assert_eq!(s.page, 1);
        assert_eq!(s.book.pages[1].charts.len(), 3);
        assert_eq!(s.book.pages[1].charts[0].y, Some(1));
        s.book.validate().unwrap();
    }
    #[test]
    fn layout_serialization_checks_bounds_and_old_reports() {
        let mut s = report();
        let mut old = serde_json::to_value(&s.book).unwrap();
        assert!(old["pages"][0]["charts"][0].get("design").is_none());
        s.book = serde_json::from_value(old.take()).unwrap();
        s.book.pages[0].paper_size = Some([464, 1098]);
        let c = &mut s.book.pages[0].charts[0];
        c.design.hidden = true;
        c.design.style = 4;
        let mut b: Book = serde_json::from_slice(&serde_json::to_vec(&s.book).unwrap()).unwrap();
        b.validate().unwrap();
        assert_eq!(b.pages[0].dimensions(), (464., 1098.));
        assert_eq!(b.visible_report().pages[0].charts.len(), 2);
        assert_eq!(b.pages[0].charts[0].design.style, 4);
        b.pages[0].paper_size = Some([0, 31]);
        assert!(b.validate().is_err());
        b.pages[0].paper_size = None;
        b.pages[0].charts[0].design.style = STYLES.len();
        assert!(b.validate().is_err());
    }
    #[test]
    fn ranking_uses_largest_categories_with_stable_ties_and_display_order() {
        let s = report();
        let mut c = s.book.pages[0].charts[0].clone();
        c.design.top = 2;
        c.order = 0;
        let masks = s.book.masks(0);
        assert_eq!(
            s.book.series(&c, &masks),
            vec![("B".into(), 5.), ("D".into(), 5.)]
        );
        c.design.top = 1;
        assert_eq!(s.book.series(&c, &masks), vec![("B".into(), 5.)]);
        c.design.top = 3;
        c.order = 2;
        assert_eq!(
            s.book.series(&c, &masks),
            vec![("A".into(), 3.), ("B".into(), 5.), ("D".into(), 5.)]
        );
    }
}
