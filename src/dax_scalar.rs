//! Scoped model lookups and report filter inspection.
use super::*;
type Index<'a> = HashMap<&'a str, Vec<usize>>;
pub(super) type Lookup<'a> = std::cell::RefCell<HashMap<(usize, usize), Index<'a>>>;
impl Program<'_> {
    fn page_fields(&self) -> Vec<Field> {
        self.page.map_or_else(Vec::new, |p| {
            self.book.pages[p]
                .filters
                .iter()
                .map(|f| Field::new(f.table, f.col))
                .collect()
        })
    }
    pub(super) fn context_fields(&self) -> Vec<Field> {
        if let Some(active) = self.scopes_fields.borrow().last() {
            return active.clone();
        }
        let mut fields = self.page_fields();
        if self.level.get() > 0 {
            if let Some(x) = self.chart.x {
                fields.push(Field::new(self.chart.axis_table(), x));
            }
        }
        if self.level.get() == 2 {
            if let Some(x) = self.chart.options.detail {
                fields.push(Field::new(self.chart.table, x));
            }
        }
        fields
    }
    pub(super) fn with_filters<T>(
        &self,
        filters: &[Node],
        evaluate: impl FnOnce() -> Res<T>,
    ) -> Res<T> {
        let mut context = self.context_fields();
        let mut direct = Vec::new();
        for filter in filters {
            if filter.relationship_filter() {
                continue;
            }
            if let Node::Call(op, a) = filter {
                if op == "TREATAS" {
                    direct.extend(a[1..].iter().filter_map(|n| n.col().ok()));
                    continue;
                }
                if op == "ALLEXCEPT" {
                    let Node::Table(owner) = a[0] else {
                        return Err(invalid());
                    };
                    context.retain(|f| {
                        !self.book.can_group(f.table, owner)
                            || a[1..]
                                .iter()
                                .any(|n| matches!(n,Node::Column(keep) if keep==f))
                    });
                    continue;
                }
                if matches!(op.as_str(), "ALL" | "REMOVEFILTERS" | "ALLSELECTED") {
                    let affected = |field: &Field| match a.first() {
                        Some(Node::Column(_)) => {
                            a.iter().any(|n| matches!(n,Node::Column(f) if field==f))
                        }
                        Some(Node::Table(t)) => field.table == *t || *t == self.current.get(),
                        _ => true,
                    };
                    context.retain(|f| !affected(f));
                    if op == "ALLSELECTED" {
                        context.extend(self.page_fields().into_iter().filter(affected));
                    }
                    continue;
                }
            }
            collect_filter_fields(filter, &mut direct);
        }
        context.extend(direct);
        self.scopes_fields.borrow_mut().push(context);
        let result = evaluate();
        self.scopes_fields.borrow_mut().pop();
        result
    }
    pub(super) fn lookup_value<'b>(
        &'b self,
        a: &'b [Node],
        rows: &[usize],
        row: Option<usize>,
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        let result = a[0].col()?;
        let source = &self.book.tables[result.table];
        let mut conditions = vec![];
        for pair in a[1..].as_chunks::<2>().0 {
            let f = pair[0].col()?;
            conditions.push((f.col, self.eval(&pair[1], rows, row, vars)?));
        }
        let first = conditions[0].0;
        let key = (result.table, first);
        if !self.lookup.borrow().contains_key(&key) {
            self.charge(source.rows.len())?;
            let mut index: Index<'_> = HashMap::new();
            for (i, r) in source.rows.iter().enumerate() {
                index.entry(&r[first]).or_default().push(i);
            }
            self.lookup.borrow_mut().insert(key, index);
        }
        let mut found = None;
        let mut ambiguous = false;
        {
            let cache = self.lookup.borrow();
            let index = &cache[&key];
            let mut inspect = |i: usize| -> Res<()> {
                self.charge(conditions.len())?;
                let record = &source.rows[i];
                if conditions.iter().all(|(col, v)| match v.text() {
                    Some(s) => record[*col] == s,
                    _ => v.compare(Value::Text(&record[*col]), "="),
                }) {
                    let text = record[result.col].as_str();
                    if found.is_some_and(|prev| prev != text) {
                        ambiguous = true;
                    }
                    found = Some(text);
                }
                Ok(())
            };
            if let Some(s) = conditions[0].1.text() {
                if let Some(ids) = index.get(s) {
                    for &i in ids {
                        inspect(i)?;
                    }
                }
            } else {
                for i in 0..source.rows.len() {
                    inspect(i)?;
                }
            }
        }
        if (ambiguous || found.is_none()) && a.len().is_multiple_of(2) {
            return self.eval(a.last().ok_or_else(invalid)?, rows, row, vars);
        }
        if ambiguous {
            return Err(tr(
                "LOOKUPVALUE ergibt mehrere unterschiedliche Werte.",
                "LOOKUPVALUE returned multiple distinct results.",
            )
            .into());
        }
        Ok(found.map_or(Value::Blank, Value::Text))
    }
    pub(super) fn scope_test(&self, op: &str, field: Field, rows: &[usize]) -> Res<bool> {
        let c = self.chart;
        let axis = self.level.get() > 0 && c.axis_table() == field.table && c.x == Some(field.col);
        let split =
            self.level.get() == 2 && c.table == field.table && c.options.detail == Some(field.col);
        if op == "ISINSCOPE" {
            return Ok(axis || split);
        }
        let context = self.context_fields();
        let direct = context.contains(&field);
        if op == "ISCROSSFILTERED" {
            return Ok(context
                .iter()
                .any(|f| self.book.can_group(f.table, field.table)));
        }
        if !direct || op == "ISFILTERED" {
            return Ok(direct);
        }
        self.charge(rows.len())?;
        let Some(&first) = rows.first() else {
            return Ok(false);
        };
        let first = self.read(field, first)?;
        for &i in &rows[1..] {
            if self.read(field, i)? != first {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
fn collect_filter_fields(node: &Node, out: &mut Vec<Field>) {
    match node {
        Node::Column(f) => out.push(*f),
        Node::Call(_, a) => {
            for child in a {
                collect_filter_fields(child, out);
            }
        }
        _ => {}
    }
}
