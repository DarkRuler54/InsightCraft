//! Table transformations shared by the M editor, schema validation and source refresh.
use super::*;
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Transform {
    Reverse,
    Analytics(m::analytics::AnalysisJob),
    Shape(m::shape::Shape),
    Extract(m::extract::Extraction),
    ReplaceLiteral(m::convert::Replacement),
    Project {
        fields: Vec<String>,
        nulls: bool,
    },
    Range {
        offset: usize,
        count: Option<usize>,
    },
    Tail {
        count: usize,
        remove: bool,
    },
    CopyField {
        field: String,
        name: String,
    },
    Reorder(Vec<String>),
    Convert(m::convert::Batch),
    Scalar(m::convert::Scalar),
    Where(m::value::logic::Logic),
    Let(m::branches::Program),
    Relate(cross::Relate),
    Compose(m::value::Computed),
    Select(Vec<String>),
    Fill {
        field: String,
        down: bool,
    },
    Split {
        field: String,
        delimiter: String,
        names: Vec<String>,
    },
    Combine {
        fields: Vec<String>,
        delimiter: String,
        name: String,
    },
    Group {
        #[serde(default)]
        local: bool,
        keys: Vec<String>,
        aggregates: Vec<Aggregate>,
    },
    Rows {
        skip: bool,
        count: usize,
    },
    Distinct(Vec<String>),
    Test {
        field: String,
        condition: Condition,
        value: String,
    },
    Cast {
        field: String,
        target: ColumnType,
    },
    Index {
        name: String,
        start: i64,
        increment: i64,
    },
    ReplaceExact {
        field: String,
        from: String,
        to: String,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Condition {
    Starts,
    Ends,
    Contains,
    AtLeast,
    AtMost,
    Blank,
    Present,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum ColumnType {
    Logical,
    Number,
    Integer,
    Text,
    Date,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Aggregate {
    pub name: String,
    pub field: Option<String>,
    pub method: Method,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Method {
    Mode,
    Percentile {
        p: f64,
        interpolation: Interpolation,
    },
    Count,
    NonNull,
    DistinctCount,
    Median,
    First,
    Last,
    StdDev,
    Product,
    Sum,
    Average,
    Min,
    Max,
    Rows,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Interpolation {
    ExcelInc,
    ExcelExc,
    SqlCont,
    SqlDisc,
}
impl Interpolation {
    pub fn name(self) -> &'static str {
        match self {
            Self::ExcelInc => "ExcelInc",
            Self::ExcelExc => "ExcelExc",
            Self::SqlCont => "SqlCont",
            Self::SqlDisc => "SqlDisc",
        }
    }
    fn value(self, p: f64, values: &[f64]) -> Res<f64> {
        let n = values.len() as f64;
        let pos = match self {
            Self::ExcelInc | Self::SqlCont => p * (n - 1.),
            Self::ExcelExc => p * (n + 1.) - 1.,
            Self::SqlDisc => (p * n).ceil().max(1.) - 1.,
        };
        if !(0. ..=n - 1.).contains(&pos) {
            return Err(tr(
                "Das Perzentil ist für diese Stichprobe nicht definiert.",
                "This percentile is undefined for the sample size.",
            )
            .into());
        }
        let lo = values[pos.floor() as usize];
        let hi = values[pos.ceil() as usize];
        Ok((1. - pos.fract()) * lo + pos.fract() * hi)
    }
}
impl Method {
    pub fn function(self) -> &'static str {
        match self {
            Self::Count | Self::DistinctCount => "List.Count",
            Self::NonNull => "List.NonNullCount",
            Self::Mode => "List.Mode",
            Self::Percentile { .. } => "List.Percentile",
            Self::Median => "List.Median",
            Self::First => "List.First",
            Self::Last => "List.Last",
            Self::StdDev => "List.StandardDeviation",
            Self::Product => "List.Product",
            Self::Sum => "List.Sum",
            Self::Average => "List.Average",
            Self::Min => "List.Min",
            Self::Max => "List.Max",
            Self::Rows => "Table.RowCount",
        }
    }
}

pub(super) fn indices(t: &Table, fields: &[String]) -> Res<Vec<usize>> {
    let ids: Vec<_> = fields
        .iter()
        .map(|name| index(t, name))
        .collect::<Res<_>>()?;
    if ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return Err(tr("Mehrfach verwendete Spalte.", "Duplicate column.").into());
    }
    Ok(ids)
}
pub(super) fn width(names: &[String], rows: usize) -> Res<()> {
    let mut used = HashSet::new();
    if names.is_empty() || names.len() > 1024 || names.len().saturating_mul(rows) > 4_000_000 {
        return Err(tr(
            "Die Ergebnistabelle braucht 1 bis 1.024 Spalten und höchstens vier Millionen Zellen.",
            "The result needs 1 to 1,024 columns and at most four million cells.",
        )
        .into());
    }
    if names.iter().any(|name| {
        name.trim().is_empty()
            || name.trim() != name
            || name.len() > 4096
            || !used.insert(name.to_lowercase())
    }) {
        return Err(tr(
            "Leere, doppelte oder zu lange Spaltennamen im Ergebnis.",
            "Result has blank, duplicate or overly long column names.",
        )
        .into());
    }
    Ok(())
}
fn sync_formulas(t: &Table, formulas: &mut Formulas) -> Res<()> {
    formulas.retain(|(n, _)| t.columns.contains(n));
    let schema = Table {
        columns: t.columns.clone(),
        ..Default::default()
    };
    for (name, expr) in formulas {
        formula::calculate(&schema, expr).map_err(|e| format!("{name} · {e}"))?;
    }
    Ok(())
}
pub(super) fn writable(formulas: &Formulas, field: &str) -> Res<()> {
    if is_calculated(formulas, field) {
        return Err(tr(
            "Ändern Sie die Formel für die berechnete Spalte.",
            "Change the formula of this calculated column.",
        )
        .into());
    }
    Ok(())
}
pub(super) fn as_number(v: &str, field: &str, i: usize) -> Res<f64> {
    number(v).ok_or_else(|| {
        format!(
            "{field} · {} {} · {}",
            tr("Zeile", "Row"),
            i + 1,
            tr("Zahl erwartet.", "Expected a number.")
        )
    })
}
pub(super) fn decimal(n: f64) -> String {
    // Keep an exponent compact when casting values such as 1e308 over long columns.
    let text = if n != 0. && !(1e-10..1e20).contains(&n.abs()) {
        format!("{n:e}")
    } else {
        n.to_string()
    };
    text.replace('.', ",")
}

impl Transform {
    pub fn title(&self) -> String {
        match self {
            Self::Analytics(job) => job.title().into(),
            Self::Shape(shape) => shape.title().into(),
            Self::Extract(job) => job.title(),
            Self::ReplaceLiteral(job) => job.title(),
            Self::Project { fields, .. } => format!(
                "{} · {}",
                tr("Spalten auswählen", "Select columns"),
                fields.join(", ")
            ),
            Self::Reverse => tr("Reihenfolge umkehren", "Reverse rows").into(),
            Self::Range { offset, count } => format!(
                "{} · {} · {}",
                tr("Zeilenbereich", "Row range"),
                offset,
                count.map_or_else(|| "…".into(), |v| v.to_string())
            ),
            Self::Tail { count, remove } => format!(
                "{} · {count}",
                if *remove {
                    tr("Letzte Zeilen entfernen", "Remove last rows")
                } else {
                    tr("Letzte Zeilen", "Last rows")
                }
            ),
            Self::CopyField { field, name } => {
                format!("{} · {field} → {name}", tr("Duplizieren", "Duplicate"))
            }
            Self::Reorder(_) => tr("Spalten neu anordnen", "Reorder columns").into(),
            Self::Convert(job) => job.title(),
            Self::Scalar(job) => job.title(),
            Self::Where(_) => tr("Bedingte Auswahl", "Conditional filter").into(),
            Self::Let(p) => p.title(),
            Self::Relate(op) => op.title(),
            Self::Compose(job) => {
                format!("{} · {}", job.name, tr("Zeilenausdruck", "Row expression"))
            }
            Self::Select(cols) => format!(
                "{} · {}",
                tr("Spalten auswählen", "Select columns"),
                cols.join(", ")
            ),
            Self::Split { field, .. } => format!("{field} · {}", tr("Teilen", "Split")),
            Self::Fill { field, down } => format!(
                "{field} · {}",
                if *down {
                    tr("Nach unten ausfüllen", "Fill down")
                } else {
                    tr("Nach oben ausfüllen", "Fill up")
                }
            ),
            Self::Combine { name, .. } => format!("{name} · {}", tr("Zusammenführen", "Combine")),
            Self::Group { keys, .. } => {
                format!("{} · {}", tr("Gruppieren", "Group by"), keys.join(", "))
            }
            Self::Rows { skip, count } => format!(
                "{} · {count}",
                if *skip {
                    tr("Zeilen überspringen", "Skip rows")
                } else {
                    tr("Erste Zeilen", "First rows")
                }
            ),
            Self::Distinct(cols) => format!(
                "{} · {}",
                tr("Eindeutige Zeilen", "Distinct rows"),
                cols.join(", ")
            ),
            Self::Test { field, .. } => {
                format!("{field} · {}", tr("Zeilen filtern", "Filter rows"))
            }
            Self::Cast { field, .. } => {
                format!("{field} · {}", tr("Datentyp ändern", "Change type"))
            }
            Self::Index { name, .. } => format!("{name} · Index"),
            Self::ReplaceExact { field, .. } => format!(
                "{field} · {}",
                tr("Ganze Werte ersetzen", "Replace exact values")
            ),
        }
    }
    pub fn structural(&self) -> bool {
        if let Self::Analytics(job) = self {
            return job.structural();
        }
        matches!(
            self,
            Self::Project { .. }
                | Self::Extract(_)
                | Self::Shape(_)
                | Self::Select(_)
                | Self::Let(_)
                | Self::Scalar(_)
                | Self::Reorder(_)
                | Self::CopyField { .. }
                | Self::Relate(_)
                | Self::Compose(_)
                | Self::Split { .. }
                | Self::Combine { .. }
                | Self::Group { .. }
                | Self::Index { .. }
        )
    }
    pub(super) fn apply(
        &self,
        t: &mut Table,
        formulas: &mut Formulas,
        scope: Scope<'_>,
    ) -> Res<()> {
        match self {
            Self::Analytics(job) => job.apply(t, formulas, scope.schema)?,
            Self::ReplaceLiteral(job) => job.apply(t, formulas)?,
            Self::Project { fields, nulls } => {
                width(fields, 0)?;
                let mut selected = vec![];
                for field in fields {
                    if t.columns.contains(field) {
                        selected.push(field.clone());
                    } else if *nulls {
                        t.columns.push(field.clone());
                        width(&t.columns, t.rows.len())?;
                        for row in &mut t.rows {
                            row.push(String::new())
                        }
                        selected.push(field.clone());
                    }
                }
                Self::Select(selected).apply(t, formulas, scope)?;
            }
            Self::Extract(job) => {
                job.apply(t)?;
                formulas.clear();
            }
            Self::Shape(shape) => {
                shape.apply(t, scope.schema)?;
                formulas.clear();
            }
            Self::Reverse => t.rows.reverse(),
            Self::Range { offset, count } => {
                t.rows.drain(..(*offset).min(t.rows.len()));
                if let Some(n) = count {
                    t.rows.truncate(*n);
                }
            }
            Self::Tail { count, remove } => {
                let keep = t.rows.len().saturating_sub(*count);
                if *remove {
                    t.rows.truncate(keep);
                } else {
                    t.rows.drain(..keep);
                }
            }
            Self::CopyField { field, name } => {
                let i = index(t, field)?;
                validate_new_column(t, name)?;
                transformation_size(t, t.rows.iter().map(|r| r[i].len()).sum())?;
                t.columns.push(name.clone());
                width(&t.columns, t.rows.len())?;
                for row in &mut t.rows {
                    row.push(row[i].clone());
                }
            }
            Self::Reorder(names) => {
                let mut ids = indices(t, names)?;
                let mut cols = t.columns.clone();
                ids.sort_unstable();
                for (&i, name) in ids.iter().zip(names) {
                    cols[i].clone_from(name);
                }
                Self::Select(cols).apply(t, formulas, scope)?;
            }
            Self::Convert(job) => job.apply(t, formulas)?,
            Self::Scalar(job) => job.apply(t, formulas)?,
            Self::Where(expr) => {
                let mut mask = expr.mask(t)?.into_iter();
                t.rows.retain(|_| mask.next() == Some(true));
            }
            Self::Let(p) => p.apply(t, formulas, scope)?,
            Self::Compose(job) => job.apply(t)?,
            Self::Relate(op) => {
                op.apply(t, scope)?;
                formulas.clear();
            }
            Self::Select(names) => {
                let ids = indices(t, names)?;
                width(names, t.rows.len())?;
                t.columns.clone_from(names);
                for r in &mut t.rows {
                    let mut old = std::mem::take(r);
                    *r = ids.iter().map(|&j| std::mem::take(&mut old[j])).collect();
                }
                sync_formulas(t, formulas)?;
            }
            Self::Fill { field, down } => {
                let col = index(t, field)?;
                writable(formulas, field)?;
                let count = t.rows.len();
                let order = (0..count).map(|i| if *down { i } else { count - 1 - i });
                // Bound expansion before copying a long value across many empty cells.
                let mut previous_len = 0usize;
                let mut growth = 0usize;
                for i in order.clone() {
                    let size = t.rows[i][col].len();
                    if size == 0 {
                        growth = growth.saturating_add(previous_len);
                    } else {
                        previous_len = size;
                    }
                }
                transformation_size(t, growth)?;
                let mut previous = None::<usize>;
                for i in order {
                    if t.rows[i][col].is_empty() {
                        if let Some(j) = previous {
                            t.rows[i][col] = t.rows[j][col].clone();
                        }
                    } else {
                        previous = Some(i);
                    }
                }
                recompute(t, formulas)?;
            }
            Self::Distinct(names) => {
                let ids = indices(t, names)?;
                if ids.is_empty() {
                    return Err(tr(
                        "Mindestens eine Schlüsselspalte angeben.",
                        "Specify at least one key column.",
                    )
                    .into());
                }
                let mut seen = HashSet::new();
                let mut keep: Vec<_> = t
                    .rows
                    .iter()
                    .map(|row| seen.insert(ids.iter().map(|&j| &row[j]).collect::<Vec<_>>()))
                    .collect();
                drop(seen);
                let mut mask = keep.drain(..);
                t.rows.retain(|_| mask.next() == Some(true));
            }
            Self::Rows { skip, count } => {
                if *skip {
                    t.rows.drain(..(*count).min(t.rows.len()));
                } else {
                    t.rows.truncate(*count);
                }
            }
            Self::Test {
                field,
                condition,
                value,
            } => {
                let i = index(t, field)?;
                let cutoff = if matches!(condition, Condition::AtMost | Condition::AtLeast) {
                    ordered_number(value).ok_or(tr(
                        "Zahl als Vergleichswert erforderlich.",
                        "Expected a numeric comparison value.",
                    ))?
                } else {
                    (0., 0)
                };
                t.rows.retain(|r| {
                    let v = &r[i];
                    match condition {
                        Condition::Starts => v.starts_with(value),
                        Condition::Ends => v.ends_with(value),
                        Condition::Contains => v.contains(value),
                        Condition::AtLeast => ordered_number(v).is_some_and(|x| x >= cutoff),
                        Condition::AtMost => ordered_number(v).is_some_and(|x| x <= cutoff),
                        Condition::Blank => v.is_empty(),
                        Condition::Present => !v.is_empty(),
                    }
                });
            }
            Self::Split {
                field,
                delimiter,
                names,
            } => {
                let col = index(t, field)?;
                if delimiter.is_empty() || names.len() < 2 {
                    return Err(tr(
                        "Trennzeichen und mindestens zwei Zielspalten angeben.",
                        "Specify a delimiter and at least two output columns.",
                    )
                    .into());
                }
                t.columns.splice(col..=col, names.clone());
                width(&t.columns, t.rows.len())?;
                for (n, row) in t.rows.iter_mut().enumerate() {
                    let old = std::mem::take(&mut row[col]);
                    let mut parts: Vec<String> = old
                        .split(delimiter)
                        .take(names.len() + 1)
                        .map(str::to_string)
                        .collect();
                    if parts.len() > names.len() {
                        return Err(format!(
                            "{} {} · {}",
                            tr("Zeile", "Row"),
                            n + 1,
                            tr(
                                "Weitere Zielspalten zum Teilen erforderlich.",
                                "More output columns are required for this split."
                            )
                        ));
                    }
                    parts.resize(names.len(), String::new());
                    row.splice(col..=col, parts);
                }
                if names.contains(field) {
                    writable(formulas, field)?;
                }
                sync_formulas(t, formulas)?;
                recompute(t, formulas)?;
            }
            Self::Combine {
                fields,
                delimiter,
                name,
            } => {
                let ids = indices(t, fields)?;
                if ids.len() < 2 {
                    return Err(tr(
                        "Mindestens zwei Spalten zum Verbinden angeben.",
                        "Choose at least two columns to combine.",
                    )
                    .into());
                }
                let first = *ids.iter().min().unwrap();
                let removed: HashSet<_> = ids.iter().copied().collect();
                let retained: Vec<_> = (0..t.columns.len())
                    .filter(|i| !removed.contains(i))
                    .collect();
                let mut cols: Vec<_> = retained.iter().map(|&i| t.columns[i].clone()).collect();
                cols.insert(first, name.clone());
                width(&cols, t.rows.len())?;
                transformation_size(
                    t,
                    delimiter
                        .len()
                        .saturating_mul(ids.len() - 1)
                        .saturating_mul(t.rows.len()),
                )?;
                for row in &mut t.rows {
                    let mut old = std::mem::take(row);
                    let value = ids
                        .iter()
                        .map(|&i| old[i].as_str())
                        .collect::<Vec<_>>()
                        .join(delimiter);
                    *row = retained
                        .iter()
                        .map(|&i| std::mem::take(&mut old[i]))
                        .collect();
                    row.insert(first, value);
                }
                t.columns = cols;
                writable(formulas, name)?;
                sync_formulas(t, formulas)?;
                recompute(t, formulas)?;
            }
            Self::Group {
                keys,
                aggregates,
                local,
            } => {
                group(t, keys, aggregates, *local)?;
                formulas.clear();
            }
            Self::Index {
                name,
                start,
                increment,
            } => {
                validate_new_column(t, name)?;
                t.columns.push(name.clone());
                width(&t.columns, t.rows.len())?;
                for (i, row) in t.rows.iter_mut().enumerate() {
                    let val = increment
                        .checked_mul(i as i64)
                        .and_then(|v| v.checked_add(*start))
                        .ok_or(tr(
                            "Index außerhalb des Zahlenbereichs.",
                            "Index out of range.",
                        ))?;
                    row.push(val.to_string());
                }
            }
            Self::Cast { field, target } => {
                let col = index(t, field)?;
                writable(formulas, field)?;
                for (i, row) in t.rows.iter_mut().enumerate() {
                    let old = &row[col];
                    if old.trim().is_empty() {
                        continue;
                    }
                    row[col] = match target {
                        ColumnType::Number => decimal(as_number(old, field, i)?),
                        ColumnType::Logical => old
                            .trim()
                            .to_ascii_lowercase()
                            .parse::<bool>()
                            .map_err(|_| tr("Wahrheitswert erwartet.", "Boolean value expected."))?
                            .to_string(),
                        ColumnType::Integer => old
                            .trim()
                            .parse::<i64>()
                            .map_err(|_| {
                                format!(
                                    "{field} · {} {}",
                                    tr("Ganzzahl erwartet in Zeile", "Expected an integer in row"),
                                    i + 1
                                )
                            })?
                            .to_string(),
                        ColumnType::Date => date_label(old, 4).ok_or_else(|| {
                            format!(
                                "{field} · {} {}",
                                tr("Ungültiges Datum in Zeile", "Invalid date in row"),
                                i + 1
                            )
                        })?,
                        ColumnType::Text => continue,
                    };
                }
                recompute(t, formulas)?;
            }
            Self::ReplaceExact { field, from, to } => {
                let col = index(t, field)?;
                writable(formulas, field)?;
                let hits = t.rows.iter().filter(|r| r[col] == *from).count();
                transformation_size(t, hits.saturating_mul(to.len().saturating_sub(from.len())))?;
                for row in &mut t.rows {
                    if row[col] == *from {
                        row[col].clone_from(to);
                    }
                }
                recompute(t, formulas)?;
            }
        }
        Ok(())
    }
}

fn group(t: &mut Table, keys: &[String], aggregates: &[Aggregate], local: bool) -> Res<()> {
    if aggregates.is_empty() || aggregates.len() > 32 {
        return Err(tr(
            "Eine bis 32 Aggregationen angeben.",
            "Specify between one and 32 aggregations.",
        )
        .into());
    }
    if aggregates
        .iter()
        .any(|a| matches!(a.method,Method::Percentile{p,..} if !(0. ..=1.).contains(&p)))
    {
        return Err(tr(
            "Das Perzentil muss zwischen 0 und 1 liegen.",
            "Percentile must be between 0 and 1.",
        )
        .into());
    }
    let mut columns = keys.to_vec();
    columns.extend(aggregates.iter().map(|a| a.name.clone()));
    width(&columns, 0)?;
    let fields = aggregates
        .iter()
        .map(|a| match &a.field {
            Some(n) if !matches!(a.method, Method::Rows) => index(t, n).map(Some),
            None if matches!(a.method, Method::Rows) => Ok(None),
            _ => Err(tr("Ungültige Gruppierung.", "Invalid grouping.").into()),
        })
        .collect::<Res<Vec<_>>>()?;
    let ids = indices(t, keys)?;
    let mut lookup = HashMap::new();
    let mut groups = Vec::<Vec<usize>>::new();
    let mut previous = None;
    for (i, row) in t.rows.iter().enumerate() {
        let key: Vec<_> = ids.iter().map(|&j| row[j].as_str()).collect();
        if local {
            if previous.as_ref() != Some(&key) {
                groups.push(Vec::new());
                previous = Some(key);
            }
            groups.last_mut().unwrap().push(i);
            continue;
        }
        let k = *lookup.entry(key).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[k].push(i);
    }
    drop(lookup);
    width(&columns, groups.len())?;
    let mut rows = Vec::with_capacity(groups.len());
    let mut bytes = 0usize;
    for group in groups {
        let mut row: Vec<_> = ids.iter().map(|&j| t.rows[group[0]][j].clone()).collect();
        bytes = bytes.saturating_add(row.iter().map(String::len).sum::<usize>());
        for (agg, field) in aggregates.iter().zip(&fields) {
            let item = if let Some(j) = field {
                aggregate(t, &group, *j, agg.method)?
            } else {
                group.len().to_string()
            };
            bytes = bytes.saturating_add(item.len());
            if bytes > MAX_EXTRA {
                return Err(tr(
                    "Das Gruppenergebnis ist zu groß.",
                    "Grouped result too large.",
                )
                .into());
            }
            row.push(item);
        }
        rows.push(row);
    }
    t.rows = rows;
    t.columns = columns;
    Ok(())
}

pub(super) fn int64_extrema<'a>(cells: impl Iterator<Item = &'a str>) -> Option<(i64, i64)> {
    let mut ints = cells
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<i64>().ok());
    let first = ints.next()??;
    ints.try_fold((first, first), |(lo, hi), v| {
        v.map(|i| (lo.min(i), hi.max(i)))
    })
}

/// Shared by Table.Group and nested table aggregations. The group holds source
/// indices, so a failed numeric conversion still points to the original row.
pub(super) fn aggregate(t: &Table, group: &[usize], j: usize, method: Method) -> Res<String> {
    let bad = || {
        tr(
            "Gruppenergebnis außerhalb des Zahlenbereichs.",
            "Group result out of range.",
        )
        .to_owned()
    };
    match method {
        Method::Rows | Method::Count => return Ok(group.len().to_string()),
        Method::NonNull => {
            return Ok(group
                .iter()
                .filter(|&&i| !t.rows[i][j].is_empty())
                .count()
                .to_string())
        }
        Method::DistinctCount => {
            return Ok(group
                .iter()
                .map(|&i| &t.rows[i][j])
                .collect::<HashSet<_>>()
                .len()
                .to_string())
        }
        Method::Mode => {
            // Keep the last value that reaches the maximum frequency.
            // Treat a purely numeric group consistently across decimal formats.
            let numeric = group
                .iter()
                .all(|&i| t.rows[i][j].trim().is_empty() || number(&t.rows[i][j]).is_some());
            let mut frequencies = HashMap::new();
            let mut highest = 0usize;
            let mut result = None;
            for &i in group {
                let text = &t.rows[i][j];
                let key = if numeric {
                    let bits = ordered_number(text)
                        .map(|(x, residual)| ((if x == 0. { 0. } else { x }).to_bits(), residual));
                    (bits, "")
                } else {
                    (None, text.as_str())
                };
                let n = frequencies.entry(key).or_insert(0usize);
                *n += 1;
                if *n >= highest {
                    highest = *n;
                    result = Some(text);
                }
            }
            return result
                .cloned()
                .ok_or_else(|| tr("Keine Werte für den Modus.", "No values for mode.").to_owned());
        }
        Method::First | Method::Last => {
            let i = if method == Method::First {
                group.first()
            } else {
                group.last()
            };
            return Ok(i.map(|&i| t.rows[i][j].clone()).unwrap_or_default());
        }
        _ => (),
    }
    let mut numbers = Vec::new();
    let mut value = 0f64;
    let mut count = 0usize;
    let mut m2 = 0f64;
    for &i in group {
        let v = &t.rows[i][j];
        if v.trim().is_empty() {
            continue;
        }
        let num = as_number(v, &t.columns[j], i)?;
        count += 1;
        value = match method {
            Method::Median | Method::Percentile { .. } => {
                numbers.push(num);
                continue;
            }
            Method::Min if count > 1 => value.min(num),
            Method::Max if count > 1 => value.max(num),
            Method::Average | Method::StdDev => {
                let delta = num - value;
                let average = value + delta / count as f64;
                if method == Method::StdDev {
                    m2 += delta * (num - average);
                }
                average
            }
            Method::Product if count > 1 => value * num,
            _ => value + num,
        };
        if !value.is_finite() || !m2.is_finite() {
            return Err(bad());
        }
    }
    if method == Method::StdDev {
        if count < 2 {
            return Err(tr(
                "Für die Stichprobenstreuung werden zwei Zahlen benötigt.",
                "Sample deviation needs at least two numbers.",
            )
            .into());
        }
        value = (m2 / (count - 1) as f64).sqrt();
    }
    if count == 0 {
        return Ok(String::new());
    }
    if matches!(method, Method::Max | Method::Min) && value.abs() >= 9_007_199_254_740_992. {
        if let Some((lo, hi)) = int64_extrema(group.iter().map(|&i| t.rows[i][j].as_str())) {
            return Ok(if method == Method::Max { hi } else { lo }.to_string());
        }
    }
    if let Method::Percentile { p, interpolation } = method {
        numbers.sort_by(f64::total_cmp);
        value = interpolation.value(p, &numbers)?;
    }
    if method == Method::Median {
        numbers.sort_by(f64::total_cmp);
        let m = count / 2;
        value = if count % 2 == 1 {
            numbers[m]
        } else {
            numbers[m - 1] / 2. + numbers[m] / 2.
        };
    }
    if !value.is_finite() {
        return Err(bad());
    }
    Ok(decimal(value))
}
