//! Table analytics and contiguous row filters for the local M interpreter.
//! Expressions stay typed and are rebound to the current source on every refresh.
use super::*;
use std::cmp::Ordering;
use value::logic::Logic;

type Criteria = Vec<(String, bool)>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum AnalysisJob {
    Rank {
        name: String,
        keys: Criteria,
        kind: Rank,
    },
    Extreme {
        keys: Criteria,
        maximum: bool,
        rows: RowLimit,
    },
    While {
        tail: bool,
        remove: bool,
        condition: Logic,
    },
    Remove {
        offset: usize,
        count: usize,
    },
    Alternate {
        offset: usize,
        skip: usize,
        take: usize,
    },
    Profile,
    Headers(HeaderOp),
    Buffer {
        delayed: bool,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum RowLimit {
    Count(usize),
    While(Logic),
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Rank {
    Competition,
    Dense,
    Ordinal,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum HeaderOp {
    Prefix(String),
    Trim,
    Clean,
    Upper,
    Lower,
}
impl Parser {
    fn row_count(&mut self) -> Res<usize> {
        usize::try_from(self.int()?).map_err(|_| {
            self.err(tr(
                "Nichtnegative Zeilenzahl erwartet.",
                "Expected a nonnegative row count.",
            ))
        })
    }
    fn row_limit(&mut self) -> Res<RowLimit> {
        if self.take("each") {
            Ok(RowLimit::While(self.logic()?))
        } else {
            Ok(RowLimit::Count(self.row_count()?))
        }
    }
    pub(super) fn analytics(&mut self, f: &str) -> Res<()> {
        let job = match f {
            "Table.Profile" => AnalysisJob::Profile,
            "Table.Buffer" => {
                // All inputs are local, materialized tables. Keep the requested
                // mode for export without allocating a second copy of the input.
                let delayed = if self.take(",") {
                    self.expect("[")?;
                    self.expect("BufferMode")?;
                    self.expect("=")?;
                    let delayed = self.take("BufferMode.Delayed");
                    if !delayed {
                        self.expect("BufferMode.Eager")?;
                    }
                    self.expect("]")?;
                    delayed
                } else {
                    false
                };
                AnalysisJob::Buffer { delayed }
            }
            "Table.FirstN" | "Table.Skip" | "Table.LastN" | "Table.RemoveLastN" => {
                let tail = matches!(f, "Table.LastN" | "Table.RemoveLastN");
                let remove = matches!(f, "Table.Skip" | "Table.RemoveLastN");
                let rows = if remove && self.peek() == ")" {
                    RowLimit::Count(1)
                } else {
                    self.expect(",")?;
                    self.row_limit()?
                };
                match rows {
                    RowLimit::Count(count) if tail => {
                        return self.extra(Transform::Tail { count, remove })
                    }
                    RowLimit::Count(count) => {
                        return self.extra(Transform::Rows {
                            skip: remove,
                            count,
                        })
                    }
                    RowLimit::While(condition) => AnalysisJob::While {
                        tail,
                        remove,
                        condition,
                    },
                }
            }
            "Table.Range" | "Table.RemoveRows" | "Table.AlternateRows" => {
                self.expect(",")?;
                let offset = self.row_count()?;
                let count = if self.take(",") {
                    Some(self.row_count()?)
                } else {
                    None
                };
                match f {
                    "Table.Range" => return self.extra(Transform::Range { offset, count }),
                    "Table.RemoveRows" => AnalysisJob::Remove {
                        offset,
                        count: count.unwrap_or(1),
                    },
                    _ => {
                        let skip = count.ok_or_else(|| self.err(limit()))?;
                        self.expect(",")?;
                        let take = self.row_count()?;
                        cycle_len(skip, take)?;
                        AnalysisJob::Alternate { offset, skip, take }
                    }
                }
            }
            "Table.MinN" | "Table.MaxN" => {
                self.expect(",")?;
                let keys = self.sort_keys()?;
                self.expect(",")?;
                AnalysisJob::Extreme {
                    keys,
                    maximum: f == "Table.MaxN",
                    rows: self.row_limit()?,
                }
            }
            "Table.AddRankColumn" => {
                self.expect(",")?;
                let name = self.text()?;
                self.expect(",")?;
                let keys = self.sort_keys()?;
                let kind = if self.take(",") {
                    self.expect("[")?;
                    self.expect("RankKind")?;
                    self.expect("=")?;
                    let kind = if self.take("RankKind.Dense") {
                        Rank::Dense
                    } else if self.take("RankKind.Ordinal") {
                        Rank::Ordinal
                    } else {
                        self.expect("RankKind.Competition")?;
                        Rank::Competition
                    };
                    self.expect("]")?;
                    kind
                } else {
                    Rank::Competition
                };
                AnalysisJob::Rank { name, keys, kind }
            }
            "Table.PrefixColumns" => {
                self.expect(",")?;
                AnalysisJob::Headers(HeaderOp::Prefix(self.text()?))
            }
            "Table.TransformColumnNames" => {
                self.expect(",")?;
                let each = self.take("each");
                let op = match self.name()?.as_str() {
                    "Text.Trim" => HeaderOp::Trim,
                    "Text.Clean" => HeaderOp::Clean,
                    "Text.Upper" => HeaderOp::Upper,
                    "Text.Lower" => HeaderOp::Lower,
                    _ => {
                        return Err(self.err(tr(
                            "Text.Trim, Text.Clean, Text.Upper oder Text.Lower erwartet.",
                            "Expected Text.Trim, Text.Clean, Text.Upper or Text.Lower.",
                        )))
                    }
                };
                if each {
                    self.expect("(")?;
                    self.expect("_")?;
                    self.expect(")")?;
                }
                AnalysisJob::Headers(op)
            }
            _ => unreachable!(),
        };
        self.extra(Transform::Analytics(job))
    }
}
fn cycle_len(skip: usize, take: usize) -> Res<usize> {
    skip.checked_add(take).filter(|n| *n > 0).ok_or_else(|| {
        tr(
            "Ungültige Länge des Zeilenintervalls.",
            "Invalid row interval length.",
        )
        .into()
    })
}
fn render_keys(keys: &Criteria) -> String {
    let parts: Vec<_> = keys
        .iter()
        .map(|(name, asc)| {
            format!(
                "{{{}, Order.{}}}",
                quote(name),
                if *asc { "Ascending" } else { "Descending" }
            )
        })
        .collect();
    if let [key] = parts.as_slice() {
        key.clone()
    } else {
        format!("{{{}}}", parts.join(", "))
    }
}
impl AnalysisJob {
    pub(in super::super) fn structural(&self) -> bool {
        matches!(self, Self::Headers(_) | Self::Profile | Self::Rank { .. })
    }
    pub(in super::super) fn title(&self) -> &'static str {
        match self {
            Self::Rank { .. } => tr("Rangspalte hinzufügen", "Add rank column"),
            Self::Extreme { maximum: true, .. } => tr("Höchste Werte", "Largest values"),
            Self::Extreme { .. } => tr("Niedrigste Werte", "Smallest values"),
            Self::While { tail, remove, .. } => match (*tail, *remove) {
                (true, true) => tr("Endzeilen bedingt entfernen", "Remove trailing rows while"),
                (true, false) => tr("Endzeilen bedingt behalten", "Keep trailing rows while"),
                (false, true) => tr(
                    "Anfangszeilen bedingt entfernen",
                    "Remove leading rows while",
                ),
                (false, false) => tr("Anfangszeilen bedingt behalten", "Keep leading rows while"),
            },
            Self::Alternate { .. } => tr("Zeilen abwechselnd entfernen", "Remove alternate rows"),
            Self::Remove { .. } => tr("Zeilenbereich entfernen", "Remove row range"),
            Self::Headers(_) => tr("Spaltennamen umwandeln", "Transform column names"),
            Self::Profile => tr("Spaltenprofil", "Column profile"),
            Self::Buffer { .. } => tr("Tabelle puffern", "Buffer table"),
        }
    }
    pub(super) fn render(&self, p: &str) -> String {
        match self {
            Self::Rank { name, keys, kind } => format!(
                "Table.AddRankColumn({p}, {}, {}, [RankKind = RankKind.{}])",
                quote(name),
                render_keys(keys),
                match kind {
                    Rank::Competition => "Competition",
                    Rank::Ordinal => "Ordinal",
                    Rank::Dense => "Dense",
                }
            ),
            Self::Extreme {
                keys,
                maximum,
                rows,
            } => format!(
                "Table.{}({p}, {}, {})",
                if *maximum { "MaxN" } else { "MinN" },
                render_keys(keys),
                match rows {
                    RowLimit::Count(n) => n.to_string(),
                    RowLimit::While(c) => format!("each {}", c.render()),
                }
            ),
            Self::While {
                tail,
                remove,
                condition,
            } => {
                let name = match (*tail, *remove) {
                    (true, true) => "RemoveLastN",
                    (true, false) => "LastN",
                    (false, true) => "Skip",
                    (false, false) => "FirstN",
                };
                format!("Table.{name}({p}, each {})", condition.render())
            }
            Self::Profile => format!("Table.Profile({p})"),
            Self::Buffer { delayed } => format!(
                "Table.Buffer({p}{})",
                if *delayed {
                    ", [BufferMode = BufferMode.Delayed]"
                } else {
                    ""
                }
            ),
            Self::Alternate { offset, skip, take } => {
                format!("Table.AlternateRows({p}, {offset}, {skip}, {take})")
            }
            Self::Remove { offset, count } => format!("Table.RemoveRows({p}, {offset}, {count})"),
            Self::Headers(HeaderOp::Prefix(text)) => {
                format!("Table.PrefixColumns({p}, {})", quote(text))
            }
            Self::Headers(op) => format!(
                "Table.TransformColumnNames({p}, Text.{})",
                match op {
                    HeaderOp::Upper => "Upper",
                    HeaderOp::Lower => "Lower",
                    HeaderOp::Clean => "Clean",
                    HeaderOp::Trim => "Trim",
                    HeaderOp::Prefix(_) => unreachable!(),
                }
            ),
        }
    }

    pub(in super::super) fn apply(
        &self,
        t: &mut Table,
        formulas: &mut Formulas,
        schema: bool,
    ) -> Res<()> {
        match self {
            Self::Buffer { .. } => (),
            Self::Rank { name, keys, kind } => {
                validate_new_column(t, name)?;
                let mut columns = t.columns.clone();
                columns.push(name.clone());
                width(&columns, t.rows.len())?;
                transformation_size(
                    t,
                    t.rows.len().saturating_mul(t.rows.len().to_string().len()),
                )?;
                order(t, keys, false, Some(*kind))?;
                t.columns = columns;
            }
            Self::Extreme {
                keys,
                maximum,
                rows,
            } => {
                order(t, keys, *maximum, None)?;
                let n = match rows {
                    RowLimit::Count(n) => *n,
                    RowLimit::While(condition) => {
                        condition.mask(t)?.into_iter().take_while(|b| *b).count()
                    }
                };
                t.rows.truncate(n);
            }
            Self::While {
                tail,
                remove,
                condition,
            } => {
                let mask = condition.mask(t)?;
                let n = if *tail {
                    mask.into_iter().rev().take_while(|b| *b).count()
                } else {
                    mask.into_iter().take_while(|b| *b).count()
                };
                let split = if *tail { t.rows.len() - n } else { n };
                if *tail == *remove {
                    t.rows.truncate(split);
                } else {
                    t.rows.drain(..split);
                }
            }
            Self::Remove { offset, count } => {
                let len = t.rows.len();
                t.rows
                    .drain((*offset).min(len)..offset.saturating_add(*count).min(len));
            }
            Self::Alternate { offset, skip, take } => {
                let cycle = cycle_len(*skip, *take)?;
                let mut i = 0;
                t.rows.retain(|_| {
                    let keep = i < *offset || (i - offset) % cycle >= *skip;
                    i += 1;
                    keep
                });
            }
            Self::Profile => {
                profile(t, schema)?;
                formulas.clear();
            }
            Self::Headers(op) => {
                if matches!(op,HeaderOp::Prefix(prefix) if prefix.len()>4096) {
                    return Err(limit().into());
                }
                let names: Vec<_> = t
                    .columns
                    .iter()
                    .map(|name| match op {
                        HeaderOp::Prefix(prefix) => format!("{prefix}.{name}"),
                        HeaderOp::Clean => name.chars().filter(|c| !c.is_control()).collect(),
                        HeaderOp::Trim => name.trim().to_owned(),
                        HeaderOp::Lower => name.to_lowercase(),
                        HeaderOp::Upper => name.to_uppercase(),
                    })
                    .collect();
                width(&names, t.rows.len())?;
                if t.columns != names {
                    t.columns = names;
                    formulas.clear();
                }
            }
        }
        Ok(())
    }
}

// Infer a column's comparison domain once. Comparing a pair as numbers and
// another pair as strings would make a non-transitive order for mixed data.
fn numeric_column(t: &Table, col: usize) -> bool {
    t.rows
        .iter()
        .all(|row| row[col].trim().is_empty() || number(&row[col]).is_some())
}

fn order(t: &mut Table, keys: &Criteria, reverse: bool, rank: Option<Rank>) -> Res<()> {
    if keys.is_empty() || keys.len() > MAX_STEPS {
        return Err(limit().into());
    }
    let mut used = HashSet::new();
    let mut columns = Vec::new();
    for (name, ascending) in keys {
        let col = index(t, name)?;
        if !used.insert(col) {
            return Err(tr(
                "Mehrfach verwendete Sortierspalte.",
                "Duplicate sort column.",
            )
            .into());
        }
        let parsed = numeric_column(t, col).then(|| {
            t.rows
                .iter()
                .map(|row| ordered_number(&row[col]))
                .collect::<Vec<_>>()
        });
        columns.push((col, *ascending != reverse, parsed));
    }
    let compare = |&a: &usize, &b: &usize| {
        for (col, ascending, values) in &columns {
            let comparison = if let Some(values) = values {
                // Local numbers are finite. A missing value sorts before a number.
                values[a].partial_cmp(&values[b]).unwrap_or(Ordering::Equal)
            } else {
                t.rows[a][*col].cmp(&t.rows[b][*col])
            };
            if comparison != Ordering::Equal {
                return if *ascending {
                    comparison
                } else {
                    comparison.reverse()
                };
            }
        }
        Ordering::Equal
    };
    let mut order: Vec<usize> = (0..t.rows.len()).collect();
    order.sort_by(compare);
    let ranks = rank.map(|kind| {
        let mut current = 0;
        order
            .iter()
            .enumerate()
            .map(|(i, id)| {
                if i == 0
                    || matches!(kind, Rank::Ordinal)
                    || compare(&order[i - 1], id) != Ordering::Equal
                {
                    current = if matches!(kind, Rank::Dense) {
                        current + 1
                    } else {
                        i + 1
                    };
                }
                current
            })
            .collect::<Vec<_>>()
    });
    let mut source = std::mem::take(&mut t.rows);
    t.rows = order
        .into_iter()
        .enumerate()
        .map(|(i, id)| {
            let mut row = std::mem::take(&mut source[id]);
            if let Some(ranks) = &ranks {
                row.push(ranks[i].to_string());
            }
            row
        })
        .collect();
    Ok(())
}

fn profile(t: &mut Table, schema: bool) -> Res<()> {
    let labels = [
        "Column",
        "Min",
        "Max",
        "Average",
        "StandardDeviation",
        "Count",
        "NullCount",
        "DistinctCount",
    ];
    let mut rows = Vec::new();
    if !schema {
        // Count and DistinctCount include blanks. Mean and sample standard
        // deviation use only the nonblank values of wholly numeric columns.
        let mut result_bytes = 0usize;
        for (col, name) in t.columns.iter().enumerate() {
            let mut out = vec![
                name.clone(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ];
            let mut used = HashSet::new();
            let numeric = numeric_column(t, col);
            let (mut n, mut mean, mut m2) = (0usize, 0., 0.);
            let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
            let (mut first, mut last) = (None::<&str>, None::<&str>);
            for row in &t.rows {
                let text = row[col].as_str();
                if text.trim().is_empty() {
                    continue;
                }
                n += 1;
                if numeric {
                    let value = number(text).ok_or_else(|| limit().to_owned())?;
                    used.insert((
                        (if value == 0. { 0. } else { value }).to_bits(),
                        number_key(value, text).1,
                    ));
                    min = min.min(value);
                    max = max.max(value);
                    let delta = value - mean;
                    mean += delta / n as f64;
                    m2 += delta * (value - mean);
                } else {
                    first = Some(first.map_or(text, |old| old.min(text)));
                    last = Some(last.map_or(text, |old| old.max(text)));
                }
            }
            let distinct = if numeric {
                if n > 0 {
                    if !mean.is_finite() || !m2.is_finite() {
                        return Err(format!(
                            "{name} · {}",
                            tr("Zahlenbereich überschritten.", "Numeric overflow.")
                        ));
                    }
                    out[1] = decimal(min);
                    out[2] = decimal(max);
                    if min.abs().max(max.abs()) >= 9_007_199_254_740_992. {
                        if let Some((lo, hi)) =
                            int64_extrema(t.rows.iter().map(|r| r[col].as_str()))
                        {
                            out[1] = lo.to_string();
                            out[2] = hi.to_string();
                        }
                    }
                    out[3] = decimal(mean);
                    if n > 1 {
                        out[4] = decimal((m2.max(0.) / (n - 1) as f64).sqrt());
                    }
                }
                used.len()
            } else {
                out[1] = first.unwrap_or_default().into();
                out[2] = last.unwrap_or_default().into();
                t.rows
                    .iter()
                    .map(|r| r[col].as_str())
                    .filter(|s| !s.trim().is_empty())
                    .collect::<HashSet<_>>()
                    .len()
            };
            let nulls = t.rows.len() - n;
            out.extend([
                t.rows.len().to_string(),
                nulls.to_string(),
                (distinct + usize::from(nulls > 0)).to_string(),
            ]);
            result_bytes += out.iter().map(String::len).sum::<usize>();
            if result_bytes > MAX_EXTRA {
                return Err(limit().into());
            }
            rows.push(out);
        }
    }
    t.rows = rows;
    t.columns = labels.into_iter().map(str::to_owned).collect();
    Ok(())
}
