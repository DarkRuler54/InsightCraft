//! Ordered virtual table operations. EXCEPT and INTERSECT keep duplicates
//! from the first input, including that input's original row lineage.
use super::*;

#[derive(Hash, Eq, PartialEq)]
enum CellKey {
    Empty,
    Text(String),
    Date(i32),
    Number(u64),
}
impl Program<'_> {
    fn keys(&self, shape: &Shape) -> Vec<Field> {
        shape.keys.clone().unwrap_or_else(|| {
            (0..self.table().columns.len())
                .map(|i| Field::new(self.current.get(), i))
                .collect()
        })
    }
    fn key(&self, value: &Value<'_>) -> Res<CellKey> {
        if value.blank() {
            return Ok(CellKey::Empty);
        }
        if let Some(t) = value.text() {
            self.charge(t.len())?;
            // Imported cells have no persisted DAX type. Preserve identifier
            // spelling ("007" must not join to 7), but match canonical
            // number/date cells with generated scalar values.
            if let Some(n) = number(t).filter(|n| n.to_string() == t) {
                return Ok(CellKey::Number(if n == 0. { 0 } else { n.to_bits() }));
            }
            if t.len() == 10 && t.as_bytes().get(4) == Some(&b'-') {
                if let Some(d) = Date::parse(t) {
                    return Ok(CellKey::Date(d.index("DAY")));
                }
            }
            return Ok(CellKey::Text(t.to_lowercase()));
        }
        match value {
            Value::Day(d) => Ok(CellKey::Date(d.index("DAY"))),
            Value::Number(n) => Ok(CellKey::Number(if *n == 0. { 0 } else { n.to_bits() })),
            _ => Err(invalid()),
        }
    }
    fn record_key(&self, record: &Record<'_>, keys: &[Field]) -> Res<Vec<CellKey>> {
        let mut out = Vec::with_capacity(keys.len() + record.computed.len());
        for &field in keys {
            let first = *record.rows.first().ok_or_else(invalid)?;
            let raw = self.read(field, first)?;
            out.push(self.key(&raw.map_or(Value::Blank, Value::Text))?);
        }
        for item in &record.computed {
            out.push(self.key(item)?);
        }
        Ok(out)
    }
    // A disconnected slicer must see its own permitted rows and must not
    // gain the fact table's row numbers. Always restore the context on error.
    pub(in crate::model::dax::eval) fn own_rows<T>(
        &self,
        node: &Node,
        rows: &[usize],
        evaluate: impl FnOnce(&[usize]) -> Res<T>,
    ) -> Res<T> {
        let current = self.current.get();
        let other = node.independent_origin(current)?;
        if other == current {
            return evaluate(rows);
        }
        self.charge(self.book.tables[other].rows.len())?;
        self.current.set(other);
        let result = evaluate(&self.visible_rows());
        self.current.set(current);
        result
    }
    fn index<'b>(
        &'b self,
        node: &'b Node,
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
        width: usize,
    ) -> Res<HashSet<Vec<CellKey>>> {
        self.own_rows(node, rows, |selected| {
            let shape = node.shape().ok_or_else(invalid)?;
            let keys = self.keys(&shape);
            if keys.len() + shape.names.len() != width {
                return Err(invalid());
            }
            let data = self.materialize(node, selected, vars)?;
            self.allocate(data.len(), width)?;
            data.iter()
                .map(|record| self.record_key(record, &keys))
                .collect()
        })
    }
    pub(super) fn combine<'b>(
        &'b self,
        op: &str,
        a: &'b [Node],
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Data<'b>> {
        let mut data = self.materialize(&a[0], rows, vars)?;
        let first = a[0].shape().ok_or_else(invalid)?;
        let keys = self.keys(&first);
        let width = keys.len() + first.names.len();
        if op == "UNION" {
            for node in &a[1..] {
                let detached = node.independent_origin(self.current.get())? != self.current.get();
                // Only named projections can be combined across sources;
                // there is no shared lineage for a physical model filter.
                if detached && !keys.is_empty() {
                    return Err(invalid());
                }
                let mut next = self.own_rows(node, rows, |r| self.materialize(node, r, vars))?;
                if data.len().saturating_add(next.len()) > 250_000 {
                    return Err(limit());
                }
                if detached {
                    for row in &mut next {
                        row.rows.clear();
                    }
                }
                data.extend(next);
            }
            return Ok(data);
        }
        self.allocate(data.len(), width)?;
        let mut set = if op == "DISTINCT" {
            HashSet::new()
        } else {
            self.index(&a[1], rows, vars, width)?
        };
        let mut out = Vec::new();
        for row in data {
            let key = self.record_key(&row, &keys)?;
            if if op == "DISTINCT" {
                set.insert(key)
            } else {
                set.contains(&key) == (op == "INTERSECT")
            } {
                out.push(row);
            }
        }
        Ok(out)
    }
    pub(in crate::model::dax::eval) fn contains_fields<'b>(
        &'b self,
        a: &'b [Node],
        rows: &[usize],
        row: Option<usize>,
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        let mut pairs = Vec::new();
        for pair in a[1..].as_chunks::<2>().0 {
            pairs.push((pair[0].col()?, self.eval(&pair[1], rows, row, vars)?));
        }
        let source = a[0].source().unwrap_or(self.current.get());
        self.in_table(source, rows, |selected| {
            let data = self.materialize(&a[0], selected, vars)?;
            self.charge(data.len().saturating_mul(pairs.len()))?;
            'record: for item in data {
                let row = *item.rows.first().ok_or_else(invalid)?;
                for (field, wanted) in &pairs {
                    let value = self.read(*field, row)?.map_or(Value::Blank, Value::Text);
                    if !wanted.compare(value, "==") {
                        continue 'record;
                    }
                }
                return Ok(Value::from_bool(true));
            }
            Ok(Value::from_bool(false))
        })
    }
    pub(in crate::model::dax::eval) fn contains_row<'b>(
        &'b self,
        a: &'b [Node],
        rows: &[usize],
        row: Option<usize>,
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        let shape = a[0].shape().ok_or_else(invalid)?;
        let args = a[1..]
            .iter()
            .map(|node| self.eval(node, rows, row, vars))
            .collect::<Res<Vec<_>>>()?;
        let source = a[0].source().unwrap_or(self.current.get());
        self.in_table(source, rows, |selected| {
            let keys = self.keys(&shape);
            if keys.len() + shape.names.len() != args.len() {
                return Err(invalid());
            }
            let data = self.materialize(&a[0], selected, vars)?;
            self.charge(data.len().saturating_mul(args.len()))?;
            'record: for item in data {
                for (i, &f) in keys.iter().enumerate() {
                    let raw = self.read(f, *item.rows.first().ok_or_else(invalid)?)?;
                    if !args[i].compare(raw.map_or(Value::Blank, Value::Text), "==") {
                        continue 'record;
                    }
                }
                if item
                    .computed
                    .iter()
                    .zip(&args[keys.len()..])
                    .all(|(v, k)| v.compare(k.clone(), "=="))
                {
                    return Ok(Value::from_bool(true));
                }
            }
            Ok(Value::from_bool(false))
        })
    }
    pub(in crate::model::dax::eval) fn holidays<'b>(
        &'b self,
        node: &'b Node,
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
    ) -> Res<HashSet<i32>> {
        self.own_rows(node, rows, |r| {
            let shape = node.shape().ok_or_else(invalid)?;
            let keys = self.keys(&shape);
            if keys.len() + shape.names.len() != 1 {
                return Err(invalid());
            }
            let mut days = HashSet::new();
            for record in self.materialize(node, r, vars)? {
                let v = if let Some(&key) = keys.first() {
                    self.read(key, *record.rows.first().ok_or_else(invalid)?)?
                        .map_or(Value::Blank, Value::Text)
                } else {
                    record.computed.into_iter().next().ok_or_else(invalid)?
                };
                if !v.blank() {
                    days.insert(v.date().ok_or_else(invalid)?.index("DAY"));
                }
            }
            Ok(days)
        })
    }
    pub(in crate::model::dax::eval) fn apply_treatas<'b>(
        &'b self,
        a: &'b [Node],
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
        chosen: Vec<usize>,
    ) -> Res<Vec<usize>> {
        let keys = a[1..].iter().map(Node::col).collect::<Res<Vec<_>>>()?;
        let set = self.index(&a[0], rows, vars, keys.len())?;
        self.charge(chosen.len().saturating_mul(keys.len()))?;
        let mut result = Vec::new();
        for i in chosen {
            let tuple = keys
                .iter()
                .map(|&f| self.key(&self.read(f, i)?.map_or(Value::Blank, Value::Text)))
                .collect::<Res<Vec<_>>>()?;
            if set.contains(&tuple) {
                result.push(i);
            }
        }
        Ok(result)
    }
}

impl Program<'_> {
    pub(super) fn construct<'b>(
        &'b self,
        op: &str,
        a: &'b [Node],
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Data<'b>> {
        let record = |computed| Record {
            rows: vec![],
            computed,
            grouped: true,
        };
        match op {
            "{}" => {
                self.allocate(a.len(), 1)?;
                a.iter()
                    .map(|n| Ok(record(vec![self.eval(n, rows, None, vars)?])))
                    .collect()
            }
            "ROW" => {
                self.allocate(1, a.len() / 2)?;
                let cells = a
                    .iter()
                    .skip(1)
                    .step_by(2)
                    .map(|n| self.eval(n, rows, None, vars))
                    .collect::<Res<_>>()?;
                Ok(vec![record(cells)])
            }
            "CALENDAR" => {
                let mut day = self
                    .eval(&a[0], rows, None, vars)?
                    .date()
                    .ok_or_else(invalid)?;
                let end = self
                    .eval(&a[1], rows, None, vars)?
                    .date()
                    .ok_or_else(invalid)?;
                if end < day {
                    return Err(invalid());
                }
                let count = (end.index("DAY") - day.index("DAY") + 1) as usize;
                self.allocate(count, 1)?;
                let mut data = Vec::with_capacity(count);
                for _ in 0..count {
                    data.push(record(vec![Value::Day(day)]));
                    day = day.shift_day(1);
                }
                Ok(data)
            }
            "GENERATESERIES" => {
                let mut args = [0., 0., 1.];
                for (i, n) in a.iter().enumerate() {
                    args[i] = self
                        .eval(n, rows, None, vars)?
                        .numeric()
                        .ok_or_else(invalid)?;
                }
                let [lo, hi, step] = args;
                if step <= 0. {
                    return Err(invalid());
                }
                if lo > hi {
                    return Ok(vec![]);
                }
                let intervals = (hi - lo) / step;
                if !intervals.is_finite() || intervals >= 250_000. {
                    return Err(limit());
                }
                let count = (intervals + intervals * f64::EPSILON * 2.).floor() as usize + 1;
                self.allocate(count, 1)?;
                let mut data = Vec::with_capacity(count);
                for i in 0..count {
                    let value = step.mul_add(i as f64, lo);
                    if !value.is_finite() || (i > 0 && value <= step.mul_add((i - 1) as f64, lo)) {
                        return Err(invalid());
                    }
                    data.push(record(vec![Value::Number(value.min(hi))]));
                }
                Ok(data)
            }
            "CROSSJOIN" => {
                let mut out = vec![record(Vec::new())];
                let mut width = 0;
                for child in a {
                    let next = self.own_rows(child, rows, |r| self.materialize(child, r, vars))?;
                    if next.is_empty() {
                        return Ok(vec![]);
                    }
                    width += next[0].computed.len();
                    let len = out.len().checked_mul(next.len()).ok_or_else(limit)?;
                    self.allocate(len, width)?;
                    let mut joined = Vec::with_capacity(len);
                    for l in &out {
                        for r in &next {
                            joined.push(record(
                                l.computed.iter().chain(&r.computed).cloned().collect(),
                            ));
                        }
                    }
                    out = joined;
                }
                Ok(out)
            }
            _ => Err(invalid()),
        }
    }
}
