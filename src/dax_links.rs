//! Row lineage for DAX expressions. Keep one mapping per directed path for
//! the lifetime of a visual; a refresh creates a new, empty cache.
use super::*;
pub(super) type Paths = std::cell::RefCell<HashMap<(usize, usize), Vec<usize>>>;
const MISSING: usize = usize::MAX;
pub(super) type Children = std::cell::RefCell<HashMap<(usize, usize), Adjacency>>;
pub(super) struct Adjacency {
    offsets: Vec<usize>,
    rows: Vec<usize>,
}
impl Adjacency {
    fn build(parent_count: usize, parents: &[usize]) -> Self {
        let mut offsets = vec![0usize; parent_count + 1];
        for &p in parents {
            if p != MISSING {
                offsets[p + 1] += 1;
            }
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        let mut rows = vec![0; offsets[parent_count]];
        let mut next = offsets.clone();
        for (row, &p) in parents.iter().enumerate() {
            if p != MISSING {
                rows[next[p]] = row;
                next[p] += 1;
            }
        }
        Self { offsets, rows }
    }
    fn get(&self, parent: usize) -> &[usize] {
        &self.rows[self.offsets[parent]..self.offsets[parent + 1]]
    }
}

impl<'a> Program<'a> {
    pub(super) fn table(&self) -> &'a Table {
        &self.book.tables[self.current.get()]
    }
    fn ensure_path(&self, dimension: usize, fact: usize) -> Res<()> {
        if self.paths.borrow().contains_key(&(dimension, fact)) {
            return Ok(());
        }
        let mut lineage = Vec::new();
        for link in self.book.path(dimension, fact)? {
            let from = &self.book.tables[link.from];
            let to = &self.book.tables[link.to];
            self.charge(from.rows.len() + to.rows.len())?;
            let mut keys = HashMap::with_capacity(from.rows.len());
            for (i, row) in from.rows.iter().enumerate() {
                let id = if link.from == dimension {
                    i
                } else {
                    lineage[i]
                };
                if keys.insert(row[link.key].as_str(), id).is_some() {
                    return Err(format!(
                        "{} · {}[{}]",
                        tr(
                            "Doppelter Beziehungsschlüssel",
                            "Duplicate relationship key"
                        ),
                        from.name,
                        from.columns[link.key]
                    ));
                }
            }
            lineage = to
                .rows
                .iter()
                .map(|row| {
                    keys.get(row[link.foreign].as_str())
                        .copied()
                        .unwrap_or(MISSING)
                })
                .collect();
        }
        self.paths.borrow_mut().insert((dimension, fact), lineage);
        Ok(())
    }
    /// Resolve a row context without automatically summing repeated
    /// dimension values. Unmatched foreign keys behave like BLANK().
    pub(super) fn read(&self, field: Field, row: usize) -> Res<Option<&'a str>> {
        let current = self.current.get();
        let index = if field.table == current {
            row
        } else {
            self.ensure_path(field.table, current)?;
            self.paths.borrow()[&(field.table, current)][row]
        };
        Ok((index != MISSING)
            .then(|| self.book.tables[field.table].rows[index][field.col].as_str()))
    }
    /// On projection to a lookup table, de-duplicate referenced rows.
    /// On projection to a fact table, constrain its visible rows by key.
    fn project(&self, other: usize, rows: &[usize]) -> Res<Vec<usize>> {
        let current = self.current.get();
        if self.paths.borrow().contains_key(&(other, current))
            || (!self.paths.borrow().contains_key(&(current, other))
                && self.book.can_group(other, current))
        {
            self.ensure_path(other, current)?;
            self.charge(rows.len())?;
            let cache = self.paths.borrow();
            let ids = &cache[&(other, current)];
            let mut seen = HashSet::new();
            Ok(rows
                .iter()
                .map(|&i| ids[i])
                .filter(|&i| i != MISSING && seen.insert(i))
                .collect())
        } else {
            self.ensure_path(current, other)?;
            // Index once for all RELATEDTABLE calls instead of a full scan
            // of the fact table for every row of the dimension.
            if !self.children.borrow().contains_key(&(current, other)) {
                let paths = self.paths.borrow();
                let ids = &paths[&(current, other)];
                let count = self.table().rows.len();
                self.charge(count + ids.len())?;
                self.children
                    .borrow_mut()
                    .insert((current, other), Adjacency::build(count, ids));
            }
            let children = self.children.borrow();
            let index = &children[&(current, other)];
            let scopes = self.scopes.borrow();
            let active = scopes.iter().rev().find(|(t, _)| *t == other);
            self.charge(rows.len())?;
            let mut projected = Vec::new();
            for &i in rows {
                let block = index.get(i);
                self.charge(block.len())?;
                projected.extend(block.iter().copied().filter(|&j| match active {
                    Some((_, set)) => set.contains(&j),
                    None => self.masks[other][j],
                }));
            }
            Ok(projected)
        }
    }
    pub(super) fn in_table<T>(
        &self,
        table: usize,
        rows: &[usize],
        evaluate: impl FnOnce(&[usize]) -> Res<T>,
    ) -> Res<T> {
        if table == self.current.get() {
            return evaluate(rows);
        }
        let projected = self.project(table, rows)?;
        let original = self.current.replace(table);
        // A measure on the lookup table may refer back to the fact.
        // Retain the outer group instead of counting every matching fact.
        let ascending = self.paths.borrow().contains_key(&(table, original));
        if ascending {
            self.scopes
                .borrow_mut()
                .push((original, rows.iter().copied().collect()));
        }
        let result = evaluate(&projected);
        if ascending {
            self.scopes.borrow_mut().pop();
        }
        self.current.set(original);
        result
    }
    pub(super) fn visible_rows(&self) -> Vec<usize> {
        self.masks[self.current.get()]
            .iter()
            .enumerate()
            .filter_map(|(i, b)| b.then_some(i))
            .collect()
    }
    fn matches_group(&self, i: usize, anchor: usize, release: &[Field]) -> Res<bool> {
        let c = self.chart;
        let compare = |field: Field, period: usize| -> Res<bool> {
            if release.contains(&field) {
                return Ok(true);
            }
            if field.table != self.current.get()
                && !self
                    .paths
                    .borrow()
                    .contains_key(&(field.table, self.current.get()))
                && !self.book.can_group(field.table, self.current.get())
            {
                return Ok(true);
            }
            let a = self.read(field, anchor)?;
            let b = self.read(field, i)?;
            Ok(if period == 0 {
                a == b
            } else {
                a.and_then(|s| date_label(s, period)) == b.and_then(|s| date_label(s, period))
            })
        };
        if self.level.get() > 0 {
            if let Some(col) = c.x {
                if !compare(Field::new(c.axis_table(), col), c.options.period)? {
                    return Ok(false);
                }
            }
        }
        if self.level.get() == 2 {
            if let Some(col) = c.options.detail {
                return compare(Field::new(c.table, col), 0);
            }
        }
        Ok(true)
    }
    /// A matching explicit filter replaces the same field only, while
    /// ALLSELECTED(column) removes a visual grouping but retains page filters.
    pub(super) fn widen(
        &self,
        rows: &[usize],
        cols: &[Field],
        visual_cols: &[Field],
    ) -> Res<Vec<usize>> {
        let c = self.chart;
        let released = [cols, visual_cols].concat();
        let axis = self.level.get() > 0
            && c.x
                .is_some_and(|x| released.contains(&Field::new(c.axis_table(), x)));
        let split = self.level.get() == 2
            && c.options
                .detail
                .is_some_and(|x| released.contains(&Field::new(c.table, x)));
        let page = self.page.filter(|&p| {
            self.book.pages[p]
                .filters
                .iter()
                .any(|f| cols.contains(&Field::new(f.table, f.col)))
        });
        if !axis && !split && page.is_none() {
            self.charge(rows.len())?;
            return Ok(rows.to_vec());
        }
        let table = self.current.get();
        self.charge(self.book.tables[table].rows.len())?;
        let mask;
        let enabled = if let Some(p) = page {
            let mut b = self.book.clone();
            b.pages[p]
                .filters
                .retain(|f| !cols.contains(&Field::new(f.table, f.col)));
            mask = b.masks(p).swap_remove(table);
            &mask
        } else {
            &self.masks[table]
        };
        let mut result = Vec::new();
        for (i, &visible) in enabled.iter().enumerate() {
            if !visible {
                continue;
            }
            if let Some(&anchor) = rows.first() {
                if !self.matches_group(i, anchor, &released)? {
                    continue;
                }
            }
            result.push(i);
        }
        Ok(result)
    }

    pub(super) fn rank<'b>(
        &'b self,
        a: &'b [Node],
        rows: &[usize],
        row: Option<usize>,
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        let explicit = if a.len() >= 3 {
            self.eval(&a[2], rows, row, vars)?.numeric()
        } else {
            None
        };
        let value = if let Some(v) = explicit {
            v
        } else {
            let Some(v) = self.eval(&a[1], rows, row, vars)?.numeric() else {
                return Ok(Value::Blank);
            };
            v
        };
        let asc = matches!(a.get(3),Some(Node::Text(s)) if s.eq_ignore_ascii_case("ASC"))
            || matches!(a.get(3), Some(Node::Num(1.)));
        let dense = matches!(a.get(4),Some(Node::Text(s)) if s.eq_ignore_ascii_case("DENSE"));
        let source = a[0].source().unwrap_or(self.current.get());
        self.in_table(source, rows, |r| {
            let candidates = self.materialize(&a[0], r, vars)?;
            let mut better = Vec::new();
            for record in &candidates {
                let candidate = self.row_value(&a[1], record, vars)?.numeric().unwrap_or(0.);
                if if asc {
                    candidate < value
                } else {
                    candidate > value
                } {
                    better.push(candidate);
                }
            }
            if dense {
                self.charge(
                    better
                        .len()
                        .saturating_mul(better.len().max(1).ilog2() as usize),
                )?;
                better.sort_by(f64::total_cmp);
                better.dedup();
            }
            Ok(Value::Number((better.len() + 1) as f64))
        })
    }
}
