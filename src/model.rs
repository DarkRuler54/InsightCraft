use serde::{Deserialize, Serialize};
#[path = "column_cache.rs"]
mod column_cache;
pub use column_cache::clear_column_cache;
#[path = "analysis.rs"]
mod analysis;
#[cfg(test)]
#[path = "analysis_tests.rs"]
mod analysis_tests;
#[path = "dax.rs"]
mod dax;
#[path = "measure.rs"]
mod measure;
#[path = "measure_library.rs"]
mod measure_library;
pub use measure_library::ModelMeasure;
#[cfg(test)]
#[path = "dax_tests.rs"]
mod dax_tests;
pub use analysis::*;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Ring,
    Table,
    Card,
    Scatter,
    Funnel,
    Treemap,
    Text,
}
pub const KINDS: [Kind; 12] = [
    Kind::Bar,
    Kind::Column,
    Kind::Line,
    Kind::Area,
    Kind::Scatter,
    Kind::Pie,
    Kind::Ring,
    Kind::Treemap,
    Kind::Funnel,
    Kind::Table,
    Kind::Card,
    Kind::Text,
];
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Column => crate::locale::tr("Säulendiagramm", "Column chart"),
            Self::Bar => crate::locale::tr("Balkendiagramm", "Bar chart"),
            Self::Line => crate::locale::tr("Liniendiagramm", "Line chart"),
            Self::Area => crate::locale::tr("Flächendiagramm", "Area chart"),
            Self::Pie => crate::locale::tr("Kreisdiagramm", "Pie chart"),
            Self::Ring => crate::locale::tr("Ringdiagramm", "Doughnut chart"),
            Self::Table => crate::locale::tr("Tabelle", "Table"),
            Self::Card => crate::locale::tr("Kennzahl", "Card"),
            Self::Scatter => crate::locale::tr("Punktdiagramm", "Scatter chart"),
            Self::Funnel => crate::locale::tr("Trichterdiagramm", "Funnel chart"),
            Self::Treemap => "Treemap",
            Self::Text => crate::locale::tr("Textfeld", "Text box"),
        }
    }
}
pub const AGGS: [&str; 10] = [
    "Summe",
    "Mittelwert",
    "Anzahl",
    "Minimum",
    "Maximum",
    "Anzahl mit Wert",
    "Median",
    "Standardabweichung",
    "Varianz",
    "Eindeutige Werte",
];
pub const OPS: [&str; 14] = [
    "ist gleich",
    "enthält",
    "ist größer als",
    "ist kleiner als",
    "ist ungleich",
    "ist leer",
    "ist nicht leer",
    "im Jahr",
    "im Quartal",
    "im Monat",
    "am Tag",
    "Zahl ist gleich",
    "Zahl ist ungleich",
    "letzte Tage (inkl. heute)",
];
pub const SIZES: [(f32, f32); 3] = [(1280., 720.), (1920., 1080.), (960., 720.)];
pub const AGG_LABELS_EN: [&str; 10] = [
    "Sum",
    "Average",
    "Row count",
    "Minimum",
    "Maximum",
    "Nonempty count",
    "Median",
    "Standard deviation",
    "Variance",
    "Distinct count",
];
pub const OP_LABELS_EN: [&str; 14] = [
    "equals",
    "contains",
    "is greater than",
    "is less than",
    "does not equal",
    "is blank",
    "is not blank",
    "in year",
    "in quarter",
    "in month",
    "on day",
    "number equals",
    "number does not equal",
    "last days incl. today",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Chart {
    #[serde(default, skip_serializing_if = "crate::designer::Design::is_default")]
    pub design: crate::designer::Design,
    pub kind: Kind,
    pub table: usize,
    pub x: Option<usize>,
    pub y: Option<usize>,
    pub agg: usize,
    pub title: String,
    pub bounds: [f32; 4],
    pub color: [u8; 3],
    pub labels: bool,
    pub order: usize,
    #[serde(default)]
    pub options: ChartOptions,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Filter {
    pub table: usize,
    pub col: usize,
    pub op: usize,
    pub term: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Link {
    pub from: usize,
    pub key: usize,
    pub to: usize,
    pub foreign: usize,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inactive: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub both: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub many: bool,
}
impl Link {
    pub fn same_columns(&self, other: &Self) -> bool {
        (self.from, self.key, self.to, self.foreign)
            == (other.from, other.key, other.to, other.foreign)
    }
    pub fn direction(&self) -> &'static str {
        if self.inactive {
            "···"
        } else if self.both {
            "↔"
        } else {
            "→"
        }
    }
    fn directions(&self) -> impl Iterator<Item = (usize, usize, usize, usize)> {
        let direct = (self.from, self.key, self.to, self.foreign);
        let back = (self.to, self.foreign, self.from, self.key);
        std::iter::once(direct).chain(self.both.then_some(back))
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Bookmark {
    pub name: String,
    pub filters: Vec<Filter>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Page {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bookmarks: Vec<Bookmark>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper_size: Option<[u32; 2]>,
    pub size: usize,
    pub charts: Vec<Chart>,
    pub filters: Vec<Filter>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Book {
    pub version: u32,
    pub tables: Vec<Arc<Table>>,
    pub pages: Vec<Page>,
    pub links: Vec<Link>,
    #[serde(default)]
    pub queries: Vec<crate::query::Query>,
    #[serde(default)]
    pub measures: Vec<ModelMeasure>,
    #[serde(skip)]
    pub bindings: Vec<Option<crate::workspace::Source>>,
}
impl Default for Book {
    fn default() -> Self {
        Self {
            version: 3,
            tables: vec![],
            pages: vec![Page {
                name: crate::locale::tr("Seite 1", "Page 1").into(),
                ..Default::default()
            }],
            links: vec![],
            queries: vec![],
            measures: vec![],
            bindings: vec![],
        }
    }
}

pub fn number(input: &str) -> Option<f64> {
    let plain = input.trim();
    if let Ok(value) = plain.parse::<f64>() {
        return value.is_finite().then_some(value);
    }
    // A single punctuation mark always denotes decimals. Accept grouping only
    // when it is unambiguous and every group after the first has three digits.
    let accounting = plain.starts_with('(') && plain.ends_with(')');
    let mut body = if accounting {
        plain[1..plain.len() - 1].trim()
    } else {
        plain
    };
    let percent = body.ends_with('%');
    if percent {
        body = body.strip_suffix('%')?.trim_end();
    }
    let mut negative = accounting;
    let mut signed = accounting;
    if let Some(rest) = body.strip_prefix(['+', '-', '−']) {
        if signed {
            return None;
        }
        signed = true;
        negative = body.starts_with(['-', '−']);
        body = rest.trim_start();
    }
    if !percent {
        if let Some(rest) = body.strip_prefix(['€', '$', '£']) {
            body = rest.trim_start();
            if let Some(rest) = body.strip_prefix(['+', '-', '−']) {
                if signed {
                    return None;
                }
                negative = body.starts_with(['-', '−']);
                body = rest.trim_start();
            }
        } else if let Some(rest) = body.strip_suffix(['€', '$', '£']) {
            body = rest.trim_end();
        }
    }
    let exponent = body.find(['e', 'E']).unwrap_or(body.len());
    let (main, power) = body.split_at(exponent);
    let decimal = match (main.rfind(','), main.rfind('.')) {
        (Some(c), Some(d)) => Some(c.max(d)),
        (Some(i), None) | (None, Some(i)) if !main[..i].contains([',', '.']) => Some(i),
        _ => None,
    };
    let (integer, fraction) = decimal.map_or((main, None), |i| (&main[..i], Some(&main[i + 1..])));
    let mut normalized = String::with_capacity(body.len() + 1);
    if negative {
        normalized.push('-');
    }
    let mut separator = None;
    let mut count = 0;
    for ch in integer.chars() {
        if ch.is_ascii_digit() {
            count += 1;
            normalized.push(ch);
            continue;
        }
        let ch = match ch {
            ' ' | '\u{a0}' | '\u{202f}' => ' ',
            '.' | ',' => ch,
            _ => return None,
        };
        if !(1..=3).contains(&count)
            || separator.is_some_and(|s| s != ch || count != 3)
            || decimal.is_some_and(|i| main.as_bytes()[i] == ch as u8)
        {
            return None;
        }
        separator = Some(ch);
        count = 0;
    }
    if separator.is_some() && count != 3 {
        return None;
    }
    if let Some(f) = fraction {
        if !f.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        normalized.push('.');
        normalized.push_str(f);
    }
    normalized.push_str(power);
    let value = normalized.parse::<f64>().ok()?;
    value
        .is_finite()
        .then_some(if percent { value / 100.0 } else { value })
}
// Adjacent Int64 keys may round to the same double. Compare the signed
// rounding residual for ties. For an Int64 this is at most 512 units.
pub(crate) fn number_key(n: f64, text: &str) -> (f64, i16) {
    let residual = if n.abs() >= 9_007_199_254_740_992. {
        text.trim()
            .parse::<i64>()
            .map_or(0, |v| (v as i128 - n as i128) as i16)
    } else {
        0
    };
    (n, residual)
}
pub(crate) fn ordered_number(text: &str) -> Option<(f64, i16)> {
    number(text).map(|n| number_key(n, text))
}
impl Table {
    pub fn numeric(&self, i: usize) -> bool {
        let mut any = false;
        for val in self
            .rows
            .iter()
            .take(100)
            .map(|r| &r[i])
            .filter(|s| !s.trim().is_empty())
        {
            any = true;
            if number(val).is_none() {
                return false;
            }
        }
        any
    }
    pub fn unique(&self, n: &str) -> String {
        unique(n, self.columns.iter().map(String::as_str))
    }
}
pub fn unique<'a>(name: &str, names: impl Iterator<Item = &'a str>) -> String {
    let names: HashSet<_> = names.map(str::to_lowercase).collect();
    let mut n = name.trim().to_owned();
    let mut i = 2;
    while names.contains(&n.to_lowercase()) {
        n = format!("{} ({})", name.trim(), i);
        i += 1;
    }
    n
}
impl Chart {
    pub fn new(kind: Kind, t: usize, table: Option<&Table>, count: usize) -> Self {
        let y = table.and_then(|t| (0..t.columns.len()).find(|&i| t.numeric(i)));
        let x = table.and_then(|t| (0..t.columns.len()).find(|&i| Some(i) != y));
        let mut bounds = [
            0.025 + 0.49 * (count % 2) as f32,
            0.04 + 0.48 * ((count / 2) % 2) as f32,
            0.46,
            0.43,
        ];
        if kind == Kind::Text {
            bounds[3] = 0.15;
        }
        Self {
            design: Default::default(),
            kind,
            table: t,
            x,
            y,
            agg: if y.is_some() { 0 } else { 2 },
            title: String::new(),
            bounds,
            color: [19, 124, 141],
            labels: true,
            order: 0,
            options: ChartOptions::default(),
        }
    }
    pub fn published_heading(&self, book: &Book) -> String {
        if self.title.is_empty() && !self.options.measure.is_empty() && self.kind != Kind::Text {
            let default = crate::locale::tr("Kennzahl", "Measure");
            if let Some(axis) = self.axis_name(book).filter(|_| self.kind != Kind::Card) {
                return format!("{default} · {axis}");
            }
            return default.into();
        }
        self.heading(book)
    }
    pub fn heading(&self, book: &Book) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        if self.kind == Kind::Text {
            return crate::locale::tr("Text eingeben", "Enter text").into();
        }
        let Some(t) = book.tables.get(self.table) else {
            return self.kind.label().into();
        };
        if self.options.mode == SLICER {
            return self
                .axis_name(book)
                .unwrap_or_else(|| crate::locale::tr("Datenschnitt", "Slicer").into());
        }
        if self.options.mode == GEO {
            return crate::locale::tr(
                "Koordinaten · Längen- und Breitengrad",
                "Coordinates · Longitude and latitude",
            )
            .into();
        }
        if self.kind == Kind::Scatter && self.options.raw_points {
            if let (Some(y), Some(x)) = (self.y, self.axis_name(book)) {
                return format!("{} · {x}", t.columns[y]);
            }
        }
        let value = if !self.options.measure.is_empty() {
            self.options.measure.clone()
        } else if self.options.needs_value {
            crate::locale::tr("Wert fehlt", "Missing value").into()
        } else if self.agg == 2 {
            crate::locale::tr("Anzahl der Zeilen", "Row count").into()
        } else if let Some(i) = self.y {
            if crate::locale::english() {
                format!("{} of {}", AGG_LABELS_EN[self.agg], t.columns[i])
            } else {
                format!("{} von {}", AGGS[self.agg], t.columns[i])
            }
        } else {
            crate::locale::tr(AGGS[self.agg], AGG_LABELS_EN[self.agg]).into()
        };
        if let Some(axis) = self.axis_name(book).filter(|_| self.kind != Kind::Card) {
            if crate::locale::english() {
                format!("{value} by {axis}")
            } else {
                format!("{value} nach {axis}")
            }
        } else {
            value
        }
    }
}
impl Filter {
    fn numeric_match(&self, x: (f64, i16), term: (f64, i16)) -> bool {
        x.0.is_finite()
            && match self.op {
                2 => x > term,
                3 => x < term,
                11 => x == term,
                12 => x != term,
                _ => false,
            }
    }
    pub fn matches(&self, value: &str) -> bool {
        match self.op {
            0 => value == self.term,
            1 => value.to_lowercase().contains(&self.term.to_lowercase()),
            2 | 3 | 11 | 12 => ordered_number(value)
                .zip(ordered_number(&self.term))
                .is_some_and(|(x, y)| self.numeric_match(x, y)),
            4 => value != self.term,
            5 => value.trim().is_empty(),
            6 => !value.trim().is_empty(),
            13 => crate::relative::span(&self.term)
                .is_some_and(|n| crate::relative::last_days(value, n, crate::relative::today())),
            7..=10 => date_label(value, self.op - 6).is_some_and(|s| s == self.term),
            _ => false,
        }
    }
}
// DAX counts one BLANK, whereas native aggregation 9 omits empty cells.
const DAX_DISTINCT: usize = 11;
#[derive(Default)]
struct Group<'a> {
    rows: usize,
    nonempty: usize,
    n: usize,
    sum: f64,
    min: f64,
    max: f64,
    mean: f64,
    sq: f64,
    values: Vec<f64>,
    distinct: HashSet<&'a str>,
}
impl<'a> Group<'a> {
    fn add(&mut self, v: &'a str, agg: usize, cached: Option<f64>) {
        if agg == 2 {
            self.rows += 1;
            return;
        }
        if agg == DAX_DISTINCT {
            self.distinct
                .insert(if v.trim().is_empty() { "" } else { v });
            return;
        }
        if matches!(agg, 5 | 9) {
            if !v.trim().is_empty() {
                self.nonempty += 1;
                if agg == 9 {
                    self.distinct.insert(v);
                }
            }
            return;
        }
        if let Some(x) = cached.or_else(|| number(v)).filter(|n| n.is_finite()) {
            self.n += 1;
            match agg {
                0 => {
                    self.sum += x;
                    return;
                }
                6 => {
                    self.values.push(x);
                    return;
                }
                10 => return,
                _ => {}
            }
            if self.n == 1 {
                self.min = x;
                self.max = x;
            } else {
                self.min = self.min.min(x);
                self.max = self.max.max(x)
            }
            let delta = x - self.mean;
            self.mean += delta / self.n as f64;
            self.sq += delta * (x - self.mean);
        }
    }
    fn finish(&mut self, agg: usize) -> Option<f64> {
        let value = match agg {
            2 => self.rows as f64,
            5 => self.nonempty as f64,
            DAX_DISTINCT if self.distinct.is_empty() => return None,
            9 | DAX_DISTINCT => self.distinct.len() as f64,
            10 => self.n as f64,
            _ if self.n == 0 => return None,
            0 => self.sum,
            1 => self.mean,
            3 => self.min,
            4 => self.max,
            6 => {
                self.values.sort_by(f64::total_cmp);
                self.values[(self.n - 1) / 2] / 2. + self.values[self.n / 2] / 2.
            }
            7 | 8 if self.n > 1 => {
                let var = self.sq / (self.n - 1) as f64;
                if agg == 7 {
                    var.sqrt()
                } else {
                    var
                }
            }
            _ => return None,
        };
        value.is_finite().then_some(value)
    }
}
impl Book {
    pub fn add(&mut self, mut t: Table) {
        t.name = unique(
            if t.name.trim().is_empty() {
                crate::locale::tr("Tabelle", "Table")
            } else {
                t.name.trim()
            },
            self.tables.iter().map(|t| t.name.as_str()),
        );
        self.tables.push(Arc::new(t))
    }
    pub fn valid_link(&self, l: &Link) -> bool {
        l.from != l.to && self.field(l.from, l.key) && self.field(l.to, l.foreign)
    }
    fn field(&self, t: usize, c: usize) -> bool {
        self.tables.get(t).is_some_and(|t| c < t.columns.len())
    }
    pub fn validate(&self) -> Result<(), String> {
        let bad = || {
            crate::locale::tr(
                "Unvollständiger oder beschädigter InsightCraft-Bericht.",
                "Incomplete or damaged InsightCraft report.",
            )
            .to_string()
        };
        if !matches!(self.version, 1..=3) {
            return Err(crate::locale::tr(
                "Unbekannte Berichtsversion.",
                "Unknown report version.",
            )
            .into());
        }
        if self.pages.is_empty() || self.links.iter().any(|l| !self.valid_link(l)) {
            return Err(bad());
        }
        crate::query::validate(self)?;
        self.validate_measures()?;
        for t in &self.tables {
            if t.columns.is_empty()
                || t.name.trim().is_empty()
                || t.rows.iter().any(|r| r.len() != t.columns.len())
            {
                return Err(bad());
            }
        }
        for p in &self.pages {
            if p.size >= SIZES.len()
                || p.paper_size
                    .is_some_and(|s| s.iter().any(|d| !(240..=8192).contains(d)))
                || p.bookmarks.len() > 64
                || p.bookmarks
                    .iter()
                    .any(|b| b.name.trim().is_empty() || b.name.len() > 128)
                || p.filters
                    .iter()
                    .chain(p.bookmarks.iter().flat_map(|b| &b.filters))
                    .any(|f| {
                        !self.field(f.table, f.col)
                            || f.op >= OPS.len()
                            || (f.op == 13 && crate::relative::span(&f.term).is_none())
                    })
            {
                return Err(bad());
            }
            for c in &p.charts {
                let [x, y, w, h] = c.bounds;
                if !c.design.valid()
                    || c.agg >= AGGS.len()
                    || c.order > 2
                    || x < 0.
                    || y < 0.
                    || w < 0.1
                    || h < 0.08
                    || x + w > 1.001
                    || y + h > 1.001
                    || c.bounds.iter().any(|n| !n.is_finite())
                {
                    return Err(bad());
                }
                if c.x.is_some_and(|i| !self.field(c.axis_table(), i))
                    || c.y.is_some_and(|i| !self.field(c.table, i))
                    || c.options.detail.is_some_and(|i| !self.field(c.table, i))
                    || c.options.dimension.is_some_and(|i| i >= self.tables.len())
                    || c.options.mode >= MODES.len()
                    || c.options.period >= PERIODS.len()
                    || c.options.agg2 >= AGGS.len()
                    || c.options.measure.len() > 4096
                    || !c.options.threshold.is_finite()
                    || c.options.target.is_some_and(|v| !v.is_finite())
                    || (c.options.mode == GAUGE && c.kind != Kind::Card)
                    || (c.table >= self.tables.len().max(1))
                {
                    return Err(bad());
                }
            }
        }
        Ok(())
    }
    pub fn masks(&self, page: usize) -> Vec<Vec<bool>> {
        let mut masks: Vec<_> = self
            .tables
            .iter()
            .map(|t| vec![true; t.rows.len()])
            .collect();
        let mut active = vec![false; self.tables.len()];
        for f in &self.pages[page].filters {
            active[f.table] = true;
            let t = &self.tables[f.table];
            if matches!(f.op, 2 | 3 | 11 | 12) {
                let Some(term) = ordered_number(&f.term) else {
                    masks[f.table].fill(false);
                    continue;
                };
                let cache = column_cache::column(t, f.col);
                for (i, (r, v)) in t.rows.iter().zip(&mut masks[f.table]).enumerate() {
                    if !*v {
                        continue;
                    }
                    let x = cache
                        .as_ref()
                        .map(|values| values[i])
                        .or_else(|| number(&r[f.col]));
                    *v = x.is_some_and(|x| f.numeric_match(number_key(x, &r[f.col]), term));
                }
            } else if f.op == 13 {
                let now = crate::relative::today();
                let n = crate::relative::span(&f.term).unwrap_or(0);
                for (r, hit) in t.rows.iter().zip(&mut masks[f.table]) {
                    if *hit {
                        *hit = crate::relative::last_days(&r[f.col], n, now);
                    }
                }
            } else if column_cache::filter_text(t, f, &mut masks[f.table]) {
                continue;
            } else if f.op == 1 {
                let term = f.term.to_lowercase();
                for (r, v) in t.rows.iter().zip(&mut masks[f.table]) {
                    if *v {
                        *v = r[f.col].to_lowercase().contains(&term);
                    }
                }
            } else {
                for (r, v) in t.rows.iter().zip(&mut masks[f.table]) {
                    if *v {
                        *v = f.matches(&r[f.col]);
                    }
                }
            }
        }
        self.propagate(masks, active)
    }
    pub fn propagate(&self, mut masks: Vec<Vec<bool>>, mut active: Vec<bool>) -> Vec<Vec<bool>> {
        if !active.iter().any(|a| *a) {
            return masks;
        }
        let edges: Vec<_> = self
            .links
            .iter()
            .filter(|l| !l.inactive)
            .flat_map(Link::directions)
            .collect();
        // Revisit a table only if its visible keys changed. An active edge
        // can only remove rows, even if both endpoints propagate filters.
        let mut queued = active.clone();
        let mut todo: std::collections::VecDeque<_> =
            (0..active.len()).filter(|&i| active[i]).collect();
        while let Some(from) = todo.pop_front() {
            queued[from] = false;
            for &(_, key, to, foreign) in edges.iter().filter(|e| e.0 == from) {
                let keys: HashSet<_> = self.tables[from]
                    .rows
                    .iter()
                    .zip(&masks[from])
                    .filter(|(_, v)| **v)
                    .map(|(r, _)| r[key].as_str())
                    .collect();
                let mut changed = !active[to];
                active[to] = true;
                for (r, v) in self.tables[to].rows.iter().zip(&mut masks[to]) {
                    if *v && !keys.contains(r[foreign].as_str()) {
                        *v = false;
                        changed = true;
                    }
                }
                if changed && !queued[to] {
                    queued[to] = true;
                    todo.push_back(to);
                }
            }
        }
        masks
    }
    /// Reject ambiguous paths on user changes, allowing the direct return
    /// direction of the same bidirectional relationship.
    pub fn validate_routes(&self) -> Result<(), String> {
        let mut edges = vec![vec![]; self.tables.len()];
        for (i, l) in self.links.iter().enumerate().filter(|(_, l)| !l.inactive) {
            for (from, _, to, _) in l.directions() {
                edges[from].push((i, to));
            }
        }
        let mut seen = vec![usize::MAX; edges.len()];
        for start in 0..edges.len() {
            let mut queue = vec![(start, usize::MAX)];
            seen[start] = start;
            while let Some((node, previous)) = queue.pop() {
                for &(edge, next) in &edges[node] {
                    if edge == previous {
                        continue;
                    }
                    if seen[next] == start {
                        return Err(format!(
                            "{} · {} → {}",
                            crate::locale::tr(
                                "Mehrdeutiger Filterpfad oder Kreis. Eine Beziehung inaktiv setzen",
                                "Ambiguous or circular filter path. Disable one relationship"
                            ),
                            self.tables[start].name,
                            self.tables[next].name
                        ));
                    }
                    seen[next] = start;
                    queue.push((next, edge));
                }
            }
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn series(&self, c: &Chart, masks: &[Vec<bool>]) -> Vec<(String, f64)> {
        self.analyse(c, masks).0
    }
    pub fn delete_table(&mut self, i: usize) {
        crate::query::on_delete(self, i);
        self.measures.retain(|m| m.table != i);
        for m in &mut self.measures {
            if m.table > i {
                m.table -= 1;
            }
        }
        if i < self.bindings.len() {
            self.bindings.remove(i);
        }
        self.tables.remove(i);
        self.links.retain(|l| l.from != i && l.to != i);
        for l in &mut self.links {
            if l.from > i {
                l.from -= 1
            }
            if l.to > i {
                l.to -= 1
            }
        }
        for p in &mut self.pages {
            p.filters.retain(|f| f.table != i);
            p.bookmarks
                .retain(|b| !b.filters.iter().any(|f| f.table == i));
            for f in p
                .filters
                .iter_mut()
                .chain(p.bookmarks.iter_mut().flat_map(|b| &mut b.filters))
            {
                if f.table > i {
                    f.table -= 1
                }
            }
            p.charts.retain(|c| c.table != i || c.kind == Kind::Text);
            for c in &mut p.charts {
                if let Some(dim) = c.options.dimension {
                    if dim == i {
                        c.x = None;
                        c.options.dimension = None;
                        c.options.period = 0;
                    } else if dim > i {
                        c.options.dimension = Some(dim - 1);
                    }
                }
                if c.table == i {
                    c.options = ChartOptions::default();
                    c.x = None;
                    c.y = None;
                    c.table = 0;
                } else if c.table > i {
                    c.table -= 1
                }
            }
        }
    }
    pub fn remove_column(&mut self, t: usize, i: usize) {
        let table = Arc::make_mut(&mut self.tables[t]);
        table.columns.remove(i);
        for r in &mut table.rows {
            r.remove(i);
        }
        self.links
            .retain(|l| !(l.from == t && l.key == i || l.to == t && l.foreign == i));
        for l in &mut self.links {
            if l.from == t && l.key > i {
                l.key -= 1
            }
            if l.to == t && l.foreign > i {
                l.foreign -= 1
            }
        }
        for p in &mut self.pages {
            p.filters.retain(|f| f.table != t || f.col != i);
            p.bookmarks
                .retain(|b| !b.filters.iter().any(|f| f.table == t && f.col == i));
            for f in p
                .filters
                .iter_mut()
                .chain(p.bookmarks.iter_mut().flat_map(|b| &mut b.filters))
            {
                if f.table == t && f.col > i {
                    f.col -= 1
                }
            }
            for c in &mut p.charts {
                let shift = |k: &mut Option<usize>| {
                    *k = k.and_then(|v| {
                        if v == i {
                            None
                        } else {
                            Some(v - usize::from(v > i))
                        }
                    });
                };
                if c.axis_table() == t {
                    shift(&mut c.x);
                    if c.x.is_none() {
                        c.options.period = 0;
                    }
                }
                if c.table == t {
                    let removed_value = c.y == Some(i);
                    shift(&mut c.y);
                    shift(&mut c.options.detail);
                    if c.y.is_none() {
                        c.agg = 2;
                        if removed_value {
                            c.options.needs_value = true;
                        }
                    }
                }
            }
        }
    }
}
pub static PORTABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn folder() -> Result<PathBuf, String> {
    if PORTABLE.load(std::sync::atomic::Ordering::Relaxed) {
        let path = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("UserData")
            .join("Berichte");
        if !local(&path) {
            return Err("Use a local folder.".into());
        }
        return Ok(path);
    }
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(crate::locale::tr(
        "Das lokale Benutzerprofil ist nicht verfügbar.",
        "The local user profile is unavailable.",
    ))?)
    .join("InsightCraft")
    .join("Berichte");
    if !local(&p) {
        return Err(crate::locale::tr(
            "Kein lokales Profil verfügbar.",
            "No local profile is available.",
        )
        .into());
    }
    Ok(p)
}
pub fn local(p: &Path) -> bool {
    let s = p.to_string_lossy();
    if s.is_empty()
        || s.contains('\0')
        || (s.starts_with(['/', '\\']) && s[1..].starts_with(['/', '\\']))
    {
        return false;
    }
    // A drive letter alone is no guarantee of local storage on Windows.
    // Reject URLs, alternate streams and network drives before opening the file.
    let bytes = s.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if (if drive { &s[2..] } else { &s }).contains(':') {
        return false;
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        let letter = if drive {
            bytes[0]
        } else {
            let Ok(cwd) = std::env::current_dir() else {
                return false;
            };
            let cwd = cwd.as_os_str().as_encoded_bytes();
            if cwd.get(1) != Some(&b':') {
                return false;
            }
            cwd[0]
        };
        let root = [u16::from(letter), 58, 92, 0];
        // DRIVE_REMOTE. Keep the operating system's ordinary errors for missing disks.
        if unsafe { GetDriveTypeW(root.as_ptr()) } == 4 {
            return false;
        }
    }
    true
}
pub fn save(book: &Book, p: &Path) -> Result<(), String> {
    if !local(p) {
        return Err(crate::locale::tr(
            "Bitte einen lokalen Speicherort wählen.",
            "Choose a local destination.",
        )
        .into());
    }
    book.validate()?;
    let bytes = serde_json::to_vec(book).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_FILE {
        return Err(crate::locale::tr(
            "Bericht zu groß (maximal 2 GiB).",
            "Report too large (maximum 2 GiB).",
        )
        .into());
    }
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(|e| {
            format!(
                "{} {e}",
                crate::locale::tr("Speichern fehlgeschlagen.", "Save failed.")
            )
        })?;
    let result = f.write_all(&bytes).and_then(|_| f.sync_all());
    drop(f);
    if let Err(e) = result.and_then(|_| fs::rename(&tmp, p)) {
        let _ = fs::remove_file(tmp);
        return Err(format!(
            "{} {e}",
            crate::locale::tr("Speichern fehlgeschlagen.", "Save failed.")
        ));
    }
    Ok(())
}
const MAX_FILE: usize = 2 * 1024 * 1024 * 1024;
#[cfg(test)]
pub fn open(p: &Path) -> Result<Book, String> {
    if !local(p) {
        return Err(
            crate::locale::tr("Bitte eine lokale Datei wählen.", "Choose a local file.").into(),
        );
    }
    let meta = fs::metadata(p).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_FILE as u64 {
        return Err(crate::locale::tr(
            "Keine reguläre Berichtsdatei bis 2 GiB.",
            "Choose a regular report file up to 2 GiB.",
        )
        .into());
    }
    let b: Book =
        serde_json::from_slice(&fs::read(p).map_err(|e| e.to_string())?).map_err(|_| {
            crate::locale::tr(
                "Die Datei ist kein lesbarer InsightCraft-Bericht.",
                "The file is not a readable InsightCraft report.",
            )
        })?;
    b.validate()?;
    Ok(b)
}
