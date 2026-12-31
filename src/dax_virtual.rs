//! Virtual rows keep source-row lineage. This allows group expressions,
//! filter predicates and totals to reuse the ordinary measure evaluator.
use super::*;
use std::cmp::Ordering;
#[path = "dax_sets.rs"]
mod sets;

#[derive(Clone, Debug)]
pub(super) struct Record<'a> {
    rows: Vec<usize>,
    computed: Vec<Value<'a>>,
    grouped: bool,
}
pub(super) type Data<'a> = Vec<Record<'a>>;

pub(super) fn statistic<'a>(op: &str, mut values: Vec<f64>, p: f64) -> Res<Value<'a>> {
    if !(0. ..=1.).contains(&p) {
        return Err(invalid());
    }
    if values.is_empty() {
        return Ok(Value::Blank);
    }
    let n = values.len() as f64;
    if op.starts_with("VARX") || op.starts_with("STDEVX") {
        let divisor = if op.ends_with(".S") { n - 1. } else { n };
        if divisor == 0. {
            return Ok(Value::Blank);
        }
        let mut mean = 0.;
        let mut m2 = 0.;
        for (i, x) in values.into_iter().enumerate() {
            let delta = x - mean;
            mean += delta / ((i + 1) as f64);
            m2 += delta * (x - mean);
        }
        let variance = m2 / divisor;
        return Ok(Value::from_num(if op.starts_with("VARX") {
            variance
        } else {
            variance.sqrt()
        }));
    }
    values.sort_unstable_by(f64::total_cmp);
    let position = if op.ends_with(".EXC") {
        p * (n + 1.) - 1.
    } else {
        p * (n - 1.)
    };
    if position < 0. || position > n - 1. {
        return Err(invalid());
    }
    let lo = values[position.floor() as usize];
    let hi = values[position.ceil() as usize];
    Ok(Value::from_num(lo + (hi - lo) * position.fract()))
}

fn limit() -> String {
    tr(
        "Grenze für virtuelle Tabellen erreicht. Zuerst filtern oder weniger Spalten wählen.",
        "Virtual table limit reached. Filter first or use fewer columns.",
    )
    .into()
}
// Normalize once per row so the sort comparator never reparses dates,
// locale-dependent numeric cells or text during O(n log n) comparisons.
#[derive(PartialEq, PartialOrd)]
enum SortKey {
    Blank,
    Number(f64),
    Calendar(Date),
    Text(String),
}
impl SortKey {
    fn new(v: Value<'_>) -> Self {
        if v.blank() {
            return Self::Blank;
        }
        if let Some(n) = v.numeric() {
            return Self::Number(n);
        }
        if let Some(d) = v.date() {
            return Self::Calendar(d);
        }
        if let Some(t) = v.text() {
            Self::Text(t.to_lowercase())
        } else {
            Self::Blank
        }
    }
}
impl Program<'_> {
    fn allocate(&self, rows: usize, width: usize) -> Res<()> {
        let units = rows.checked_mul(width.max(1)).ok_or_else(limit)?;
        if rows > 250_000 || units > 1_000_000 {
            return Err(limit());
        }
        self.virtual_budget.set(
            self.virtual_budget
                .get()
                .checked_sub(units)
                .ok_or_else(limit)?,
        );
        self.charge(units)
    }
    fn physical<'b>(&self, rows: &[usize]) -> Res<Data<'b>> {
        self.allocate(rows.len(), 1)?;
        Ok(rows
            .iter()
            .map(|&i| Record {
                rows: vec![i],
                computed: vec![],
                grouped: false,
            })
            .collect())
    }
    fn group_records<'b>(&'b self, rows: &[usize], columns: &[Node]) -> Res<Data<'b>> {
        self.allocate(rows.len(), columns.len())?;
        let keys: Vec<_> = columns.iter().map(Node::col).collect::<Res<_>>()?;
        let mut records: Data<'b> = vec![];
        let mut index = HashMap::new();
        for &i in rows {
            let key: Vec<_> = keys.iter().map(|&f| self.read(f, i)).collect::<Res<_>>()?;
            let entry = index.entry(key).or_insert_with(|| {
                records.push(Record {
                    rows: vec![],
                    computed: vec![],
                    grouped: true,
                });
                records.len() - 1
            });
            records[*entry].rows.push(i);
        }
        Ok(records)
    }
    pub(super) fn row_value<'b>(
        &'b self,
        expr: &'b Node,
        record: &Record<'b>,
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        let mark = vars.len();
        vars.extend_from_slice(&record.computed);
        let row = if record.grouped {
            None
        } else {
            record.rows.first().copied()
        };
        let result = self.eval(expr, &record.rows, row, vars);
        vars.truncate(mark);
        result
    }
    pub(super) fn ordered<'b>(
        &'b self,
        data: Data<'b>,
        order: &'b [Node],
        limit: usize,
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Data<'b>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let clauses: Vec<_> = order
            .chunks(2)
            .map(|pair| {
                let asc = match pair.get(1) {
                    Some(Node::Text(text)) => text.eq_ignore_ascii_case("ASC"),
                    Some(Node::Num(1.)) => true,
                    _ => false,
                };
                (&pair[0], asc)
            })
            .collect();
        self.allocate(data.len(), clauses.len())?;
        self.charge(
            data.len()
                .saturating_mul(data.len().max(1).ilog2() as usize),
        )?;
        let mut ranked = Vec::with_capacity(data.len());
        for record in data {
            let keys: Vec<_> = clauses
                .iter()
                .map(|(key, _)| {
                    let value = self.row_value(key, &record, vars)?;
                    if let Some(text) = value.text() {
                        self.charge(text.len())?;
                    }
                    Ok(SortKey::new(value))
                })
                .collect::<Res<_>>()?;
            ranked.push((record, keys));
        }
        let cmp = |left: &[SortKey], right: &[SortKey]| {
            for (i, (_, asc)) in clauses.iter().enumerate() {
                let c = left[i].partial_cmp(&right[i]).unwrap_or(Ordering::Equal);
                if c != Ordering::Equal {
                    return if *asc { c } else { c.reverse() };
                }
            }
            Ordering::Equal
        };
        ranked.sort_by(|x, y| cmp(&x.1, &y.1));
        let mut take = limit.min(ranked.len());
        while take < ranked.len() && cmp(&ranked[take - 1].1, &ranked[take].1) == Ordering::Equal {
            take += 1;
        }
        Ok(ranked
            .into_iter()
            .take(take)
            .map(|(record, _)| record)
            .collect())
    }
    pub(super) fn materialize<'b>(
        &'b self,
        node: &'b Node,
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Data<'b>> {
        self.charge(1)?;
        let (op, a) = match node {
            Node::Table(_) => return self.physical(rows),
            Node::TableVar(i, _) => {
                let Some(Value::Data(owner, data)) = vars.get(*i) else {
                    return Err(invalid());
                };
                if *owner != self.current.get() {
                    return Err(tr(
                        "Tabellenvariable aus einem anderen Kontext.",
                        "Table variable belongs to another table context.",
                    )
                    .into());
                }
                self.allocate(data.len(), data.first().map_or(1, |r| 1 + r.computed.len()))?;
                self.charge(data.iter().map(|r| r.rows.len()).sum())?;
                return Ok((**data).clone());
            }
            Node::Call(op, a) => (op.as_str(), a),
            _ => return Err(invalid()),
        };
        match op {
            name if Node::is_window(name) => {
                let Some(set) = self.selection(std::slice::from_ref(node), rows, vars, None)?
                else {
                    return Ok(vec![]);
                };
                self.group_records(&set, &a[..1])
            }
            "{}" | "ROW" | "CALENDAR" | "GENERATESERIES" | "CROSSJOIN" => {
                self.construct(op, a, rows, vars)
            }
            "RELATEDTABLE" => self.physical(rows),
            "DISTINCT" if !matches!(a.first(), Some(Node::Column(_))) => {
                self.combine(op, a, rows, vars)
            }
            "UNION" | "EXCEPT" | "INTERSECT" => self.combine(op, a, rows, vars),
            "VALUES" | "DISTINCT" => self.group_records(rows, a),
            "ALL" | "ALLSELECTED" => {
                let selected = op == "ALLSELECTED";
                if let Node::Column(_) = a[0] {
                    let release = a.iter().map(Node::col).collect::<Res<Vec<_>>>()?;
                    let chosen = if selected {
                        self.widen(rows, &[], &release)?
                    } else {
                        self.widen(rows, &release, &[])?
                    };
                    self.group_records(&chosen, a)
                } else {
                    self.charge(self.table().rows.len())?;
                    let set: Vec<_> = if selected {
                        self.visible_rows()
                    } else {
                        (0..self.table().rows.len()).collect()
                    };
                    self.physical(&set)
                }
            }
            "CALCULATETABLE" => {
                if let Some((book, masks, page)) = self.relation_context(&a[1..], rows)? {
                    let scope = self.fork(&book, &masks, page);
                    let mut vars = vars.clone();
                    return scope
                        .materialize(node, &scope.visible_rows(), &mut vars)?
                        .into_iter()
                        .map(|r| {
                            Ok(Record {
                                rows: r.rows,
                                grouped: r.grouped,
                                computed: r
                                    .computed
                                    .into_iter()
                                    .map(Value::detached)
                                    .collect::<Res<_>>()?,
                            })
                        })
                        .collect();
                }
                let Some(chosen) = self.selection(&a[1..], rows, vars, None)? else {
                    return Ok(vec![]);
                };
                self.with_filters(&a[1..], || self.materialize(&a[0], &chosen, vars))
            }
            "FILTER" => {
                let data = self.materialize(&a[0], rows, vars)?;
                let mut out = Vec::new();
                for record in data {
                    if self.row_value(&a[1], &record, vars)?.truth() {
                        out.push(record);
                    }
                }
                Ok(out)
            }
            "TOPN" => {
                let n = self
                    .eval(&a[0], rows, None, vars)?
                    .numeric()
                    .ok_or_else(invalid)?;
                if n.fract() != 0. {
                    return Err(invalid());
                }
                if n <= 0. {
                    return Ok(vec![]);
                }
                let data = self.materialize(&a[1], rows, vars)?;
                self.ordered(data, &a[2..], n as usize, vars)
            }
            "ADDCOLUMNS" | "SELECTCOLUMNS" | "SUMMARIZE" | "SUMMARIZECOLUMNS" => {
                let ext = node.extension_start();
                let mut data = match op {
                    "SUMMARIZECOLUMNS" => self.group_records(rows, &a[..ext])?,
                    "SUMMARIZE" => {
                        if matches!(a[0], Node::Table(_)) {
                            self.group_records(rows, &a[1..ext])?
                        } else {
                            let source = self.materialize(&a[0], rows, vars)?;
                            let subset: Vec<_> = source.into_iter().flat_map(|r| r.rows).collect();
                            self.group_records(&subset, &a[1..ext])?
                        }
                    }
                    _ => self.materialize(&a[0], rows, vars)?,
                };
                if ext < a.len() {
                    self.allocate(data.len(), (a.len() - ext) / 2)?;
                    for record in &mut data {
                        let mut added = Vec::new();
                        for pair in a[ext..].as_chunks::<2>().0 {
                            added.push(self.row_value(&pair[1], record, vars)?);
                        }
                        if op == "SELECTCOLUMNS" {
                            record.computed = added;
                        } else {
                            record.computed.extend(added);
                        }
                    }
                    if op == "SUMMARIZECOLUMNS" {
                        data.retain(|record| record.computed.iter().any(|v| !v.blank()));
                    }
                }
                Ok(data)
            }
            _ => Err(invalid()),
        }
    }
    pub(super) fn nonblank<'b>(
        &'b self,
        op: &str,
        a: &'b [Node],
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        let data = self.group_records(rows, &a[..1])?;
        // ordered defaults to descending order.
        let mut ordered = self.ordered(data, &a[..1], usize::MAX, vars)?;
        if op.starts_with("FIRST") {
            ordered.reverse();
        }
        for record in ordered {
            let key = self.row_value(&a[0], &record, vars)?;
            if key.blank() {
                continue;
            }
            let value = self.row_value(&a[1], &record, vars)?;
            if !value.blank() {
                return Ok(if op.ends_with("VALUE") { value } else { key });
            }
        }
        Ok(Value::Blank)
    }
    pub(super) fn virtual_filter<'b>(
        &'b self,
        node: &'b Node,
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
    ) -> Res<HashSet<usize>> {
        let origin = self.current.get();
        let source = node.source().unwrap_or(origin);
        self.in_table(source, rows, |r| {
            let records = self.materialize(node, r, vars)?;
            if records.iter().any(|r| r.rows.is_empty()) {
                return Err(tr(
                    "Tabellen ohne gemeinsame Herkunft als Filter mit TREATAS zuordnen.",
                    "Use TREATAS to filter with a table without shared row lineage.",
                )
                .into());
            }
            let selected: Vec<_> = records.into_iter().flat_map(|r| r.rows).collect();
            self.in_table(origin, &selected, |ids| Ok(ids.iter().copied().collect()))
        })
    }
    pub(super) fn iterate_virtual<'b>(
        &'b self,
        op: &str,
        a: &'b [Node],
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        let source = a[0].source().unwrap_or(self.current.get());
        let p = if a.len() == 3 {
            self.eval(&a[2], rows, None, vars)?
                .numeric()
                .ok_or_else(invalid)?
        } else {
            0.5
        };
        self.in_table(source, rows, |r| {
            let data = self.materialize(&a[0], r, vars)?;
            if op == "COUNTROWS" {
                return Ok(Value::Number(data.len() as f64));
            }
            if matches!(
                op,
                "MEDIANX"
                    | "VARX.S"
                    | "VARX.P"
                    | "STDEVX.P"
                    | "STDEVX.S"
                    | "PERCENTILEX.INC"
                    | "PERCENTILEX.EXC"
            ) {
                let mut values = Vec::new();
                for record in &data {
                    if let Some(x) = self.row_value(&a[1], record, vars)?.numeric() {
                        values.push(x);
                    }
                }
                return statistic(op, values, p);
            }
            let mut n = 0;
            let mut sum = 0_f64;
            for record in &data {
                let value = self.row_value(&a[1], record, vars)?;
                if op == "COUNTX" {
                    n += usize::from(!value.blank());
                } else if let Some(number) = value.numeric() {
                    sum = match op {
                        "GEOMEANX" if number <= 0. => return Err(invalid()),
                        "GEOMEANX" => sum + number.ln(),
                        "PRODUCTX" if n > 0 => sum * number,
                        "MINX" if n > 0 => sum.min(number),
                        "MAXX" if n > 0 => sum.max(number),
                        _ => sum + number,
                    };
                    n += 1;
                }
            }
            Ok(if op == "COUNTX" {
                Value::Number(n as f64)
            } else if n == 0 {
                Value::Blank
            } else if op == "GEOMEANX" {
                Value::from_num((sum / n as f64).exp())
            } else if op == "AVERAGEX" {
                Value::from_num(sum / n as f64)
            } else {
                Value::from_num(sum)
            })
        })
    }
}

impl Book {
    /// Materialise an explicit local DAX table expression, independent of
    /// page filters. Only the displayed cells are copied into the new table.
    pub fn dax_table(&self, owner: usize, name: &str, text: &str) -> Res<Table> {
        let name = name.trim();
        if owner >= self.tables.len() || name.is_empty() || name.len() > 128 {
            return Err(invalid());
        }
        let mut parser = Compiler {
            book: self,
            table: owner,
            stack: vec![],
            fuel: 1536,
        };
        let node = parser.parse(text, 0)?;
        node.table_check(0)?;
        let shape = node.shape().ok_or_else(invalid)?;
        let source = shape.origin.unwrap_or(owner);
        node.bind(self, source)?;
        let mut c = Chart::new(Kind::Card, source, Some(&self.tables[source]), 0);
        c.options.measure = "1".into();
        let masks: Vec<_> = self
            .tables
            .iter()
            .map(|t| vec![true; t.rows.len()])
            .collect();
        let program = Program::new(self, &c, &masks, None)?;
        let keys = shape.keys.unwrap_or_else(|| {
            (0..self.tables[source].columns.len())
                .map(|i| Field::new(source, i))
                .collect()
        });
        let columns: Vec<_> = keys
            .iter()
            .map(|f| self.tables[f.table].columns[f.col].to_owned())
            .chain(shape.names)
            .collect();
        if columns.is_empty()
            || columns.len() > 512
            || columns.iter().any(|s| s.trim().is_empty())
            || columns
                .iter()
                .map(|s| s.to_lowercase())
                .collect::<HashSet<_>>()
                .len()
                != columns.len()
        {
            return Err(tr(
                "Bitte eindeutige Spaltennamen angeben.",
                "Use distinct column names.",
            )
            .into());
        }
        let data = program.materialize(&node, &program.visible_rows(), &mut vec![])?;
        if data.len().saturating_mul(columns.len()) > 1_000_000 {
            return Err(limit());
        }
        let mut rows = Vec::with_capacity(data.len());
        let mut bytes = 0usize;
        for record in data {
            let mut cells = Vec::with_capacity(columns.len());
            for &key in &keys {
                let row = *record.rows.first().ok_or_else(invalid)?;
                let text = program.read(key, row)?.unwrap_or_default();
                if text.len() > 128 << 20 {
                    return Err(limit());
                }
                cells.push(text.to_string());
            }
            for v in record.computed {
                cells.push(match v {
                    Value::Day(Date(y, m, d)) => format!("{y:04}-{m:02}-{d:02}"),
                    Value::Number(x) => x.to_string(),
                    Value::Blank => String::new(),
                    Value::Text(x) => x.into(),
                    Value::Owned(x) => x.to_string(),
                    Value::Data(..) => return Err(invalid()),
                });
            }
            bytes = bytes.saturating_add(cells.iter().map(String::len).sum::<usize>());
            if bytes > 128 << 20 || cells.len() != columns.len() {
                return Err(limit());
            }
            rows.push(cells);
        }
        Ok(Table {
            name: name.to_owned(),
            columns,
            rows,
        })
    }
}
