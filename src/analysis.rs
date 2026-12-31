//! Window-independent query layer used by the renderer and by exports.
use super::*;
use std::borrow::Cow;

pub const MATRIX: usize = 1;
pub const COMBO: usize = 2;
pub const SLICER: usize = 3;
pub const GEO: usize = 4;
pub const WATERFALL: usize = 5;
pub const GAUGE: usize = 6;
pub const STACKED: usize = 7;
pub const STACKED_PERCENT: usize = 8;
pub const KPI: usize = 9;
pub const PERIOD_LABELS_EN: [&str; 5] = ["Original", "Year", "Quarter", "Month", "Day"];
pub const MODES: [&str; 10] = [
    "Standard",
    "Matrix",
    "Säulen und Linie",
    "Datenschnitt",
    "Weltkarte",
    "Wasserfalldiagramm",
    "Messgerät mit Zielwert",
    "Gestapelte Säulen",
    "Gestapelte Säulen (100 %)",
    "Kennzahl mit Trend",
];
pub const PERIODS: [&str; 5] = ["Original", "Jahr", "Quartal", "Monat", "Tag"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartOptions {
    pub dimension: Option<usize>,
    pub mode: usize,
    pub detail: Option<usize>,
    pub agg2: usize,
    pub period: usize,
    pub measure: String,
    pub conditional: bool,
    pub threshold: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
    pub needs_value: bool,
    pub raw_points: bool,
}
#[derive(Default)]
pub struct Analysis {
    pub total: Option<f64>,
    pub error: Option<String>,
    pub matrix: Vec<Vec<Option<f64>>>,
    pub headers: Vec<String>,
    pub line: Vec<Option<f64>>,
    pub coords: Vec<(f64, f64)>,
}
pub type Series = Vec<(String, f64)>;
type ManyAxis<'a> = (&'a Link, HashMap<&'a str, Vec<Cow<'a, str>>>);

/// Keep one linked list of row indices per category in a single allocation.
/// A next row can never be row zero because lists follow source order.
#[derive(Default)]
struct RowGroups {
    ends: Vec<(usize, usize)>,
    next: Vec<u32>,
    shared: Vec<Vec<usize>>,
}
impl RowGroups {
    fn append(&mut self, group: usize, row: usize, capacity: usize) {
        if group == self.ends.len() {
            self.ends.push((row, row));
        } else {
            if self.next.is_empty() {
                self.next.resize(capacity, 0);
            }
            self.next[self.ends[group].1] = row as u32;
            self.ends[group].1 = row;
        }
    }
    fn append_shared(&mut self, group: usize, row: usize) {
        if group == self.shared.len() {
            self.shared.push(vec![]);
        }
        self.shared[group].push(row);
    }
    fn len(&self) -> usize {
        self.ends.len().max(self.shared.len())
    }
    fn rows(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.ends.get(group).map(|p| p.0), |&i| {
            self.next
                .get(i)
                .copied()
                .filter(|&j| j != 0)
                .map(|j| j as usize)
        })
        .chain(self.shared.get(group).into_iter().flatten().copied())
    }
}

impl Page {
    /// Redistribute a dashboard only on explicit request. The 8 × 10 limit
    /// keeps every tile above the persisted report's minimum dimensions.
    pub fn arrange(&mut self) {
        let n = self.charts.len();
        if !(1..=80).contains(&n) {
            return;
        }
        let columns = ((n as f32).sqrt().ceil() as usize).min(8);
        let rows = n.div_ceil(columns);
        let w = 1. / columns as f32;
        let h = 1. / rows as f32;
        for (i, c) in self.charts.iter_mut().enumerate() {
            let x = (i % columns) as f32 * w;
            let y = (i / columns) as f32 * h;
            c.bounds = [x + 0.009, y + 0.009, w - 0.018, h - 0.018];
        }
    }
}
impl Chart {
    pub fn axis_table(&self) -> usize {
        self.options.dimension.unwrap_or(self.table)
    }
    pub fn axis_name(&self, book: &Book) -> Option<String> {
        let t = book.tables.get(self.axis_table())?;
        let col = t.columns.get(self.x?)?;
        let mut name = if self.axis_table() != self.table {
            format!("{} · {col}", t.name)
        } else {
            col.clone()
        };
        if self.options.period > 0 {
            name.push_str(&format!(
                " ({})",
                crate::locale::tr(
                    PERIODS[self.options.period],
                    PERIOD_LABELS_EN[self.options.period]
                )
            ));
        }
        Some(name)
    }
    pub fn axis_filter(&self, key: String) -> Option<Filter> {
        if self.options.mode == GAUGE {
            return None;
        }
        Some(Filter {
            table: self.axis_table(),
            col: self.x?,
            op: if self.options.period == 0 {
                0
            } else {
                6 + self.options.period
            },
            term: key,
        })
    }
    /// Prefer a free slot, then the least covered one. Keep existing visuals still.
    pub fn place(&mut self, others: &[Chart]) {
        let overlap = |[x, y, w, h]: [f32; 4]| -> f32 {
            others
                .iter()
                .map(|c| {
                    let [a, b, u, v] = c.bounds;
                    ((x + w).min(a + u) - x.max(a)).max(0.)
                        * ((y + h).min(b + v) - y.max(b)).max(0.)
                })
                .sum()
        };
        if overlap(self.bounds) == 0. {
            return;
        }
        let [_, _, w, h] = self.bounds;
        let mut best = (f32::INFINITY, self.bounds);
        for size in [1., 0.8, 0.65] {
            let (w, h) = ((w * size).max(0.1), (h * size).max(0.08));
            for y in 0..=20 {
                for x in 0..=20 {
                    let v = [(1. - w) * x as f32 / 20., (1. - h) * y as f32 / 20., w, h];
                    let score = overlap(v) / (w * h) + (1. - size) * 0.25;
                    if score < best.0 {
                        best = (score, v);
                    }
                    if score == 0. {
                        self.bounds = v;
                        return;
                    }
                }
            }
        }
        self.bounds = best.1;
        if others.iter().any(|c| c.bounds == self.bounds) {
            self.bounds[2] = self.bounds[2].min(0.48);
            self.bounds[3] = self.bounds[3].min(0.44);
            self.bounds[0] = 0.04 + ((others.len() * 7) % 21) as f32 * 0.02;
            self.bounds[1] = 0.04 + ((others.len() * 11) % 23) as f32 * 0.02;
        }
    }
}

pub fn date_label(raw: &str, level: usize) -> Option<String> {
    fn digits(value: &str) -> bool {
        !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit())
    }
    fn valid_clock(clock: &str) -> bool {
        let mut clock = clock.trim();
        let am_pm = clock
            .get(clock.len().saturating_sub(3)..)
            .is_some_and(|tail| {
                tail.eq_ignore_ascii_case(" am") || tail.eq_ignore_ascii_case(" pm")
            });
        if am_pm {
            clock = clock[..clock.len() - 3].trim_end();
        } else if let Some(c) = clock.strip_suffix(['Z', 'z']) {
            clock = c;
        } else if let Some((c, offset)) = clock.split_once(['+', '-']) {
            let offset = offset.trim();
            let Some(hour) = offset.get(..2) else {
                return false;
            };
            let minutes = offset[2..].strip_prefix(':').unwrap_or(&offset[2..]);
            if !digits(hour)
                || !digits(minutes)
                || minutes.len() != 2
                || hour > "23"
                || minutes > "59"
            {
                return false;
            }
            clock = c.trim_end();
        }
        let Some((hours, rest)) = clock.split_once(':') else {
            return false;
        };
        let (minutes, seconds) = rest.split_once(':').unwrap_or((rest, "00"));
        let seconds = if let Some((whole, fraction)) = seconds.split_once(['.', ',']) {
            if !digits(fraction) {
                return false;
            }
            whole
        } else {
            seconds
        };
        digits(hours)
            && hours.len() <= 2
            && hours
                .parse::<u8>()
                .is_ok_and(|h| if am_pm { (1..=12).contains(&h) } else { h < 24 })
            && [minutes, seconds]
                .iter()
                .all(|s| s.len() == 2 && digits(s) && *s <= "59")
    }
    let raw = raw.trim();
    let s = if let Some((date, clock)) = raw.split_once(['T', 't', ' ']) {
        if !valid_clock(clock) {
            return None;
        }
        date
    } else {
        raw
    };
    let (year, month, day) = if s.contains('-') {
        let (y, s) = s.split_once('-')?;
        let (m, d) = s.split_once('-')?;
        (y, m, d)
    } else if s.contains('/') {
        // Locale-independent by design. Ambiguous dates such as 03/04/2026
        // need an explicit culture in the query editor.
        let (a, rest) = s.split_once('/')?;
        let (b, c) = rest.split_once('/')?;
        if a.len() == 4 {
            (a, b, c)
        } else if a.parse::<u8>().ok()? > 12 {
            (c, b, a)
        } else if b.parse::<u8>().ok()? > 12 || a == b {
            (c, a, b)
        } else {
            return None;
        }
    } else {
        let (d, s) = s.split_once('.')?;
        let (m, y) = s.split_once('.')?;
        (y, m, d)
    };
    if year.len() != 4
        || month.len() > 2
        || day.len() > 2
        || ![year, month, day].into_iter().all(digits)
    {
        return None;
    }
    let y = year.parse::<u32>().ok()?;
    let m = month.parse::<usize>().ok()?;
    let d = day.parse::<u32>().ok()?;
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let days = [
        0,
        31,
        28 + u32::from(leap),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if y == 0 || d == 0 || d > *days.get(m)? {
        return None;
    }
    Some(match level {
        1 => format!("{y:04}"),
        2 => format!("{y:04} Q{}", (m - 1) / 3 + 1),
        3 => format!("{y:04}-{m:02}"),
        4 => format!("{y:04}-{m:02}-{d:02}"),
        _ => return None,
    })
}

// When a standard numeric aggregate returns no value, distinguish a genuinely
// empty sample from bad text, overflow, or a failed expression. Only inspect the
// affected rows on this uncommon path. Stacks have one sample per legend key.
fn empty_sample(c: &Chart, t: &Table, indices: impl Iterator<Item = usize>) -> bool {
    let Some(y) = c.y else { return false };
    if !c.options.measure.trim().is_empty() || c.options.needs_value {
        return false;
    }
    let sample_stat = matches!(c.agg, 7 | 8);
    let split = matches!(c.options.mode, STACKED | STACKED_PERCENT);
    let mut keys = HashSet::new();
    let mut seen = false;
    for i in indices {
        let row = &t.rows[i];
        let value = row[y].trim();
        if value.is_empty() {
            continue;
        }
        if !sample_stat || number(value).is_none() {
            return false;
        }
        if split {
            let Some(detail) = c.options.detail else {
                return false;
            };
            if !keys.insert(row[detail].as_str()) {
                return false;
            }
        } else if seen {
            return false;
        }
        seen = true;
    }
    true
}

impl Book {
    /// Resolve exactly one directed path. Never multiply facts by joining
    /// duplicate dimensional keys or silently choose one of two paths.
    pub(super) fn path(&self, from: usize, to: usize) -> Result<Vec<&Link>, String> {
        if from >= self.tables.len()
            || to >= self.tables.len()
            || self.links.iter().any(|l| !self.valid_link(l))
        {
            return Err(crate::locale::tr("Ungültige Beziehung.", "Invalid relationship.").into());
        }
        if from == to {
            return Ok(Vec::new());
        }
        let n = self.tables.len();
        let mut degree = vec![0usize; n];
        let mut edges = vec![vec![]; n];
        for l in self.links.iter().filter(|l| !l.inactive) {
            degree[l.to] += 1;
            edges[l.from].push(l);
        }
        let mut order: Vec<usize> = (0..n).filter(|i| degree[*i] == 0).collect();
        let mut ways = vec![0usize; n];
        let mut parent = vec![None; n];
        ways[from] = 1;
        while let Some(node) = order.pop() {
            for &l in &edges[node] {
                if ways[node] != 0 {
                    ways[l.to] = (ways[l.to] + ways[node]).min(2);
                    parent[l.to] = Some(l);
                }
                degree[l.to] -= 1;
                if degree[l.to] == 0 {
                    order.push(l.to);
                }
            }
        }
        if degree[to] > 0 || ways[to] > 1 {
            return Err(crate::locale::tr(
                "Mehrdeutige Beziehung. Bitte Modell prüfen.",
                "Ambiguous relationship. Check the model.",
            )
            .into());
        }
        if ways[to] == 0 {
            return Err(crate::locale::tr(
                "Keine gerichtete Beziehung zur Werttabelle.",
                "No directed relationship to the value table.",
            )
            .into());
        }
        let mut path = vec![];
        let mut i = to;
        while i != from {
            let l = parent[i].ok_or(crate::locale::tr(
                "Beziehung fehlt.",
                "Missing relationship.",
            ))?;
            path.push(l);
            i = l.from;
        }
        path.reverse();
        Ok(path)
    }
    pub fn can_group(&self, from: usize, to: usize) -> bool {
        self.path(from, to).is_ok()
    }
    /// Each fact row contributes once to every distinct category in its
    /// matching bridge, and only once to the grand total.
    fn many_axis<'a>(
        &'a self,
        c: &Chart,
        masks: &[Vec<bool>],
    ) -> Result<Option<ManyAxis<'a>>, String> {
        let path = self.path(c.axis_table(), c.table)?;
        if !path.iter().any(|l| l.many) {
            return Ok(None);
        }
        if path.len() != 1
            || c.options.mode == GEO
            || (c.kind == Kind::Scatter && c.options.raw_points)
        {
            return Err(crate::locale::tr(
                "Für n:m eine direkte Beziehung und ein gruppiertes Diagramm verwenden.",
                "Use a direct relationship and grouped chart for a many-to-many axis.",
            )
            .into());
        }
        let link = path[0];
        let mut keys = HashMap::<_, Vec<_>>::new();
        let mut seen = HashSet::new();
        for (r, ok) in self.tables[link.from].rows.iter().zip(&masks[link.from]) {
            if !ok {
                continue;
            }
            let key = r[link.key].as_str();
            let label = r[c.x.unwrap()].as_str();
            let label = if c.options.period > 0 {
                Cow::Owned(
                    date_label(label, c.options.period)
                        .ok_or(crate::locale::tr("Datum prüfen.", "Check date."))?,
                )
            } else {
                Cow::Borrowed(label)
            };
            if seen.insert((key, label.clone())) {
                keys.entry(key).or_default().push(label);
            }
        }
        Ok(Some((link, keys)))
    }
    fn axis_values<'a>(
        &'a self,
        c: &Chart,
        masks: &[Vec<bool>],
    ) -> Result<Vec<Option<&'a str>>, String> {
        let source = c.axis_table();
        if c.kind == Kind::Card && matches!(c.options.mode, 0 | GAUGE) || c.x.is_none() {
            return Ok(vec![
                Some(crate::locale::tr("Gesamt", "Total"));
                self.tables[c.table].rows.len()
            ]);
        }
        let mut values: Vec<_> = self.tables[source]
            .rows
            .iter()
            .map(|r| c.x.map(|x| r[x].as_str()))
            .collect();
        for link in self.path(source, c.table)? {
            let mut keys = HashMap::new();
            for ((row, &enabled), label) in self.tables[link.from]
                .rows
                .iter()
                .zip(&masks[link.from])
                .zip(values)
            {
                if !enabled {
                    continue;
                }
                let Some(label) = label else {
                    continue;
                };
                if keys.insert(row[link.key].as_str(), label).is_some() {
                    let name = &self.tables[link.from].name;
                    return Err(if crate::locale::english() {
                        format!("Duplicate key in “{name}”.")
                    } else {
                        format!("Schlüssel in „{name}“ nicht eindeutig.")
                    });
                }
            }
            values = self.tables[link.to]
                .rows
                .iter()
                .map(|r| keys.get(r[link.foreign].as_str()).copied())
                .collect();
        }
        Ok(values)
    }
    #[cfg(test)]
    pub fn analyse(&self, c: &Chart, masks: &[Vec<bool>]) -> (Series, Analysis) {
        self.analyse_page(c, masks, None)
    }
    pub fn analyse_page(
        &self,
        c: &Chart,
        masks: &[Vec<bool>],
        page: Option<usize>,
    ) -> (Series, Analysis) {
        self.calculate_series(c, masks, page).unwrap_or_else(|e| {
            (
                vec![],
                Analysis {
                    error: Some(e),
                    ..Default::default()
                },
            )
        })
    }
    fn calculate_series(
        &self,
        c: &Chart,
        masks: &[Vec<bool>],
        page: Option<usize>,
    ) -> Result<(Series, Analysis), String> {
        if let (Some(p), Some(local)) = (page, self.interaction_context(c, page)) {
            // A separately restricted mask is authoritative. Never enlarge it.
            if self.masks(p) == masks {
                return local.calculate_series(c, &local.masks(p), page);
            }
        }
        if let Some(mut adjusted) = dax::visual_model(self, c)? {
            let index = page
                .or_else(|| {
                    self.pages
                        .iter()
                        .position(|p| p.charts.iter().any(|v| std::ptr::eq(v, c)))
                })
                .or_else(|| (self.pages.len() == 1 && self.masks(0) == masks).then_some(0));
            let page = if let Some(index) = index {
                index
            } else if masks.iter().flatten().all(|v| *v) {
                adjusted.pages[0].filters.clear();
                0
            } else {
                return Err(crate::locale::tr(
                    "Seitenfilter für die Beziehung fehlen.",
                    "Missing page filters for relationship.",
                )
                .into());
            };
            return adjusted.calculate_series(c, &adjusted.masks(page), Some(page));
        }
        let t = self
            .tables
            .get(c.table)
            .ok_or(crate::locale::tr("Daten laden", "Load data"))?;
        let mut a = Analysis::default();
        let mut groups = RowGroups::default();
        let mut lookup = HashMap::new();
        let o = &c.options;
        let standalone = o.mode == GAUGE || (c.kind == Kind::Card && o.mode == 0);
        let stacked = matches!(o.mode, STACKED | STACKED_PERCENT);
        let split_groups = o.mode == MATRIX || stacked;
        let linked = !standalone && c.axis_table() != c.table && c.x.is_some();
        let many = if linked {
            self.many_axis(c, masks)?
        } else {
            None
        };
        let mut assignments = 0usize;
        let axis = if linked && many.is_none() {
            Some(self.axis_values(c, masks)?)
        } else {
            None
        };
        let raw = c.kind == Kind::Scatter && o.raw_points && o.mode == 0;
        if !standalone && (o.mode != 0 || raw) && c.x.is_none() {
            return Err(
                crate::locale::tr("Bitte eine Kategorie wählen.", "Select a category.").into(),
            );
        }
        let metric = measure::Metric::new(self, c, masks, page, raw || o.mode == GEO)?;
        let secondary_cache = if o.mode == COMBO && !matches!(o.agg2, 2 | 5 | 9) {
            o.detail.and_then(|col| column_cache::column(t, col))
        } else {
            None
        };
        let mut total = measure::Accumulator::default();
        let mut out = vec![];
        let mut missing = false;
        let rows = if standalone && metric.columnar(&mut total, &masks[c.table]) {
            &[][..]
        } else {
            &t.rows[..]
        };
        let too_many = || {
            crate::locale::tr(
            "Über 250.000 Kategorien oder Einzelpunkte in einem Visual. Bitte filtern oder gruppieren.",
            "Over 250,000 categories or individual points in one visual. Filter or group the data first.")
        };
        for (i, (row, &enabled)) in rows.iter().zip(&masks[c.table]).enumerate() {
            if !enabled {
                continue;
            }
            if standalone {
                metric.add(&mut total, row, i);
                continue;
            }
            if let Some((link, keys)) = &many {
                let labels = keys
                    .get(row[link.foreign].as_str())
                    .ok_or(crate::locale::tr(
                        "Nicht alle Werte sind zugeordnet. Beziehung prüfen.",
                        "Some values are unmatched. Check the relationship.",
                    ))?;
                assignments = assignments.saturating_add(labels.len());
                if assignments > 8_000_000 {
                    return Err(crate::locale::tr(
                        "Zu viele n:m-Zuordnungen. Bitte zuerst filtern.",
                        "Too many many-to-many assignments. Filter first.",
                    )
                    .into());
                }
                for label in labels {
                    let group = *lookup.entry(label.clone()).or_insert_with(|| groups.len());
                    if group >= 250_000 {
                        return Err(too_many().into());
                    }
                    groups.append_shared(group, i);
                }
                if c.kind == Kind::Ring || o.mode == MATRIX {
                    metric.add(&mut total, row, i);
                }
                continue;
            }
            let key = if let Some(axis) = &axis {
                axis[i].ok_or(crate::locale::tr(
                    "Nicht alle Werte sind zugeordnet. Beziehung prüfen.",
                    "Some values are unmatched. Check the relationship.",
                ))?
            } else {
                c.x.map_or(crate::locale::tr("Gesamt", "Total"), |x| row[x].as_str())
            };
            if raw || o.mode == GEO {
                if out.len() >= 250_000 {
                    return Err(too_many().into());
                }
                let x = number(key).ok_or(crate::locale::tr(
                    "X-Werte müssen Zahlen sein.",
                    "X values must be numeric.",
                ))?;
                let y = number(
                    &row[c.y.ok_or(crate::locale::tr(
                        "Bitte eine Y-Achse wählen.",
                        "Select a Y axis.",
                    ))?],
                )
                .ok_or(crate::locale::tr(
                    "Y-Werte müssen Zahlen sein.",
                    "Y values must be numeric.",
                ))?;
                if o.mode == GEO {
                    if x.abs() > 180. || y.abs() > 90. {
                        return Err(crate::locale::tr(
                            "Koordinaten außerhalb des gültigen Bereichs.",
                            "Coordinates are out of range.",
                        )
                        .into());
                    }
                    a.coords.push((x, y));
                }
                out.push((key.to_owned(), y));
                continue;
            }
            let label = if o.period > 0 && c.x.is_some() {
                Cow::Owned(date_label(key, o.period).ok_or(crate::locale::tr(
                    "Datum als JJJJ-MM-TT oder TT.MM.JJJJ erforderlich.",
                    "Use dates in YYYY-MM-DD or DD.MM.YYYY format.",
                ))?)
            } else {
                Cow::Borrowed(key)
            };
            let idx = *lookup.entry(label).or_insert_with(|| groups.len());
            if idx >= 250_000 {
                return Err(too_many().into());
            }
            groups.append(idx, i, t.rows.len());
            if c.kind == Kind::Ring || o.mode == MATRIX {
                metric.add(&mut total, row, i);
            }
        }
        if raw || o.mode == GEO {
            return Ok((out, a));
        }
        if standalone || c.kind == Kind::Ring || o.mode == MATRIX {
            a.total = metric.finish(&mut total, 0)?;
        }
        if standalone {
            // A valid DAX BLANK has no numeric observation. A filtered audience can
            // legitimately have no value for one KPI while other visuals have data.
            if a.total.is_none()
                && (metric.is_advanced()
                    || empty_sample(
                        c,
                        t,
                        masks[c.table]
                            .iter()
                            .enumerate()
                            .filter_map(|(i, &enabled)| enabled.then_some(i)),
                    ))
            {
                return Ok((out, a));
            }
            if masks[c.table].iter().any(|b| *b) || a.total.is_some() && metric.is_advanced() {
                let v = a.total.ok_or(crate::locale::tr(
                    "Kein berechenbarer Wert im Filterkontext.",
                    "No numeric result for the current filters.",
                ))?;
                out.push((crate::locale::tr("Gesamt", "Total").into(), v));
            }
            return Ok((out, a));
        }
        drop(total);
        let mut labels = vec![String::new(); groups.len()];
        for (s, i) in lookup {
            labels[i] = s.into_owned();
        }
        let mut cols = HashMap::new();
        if split_groups {
            let split = o
                .detail
                .filter(|&i| i < t.columns.len())
                .ok_or(if stacked {
                    crate::locale::tr(
                        "Bitte ein Feld für die Legende wählen.",
                        "Select a legend field.",
                    )
                } else {
                    crate::locale::tr("Bitte ein Spaltenfeld wählen.", "Select a column field.")
                })?;
            for i in (0..groups.len()).flat_map(|group| groups.rows(group)) {
                let key = t.rows[i][split].as_str();
                if !cols.contains_key(key) {
                    if stacked && cols.len() >= 12 {
                        return Err(crate::locale::tr(
                            "Bis zu 12 Legendenwerte. Bitte die Daten filtern oder eine Matrix wählen.",
                            "Up to 12 legend items. Filter the data or use a matrix.",
                        ).into());
                    }
                    if cols.len() >= 256 || (cols.len() + 1) * groups.len() > 1_000_000 {
                        return Err(crate::locale::tr(
                            "Matrix zu groß. Bitte zuerst filtern.",
                            "Matrix too large. Filter the rows first.",
                        )
                        .into());
                    }
                    cols.insert(key, a.headers.len());
                    a.headers.push(key.to_owned());
                }
            }
        }
        let extra = split_groups || o.mode == COMBO;
        let mut entries = Vec::with_capacity(if extra { groups.len() } else { 0 });
        out.reserve(groups.len());
        let mut values = measure::Accumulator::default();
        for (group, label) in labels.into_iter().enumerate() {
            values.clear();
            let mut cells = HashMap::<usize, measure::Accumulator<'_>>::new();
            let mut secondary = Group::default();
            for index in groups.rows(group) {
                let row = &t.rows[index];
                if !stacked {
                    metric.add(&mut values, row, index);
                }
                if split_groups {
                    let column = cols[row[o.detail.unwrap()].as_str()];
                    metric.add(cells.entry(column).or_default(), row, index);
                }
                if o.mode == COMBO {
                    secondary.add(
                        &row[o.detail.ok_or(crate::locale::tr(
                            "Bitte eine zweite Wertspalte wählen.",
                            "Select a second value column.",
                        ))?],
                        o.agg2,
                        secondary_cache.as_ref().map(|v| v[index]),
                    );
                }
            }
            let v = if stacked {
                Some(0.)
            } else {
                metric.finish(&mut values, 1)?
            };
            let line = if o.mode == COMBO {
                secondary.finish(o.agg2)
            } else {
                None
            };
            if let Some(v) = v {
                if !extra {
                    out.push((label, v));
                    continue;
                }
                let mut matrix = vec![None; cols.len()];
                for (col, mut cell) in cells {
                    matrix[col] = metric.finish(&mut cell, 2)?;
                }
                // The height and sort key of a stack are the sum of its
                // visible segments, even when the measure is non-additive.
                let v = if stacked {
                    if matrix.iter().all(Option::is_none) {
                        missing |= !empty_sample(c, t, groups.rows(group));
                        continue;
                    }
                    let mut pos = 0.;
                    let mut neg = 0.;
                    for &value in matrix.iter().flatten() {
                        if value < 0. {
                            if o.mode == STACKED_PERCENT {
                                return Err(crate::locale::tr(
                                    "Negative Werte · Gestapelte Säulen ohne Prozent wählen.",
                                    "Negative values · Choose regular stacked columns.",
                                )
                                .into());
                            }
                            neg += value;
                        } else {
                            pos += value;
                        }
                    }
                    if !pos.is_finite() || !neg.is_finite() {
                        return Err(crate::locale::tr(
                            "Zahlenbereich überschritten",
                            "Numeric overflow",
                        )
                        .into());
                    }
                    pos + neg
                } else {
                    v
                };
                entries.push((label, v, matrix, line));
            } else if line.is_some() || !empty_sample(c, t, groups.rows(group)) {
                // A lone secondary value cannot be discarded silently.
                missing = true;
            }
        }
        if entries.is_empty() && out.is_empty() && missing && metric.is_advanced() {
            return Ok((out, a));
        }
        if entries.is_empty() && out.is_empty() && missing {
            return Err(crate::locale::tr(
                "Kein berechenbarer Wert im Filterkontext.",
                "No numeric result for the current filters.",
            )
            .into());
        }
        if missing && extra && !stacked {
            return Err(crate::locale::tr(
                "Mindestens eine Zeile hat keinen berechenbaren Gesamtwert.",
                "At least one row has no numeric total.",
            )
            .into());
        }
        match if o.mode == KPI { 0 } else { c.order } {
            1 if !extra => out.sort_by(|a, b| b.1.total_cmp(&a.1)),
            2 if !extra => out.sort_by(|a, b| a.1.total_cmp(&b.1)),
            _ if !extra && o.period > 0 => out.sort_by(|a, b| a.0.cmp(&b.0)),
            1 => entries.sort_by(|a, b| b.1.total_cmp(&a.1)),
            2 => entries.sort_by(|a, b| a.1.total_cmp(&b.1)),
            _ if o.period > 0 => entries.sort_by(|a, b| a.0.cmp(&b.0)),
            _ => {}
        }
        for (label, v, row, y2) in entries {
            if split_groups {
                a.matrix.push(row);
            }
            if o.mode == COMBO {
                a.line.push(y2);
            }
            out.push((label, v));
        }
        if o.mode == WATERFALL {
            let mut sum = 0.;
            for (_, v) in &out {
                sum += v;
                if !sum.is_finite() {
                    return Err(crate::locale::tr(
                        "Zahlenbereich überschritten",
                        "Numeric overflow",
                    )
                    .into());
                }
            }
        }
        if c.kind == Kind::Scatter && o.mode == 0 && out.iter().any(|(s, _)| number(s).is_none()) {
            return Err(crate::locale::tr(
                "X-Werte müssen Zahlen sein.",
                "X values must be numeric.",
            )
            .into());
        }
        if o.mode == 0 && c.design.top > 0 && out.len() > c.design.top {
            // Preserve the requested display order after selecting the largest values.
            let mut ids: Vec<_> = (0..out.len()).collect();
            ids.select_nth_unstable_by(c.design.top, |&i, &j| {
                out[j].1.total_cmp(&out[i].1).then(i.cmp(&j))
            });
            let mut keep = vec![false; out.len()];
            for &i in &ids[..c.design.top] {
                keep[i] = true;
            }
            let mut choices = keep.into_iter();
            out.retain(|_| choices.next().unwrap());
        }
        Ok((out, a))
    }
    #[cfg(test)]
    pub fn result_table(&self, c: &Chart, masks: &[Vec<bool>]) -> Result<Table, String> {
        self.result_table_page(c, masks, None)
    }
    pub fn result_table_page(
        &self,
        c: &Chart,
        masks: &[Vec<bool>],
        page: Option<usize>,
    ) -> Result<Table, String> {
        self.result_with_total(c, masks, page)
            .map(|(table, _)| table)
    }
    pub fn result_with_total(
        &self,
        c: &Chart,
        masks: &[Vec<bool>],
        page: Option<usize>,
    ) -> Result<(Table, Option<f64>), String> {
        let (series, a) = self.calculate_series(c, masks, page)?;
        let mut t = Table {
            name: c.heading(self),
            ..Default::default()
        };
        t.columns.push(
            c.axis_name(self)
                .filter(|_| c.kind != Kind::Card)
                .unwrap_or_else(|| crate::locale::tr("Kategorie", "Category").into()),
        );
        let decimal = |n: f64| n.to_string().replace('.', ",");
        if matches!(c.options.mode, MATRIX | STACKED | STACKED_PERCENT) {
            t.columns.extend(a.headers);
            t.columns.push(crate::locale::tr("Gesamt", "Total").into());
        } else {
            t.columns.push(if c.options.mode == SLICER {
                crate::locale::tr("Anzahl", "Count").into()
            } else if c.options.mode == GEO {
                crate::locale::tr("Breitengrad", "Latitude").into()
            } else {
                crate::locale::tr("Wert", "Value").into()
            });
            if c.options.mode == COMBO {
                t.columns.push(
                    self.tables[c.table].columns[c.options.detail.ok_or(crate::locale::tr(
                        "Zweite Wertspalte fehlt.",
                        "Missing second value column.",
                    ))?]
                    .clone(),
                );
            }
        }
        for (i, (k, v)) in series.into_iter().enumerate() {
            let mut row = vec![k];
            if let Some(cells) = a.matrix.get(i) {
                row.extend(cells.iter().map(|n| n.map(decimal).unwrap_or_default()));
            }
            row.push(decimal(v));
            if let Some(n) = a.line.get(i) {
                row.push(n.map(decimal).unwrap_or_default());
            }
            t.rows.push(row);
        }
        Ok((t, a.total))
    }
}
