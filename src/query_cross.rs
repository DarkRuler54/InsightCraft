//! Derived tables use visible report tables as inputs. Persist only names and
//! recipe, then rebuild in dependency order on a temporary book before commit.
use super::*;
use etl::{indices, width, Method, Transform};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy)]
pub(super) struct Scope<'a> {
    pub tables: &'a [Arc<Table>],
    pub schema: bool,
    pub locals: Option<&'a HashMap<String, (Arc<Table>, Formulas)>>,
}
impl<'a> Scope<'a> {
    pub fn live(tables: &'a [Arc<Table>]) -> Self {
        Self {
            tables,
            schema: false,
            locals: None,
        }
    }
    pub fn locate(self, name: &str) -> Res<usize> {
        let mut matches = self
            .tables
            .iter()
            .enumerate()
            .filter(|(_, table)| table.name == name);
        let item = matches.next().ok_or_else(|| {
            format!(
                "{} · {name}",
                tr("Lokale Tabelle fehlt", "Local table missing")
            )
        })?;
        if matches.next().is_some() {
            return Err(format!(
                "{} · {name}",
                tr("Mehrdeutige Tabelle", "Ambiguous table")
            ));
        }
        Ok(item.0)
    }
    pub fn get(self, name: &str) -> Res<&'a Arc<Table>> {
        if let Some((table, _)) = self.locals.and_then(|m| m.get(name)) {
            return Ok(table);
        }
        Ok(&self.tables[self.locate(name)?])
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Relate {
    Append {
        table: String,
    },
    Join {
        left: Vec<String>,
        table: String,
        right: Vec<String>,
        kind: JoinKind,
        expand: Option<Expansion>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fuzzy: Option<u8>,
    },
    Unpivot {
        fields: Vec<String>,
        other: bool,
        attribute: String,
        value: String,
    },
    Pivot {
        headers: Vec<String>,
        attribute: String,
        value: String,
        method: Option<Method>,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Expansion {
    pub nested: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub summaries: Vec<etl::Aggregate>,
    pub fields: Vec<String>,
    pub names: Vec<String>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum JoinKind {
    Inner,
    LeftOuter,
    RightOuter,
    FullOuter,
    LeftAnti,
    LeftSemi,
    RightSemi,
    RightAnti,
}

pub(super) fn operation_source(step: &Step) -> Option<&str> {
    match step {
        Step::Transform(Transform::Relate(
            Relate::Join { table, .. } | Relate::Append { table },
        )) => Some(table),
        _ => None,
    }
}
pub(super) fn sources(step: &Step) -> Vec<&str> {
    if let Step::Transform(Transform::Let(p)) = step {
        return p.references();
    }
    operation_source(step).into_iter().collect()
}
impl Query {
    fn refs(&self) -> impl Iterator<Item = &str> {
        self.input
            .as_deref()
            .into_iter()
            .chain(self.steps.iter().flat_map(sources))
    }
}
pub fn derived(book: &Book, index: usize) -> bool {
    book.queries.get(index).is_some_and(|q| q.input.is_some())
}
pub fn rename_table(book: &mut Book, old: &str, new: &str) {
    for q in &mut book.queries {
        if q.input.as_deref() == Some(old) {
            q.input = Some(new.to_owned());
            if let Some(Generated::Dax { formula }) = &mut q.generated {
                Book::rename_calculated_source(formula, old, new);
            }
        }
        for step in &mut q.steps {
            if let Step::Transform(Transform::Let(p)) = step {
                p.rename(old, new);
            }
            if let Step::Transform(Transform::Relate(
                Relate::Join { table, .. } | Relate::Append { table },
            )) = step
            {
                if table == old {
                    *table = new.to_owned();
                }
            }
        }
    }
}
pub fn can_delete(book: &Book, index: usize) -> Res<()> {
    if let Some(t) = book.tables.get(index) {
        if let Some((_, child)) = book
            .queries
            .iter()
            .zip(&book.tables)
            .find(|(q, _)| q.refs().any(|name| name == t.name))
        {
            return Err(if locale::english() {
                format!(
                    "Table “{}” still uses “{}”. Detach the query or delete its result first.",
                    child.name, t.name
                )
            } else {
                format!("Tabelle „{}“ verwendet noch „{}“. Zuerst die Abfrage lösen oder ihr Ergebnis löschen.",child.name,t.name)
            });
        }
    }
    Ok(())
}
struct Plan {
    order: Vec<usize>,
    children: Vec<Vec<usize>>,
}
fn plan(book: &Book) -> Res<Plan> {
    let scope = Scope::live(&book.tables);
    let mut children = vec![Vec::new(); book.tables.len()];
    let mut counts = vec![0; book.tables.len()];
    for (i, q) in book.queries.iter().enumerate() {
        if i >= counts.len() || q.steps.len() > MAX_STEPS {
            return Err(tr("Ungültige Abfrage.", "Invalid query.").into());
        }
        if q.input.is_none()
            && (q.generated.is_some() || q.steps.iter().any(|op| !sources(op).is_empty()))
        {
            return Err(tr("Lokale Eingabetabelle fehlt.", "Missing local input table.").into());
        }
        if let Some(input) = q.input.as_ref() {
            let src = scope.get(input)?;
            match &q.generated {
                None => {
                    indices(src, &q.columns)?;
                }
                Some(Generated::Calendar { field, first_month }) => {
                    index(src, field)?;
                    if !(1..=12).contains(first_month) || q.columns.len() != 11 {
                        return Err(limit());
                    }
                }
                Some(Generated::Dax { formula }) => {
                    if formula.trim().is_empty() || formula.len() > 4096 {
                        return Err(limit());
                    }
                }
            }
            if q.columns.is_empty() || q.columns.len() > 1024 {
                return Err(tr("Ungültige Eingabespalten.", "Invalid input columns.").into());
            }
        }
        let mut unique = HashSet::new();
        for name in q.refs() {
            if unique.insert(name) {
                let parent = scope.locate(name)?;
                children[parent].push(i);
                counts[i] += 1;
            }
        }
    }
    let mut ready: VecDeque<_> = (0..counts.len()).filter(|&i| counts[i] == 0).collect();
    let mut order = Vec::new();
    while let Some(i) = ready.pop_front() {
        order.push(i);
        for &j in &children[i] {
            counts[j] -= 1;
            if counts[j] == 0 {
                ready.push_back(j);
            }
        }
    }
    if order.len() != counts.len() {
        return Err(tr(
            "Zirkelbezug zwischen Abfragen. Bitte andere Eingabetabellen wählen.",
            "Circular query dependency. Choose different input tables.",
        )
        .into());
    }
    Ok(Plan { order, children })
}
pub(super) fn validate_dependencies(book: &Book) -> Res<()> {
    plan(book).map(|_| ())
}

pub(super) fn source(book: &Book, q: &Query) -> Res<Arc<Table>> {
    if let Some(name) = &q.input {
        let mut src = Scope::live(&book.tables).get(name)?.clone();
        if let Some(generated) = &q.generated {
            let mut data = generated.evaluate(&src, &src.name)?;
            if matches!(generated, Generated::Calendar { .. })
                && data.columns.len() == q.columns.len()
            {
                // Keep the original localized identifiers across UI language changes.
                data.columns.clone_from(&q.columns);
            }
            if data.columns != q.columns {
                return Err(tr(
                    "Die berechneten Spalten haben sich geändert.",
                    "Calculated columns changed.",
                )
                .into());
            }
            return Ok(Arc::new(data));
        }
        if src.columns != q.columns {
            reorder_source(Arc::make_mut(&mut src), &q.columns, true)?;
        }
        Ok(src)
    } else {
        q.source.clone().ok_or_else(|| reload_message().into())
    }
}
pub fn cascade(book: &mut Book, changed: &[usize]) -> Res<()> {
    let Plan { order, children } = plan(book)?;
    let mut update = vec![false; book.tables.len()];
    for &i in changed {
        for &j in &children[i] {
            update[j] = true;
        }
    }
    for i in order {
        if !update[i] {
            continue;
        }
        let q = &book.queries[i];
        let base = source(book, q)?;
        let mut data = (*base).clone();
        data.name.clone_from(&book.tables[i].name);
        q.run(&mut data, Scope::live(&book.tables))
            .map_err(|e| format!("{} · {e}", data.name))?;
        if data.columns != book.tables[i].columns {
            return Err(format!(
                "{} · {}",
                data.name,
                tr(
                    "Ergebnisspalten geändert. Abfrage zuerst anpassen.",
                    "Output columns changed. Adjust the query first."
                )
            ));
        }
        book.queries[i].source = Some(base);
        book.tables[i] = Arc::new(data);
        for &j in &children[i] {
            update[j] = true;
        }
    }
    Ok(())
}
pub fn refresh_many(book: &mut Book, updates: Vec<(usize, Table)>) -> Res<()> {
    let mut next = book.clone();
    let mut changed = Vec::new();
    for (i, data) in updates {
        if derived(&next, i) {
            return Err(tr(
                "Bitte die Eingabetabellen dieser Abfrage aktualisieren.",
                "Refresh this query’s input tables instead.",
            )
            .into());
        }
        refresh_one(&mut next, i, data)?;
        changed.push(i);
    }
    cascade(&mut next, &changed)?;
    next.validate_measures()?;
    *book = next;
    Ok(())
}

fn limit() -> String {
    tr(
        "Das Ergebnis überschreitet 250.000 Zeilen, vier Millionen Zellen oder 128 MiB Zelltext.",
        "The result exceeds 250,000 rows, four million cells or 128 MiB of cell text.",
    )
    .into()
}
pub(super) struct Output {
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    used: usize,
}
impl Output {
    pub(super) fn new(columns: Vec<String>) -> Res<Self> {
        width(&columns, 0)?;
        Ok(Self {
            columns,
            rows: Vec::new(),
            used: 0,
        })
    }
    pub(super) fn push(&mut self, row: Vec<String>) -> Res<()> {
        self.used = self
            .used
            .saturating_add(row.iter().map(String::len).sum::<usize>());
        if row.len() != self.columns.len()
            || self.rows.len() >= 250_000
            || row.len().saturating_mul(self.rows.len() + 1) > 4_000_000
            || self.used > MAX_EXTRA
        {
            return Err(limit());
        }
        self.rows.push(row);
        Ok(())
    }
    pub(super) fn finish(self, t: &mut Table) {
        t.columns = self.columns;
        t.rows = self.rows;
    }
}
#[path = "query_fuzzy.rs"]
mod fuzzy;
impl Relate {
    pub fn title(&self) -> String {
        match self {
            Self::Append { table } => format!("{} · {table}", tr("Zeilen anfügen", "Append rows")),
            Self::Join {
                table,
                expand: Some(ex),
                ..
            } if !ex.summaries.is_empty() => {
                format!(
                    "{} · {table}",
                    tr("Treffer zusammenfassen", "Aggregate matches")
                )
            }
            Self::Join {
                table,
                fuzzy: Some(percent),
                ..
            } => format!(
                "{} · {table} · {percent} %",
                tr("Unscharfe Verknüpfung", "Fuzzy join")
            ),
            Self::Join { table, kind, .. } => {
                format!("{} · {table} · {kind:?}", tr("Verknüpfen", "Join"))
            }
            Self::Unpivot { attribute, .. } => {
                format!("{} · {attribute}", tr("Entpivotieren", "Unpivot"))
            }
            Self::Pivot { attribute, .. } => format!("{} · {attribute}", tr("Pivotieren", "Pivot")),
        }
    }
    pub(super) fn apply(&self, t: &mut Table, scope: Scope<'_>) -> Res<()> {
        let output = match self {
            Self::Append { table } => {
                let other = scope.get(table)?;
                let mut columns = t.columns.clone();
                columns.extend(
                    other
                        .columns
                        .iter()
                        .filter(|n| !t.columns.contains(n))
                        .cloned(),
                );
                let mut out = Output::new(columns)?;
                if !scope.schema {
                    for source in [t as &Table, other] {
                        let ids: Vec<_> = out
                            .columns
                            .iter()
                            .map(|n| source.columns.iter().position(|v| v == n))
                            .collect();
                        for row in &source.rows {
                            out.push(
                                ids.iter()
                                    .map(|id| id.map(|i| row[i].clone()).unwrap_or_default())
                                    .collect(),
                            )?;
                        }
                    }
                }
                out
            }
            Self::Join {
                left,
                table,
                right,
                kind,
                expand,
                fuzzy: Some(threshold),
            } => {
                let ex = expand.as_ref().ok_or_else(limit)?;
                if left.len() != 1
                    || right.len() != 1
                    || !matches!(kind, JoinKind::LeftOuter | JoinKind::Inner)
                    || !(1..=100).contains(threshold)
                    || !ex.summaries.is_empty()
                {
                    return Err(tr("Für die unscharfe Zuordnung je eine Textspalte, LeftOuter oder Inner und eine direkte Erweiterung verwenden.","Use one text key per side, LeftOuter or Inner and direct expansion for fuzzy matching.").into());
                }
                let other = scope.get(table)?;
                let mut out = join(t, other, left, right, *kind, Some(ex), true)?;
                if !scope.schema {
                    fuzzy::populate(
                        &mut out,
                        t,
                        other,
                        (index(t, &left[0])?, index(other, &right[0])?),
                        &indices(other, &ex.fields)?,
                        *threshold,
                        *kind == JoinKind::Inner,
                    )?;
                }
                out
            }
            Self::Join {
                left,
                table,
                right,
                kind,
                expand,
                fuzzy: None,
            } => join(
                t,
                scope.get(table)?,
                left,
                right,
                *kind,
                expand.as_ref(),
                scope.schema,
            )?,
            Self::Unpivot {
                fields,
                other,
                attribute,
                value,
            } => unpivot(t, fields, *other, attribute, value)?,
            Self::Pivot {
                headers,
                attribute,
                value,
                method,
            } => pivot(t, headers, attribute, value, *method)?,
        };
        output.finish(t);
        Ok(())
    }
}

fn key<'a>(row: &'a [String], ids: &[usize]) -> Vec<&'a str> {
    ids.iter().map(|&i| row[i].as_str()).collect()
}
fn join(
    a: &Table,
    b: &Table,
    left: &[String],
    right: &[String],
    kind: JoinKind,
    expand: Option<&Expansion>,
    schema: bool,
) -> Res<Output> {
    use JoinKind::*;
    if left.is_empty() || left.len() != right.len() {
        return Err(tr(
            "Beide Seiten brauchen gleich viele Schlüsselspalten.",
            "Use the same number of key columns on both sides.",
        )
        .into());
    }
    let li = indices(a, left)?;
    let ri = indices(b, right)?;
    if matches!(kind, RightAnti | RightSemi) {
        if expand.is_some() {
            return Err(limit());
        }
        let mut out = Output::new(b.columns.clone())?;
        if !schema {
            let keys: HashSet<_> = a.rows.iter().map(|r| key(r, &li)).collect();
            for row in &b.rows {
                if keys.contains(&key(row, &ri)) == (kind == RightSemi) {
                    out.push(row.clone())?;
                }
            }
        }
        return Ok(out);
    }
    let mut cols = a.columns.clone();
    let mut shared = Vec::new();
    let mut added = Vec::new();
    if let Some(ex) = expand {
        validate_new_column(a, &ex.nested)?;
        if !ex.summaries.is_empty() {
            return summarize_matches(a, b, &li, &ri, kind, ex, schema);
        }
        if ex.fields.is_empty()
            || ex.fields.len() != ex.names.len()
            || matches!(kind, LeftSemi | LeftAnti)
        {
            return Err(tr(
                "Felder und Zielnamen für die Erweiterung prüfen.",
                "Check expansion fields and output names.",
            )
            .into());
        }
        added = indices(b, &ex.fields)?;
        cols.extend(ex.names.iter().cloned());
    } else if !matches!(kind, LeftSemi | LeftAnti) {
        for (i, n) in b.columns.iter().enumerate() {
            if let Some(k) = ri.iter().position(|&j| j == i) {
                if left[k] == *n {
                    shared.push((li[k], i));
                    continue;
                }
            }
            added.push(i);
            cols.push(n.clone());
        }
    }
    let mut out = Output::new(cols)?;
    if schema {
        return Ok(out);
    }
    let mut lookup = HashMap::<_, Vec<usize>>::new();
    for (i, row) in b.rows.iter().enumerate() {
        lookup.entry(key(row, &ri)).or_default().push(i);
    }
    let mut matched = vec![false; b.rows.len()];
    // Count duplicate-key fan-out first. A small input can otherwise allocate
    // hundreds of thousands of complete rows before crossing the size limit.
    let max_rows = 250_000.min(4_000_000 / out.columns.len());
    let mut count = 0usize;
    for row in &a.rows {
        let hits = lookup.get(&key(row, &li));
        count = count.saturating_add(match kind {
            LeftAnti => usize::from(hits.is_none()),
            LeftSemi => usize::from(hits.is_some()),
            LeftOuter | FullOuter => hits.map_or(1, Vec::len),
            _ => hits.map_or(0, Vec::len),
        });
        if count > max_rows {
            return Err(limit());
        }
    }
    let mut emit = |first: Option<&Vec<String>>, second: Option<&Vec<String>>| -> Res<()> {
        let mut row = first
            .cloned()
            .unwrap_or_else(|| vec![String::new(); a.columns.len()]);
        if first.is_none() {
            if let Some(rhs) = second {
                for &(i, j) in &shared {
                    row[i].clone_from(&rhs[j]);
                }
            }
        }
        row.extend(
            added
                .iter()
                .map(|&j| second.map(|v| v[j].clone()).unwrap_or_default()),
        );
        out.push(row)
    };
    for row in &a.rows {
        let hits = lookup.get(&key(row, &li));
        if matches!(kind, LeftAnti | LeftSemi) {
            if hits.is_some() == (kind == LeftSemi) {
                emit(Some(row), None)?;
            }
        } else if let Some(ids) = hits {
            for &i in ids {
                matched[i] = true;
                emit(Some(row), Some(&b.rows[i]))?;
            }
        } else if matches!(kind, LeftOuter | FullOuter) {
            emit(Some(row), None)?;
        }
    }
    if matches!(kind, RightOuter | FullOuter) {
        for (row, seen) in b.rows.iter().zip(matched) {
            if !seen {
                emit(None, Some(row))?;
            }
        }
    }
    Ok(out)
}

// Evaluate at most once per distinct matching key. In particular this does
// not expand a many-to-many join before computing its aggregates.
fn summarize_matches(
    a: &Table,
    b: &Table,
    li: &[usize],
    ri: &[usize],
    kind: JoinKind,
    ex: &Expansion,
    schema: bool,
) -> Res<Output> {
    let bad = || {
        tr("Ungültige Aggregation. Für verschachtelte Tabellen Inner oder LeftOuter und 1 bis 32 Werte verwenden.","Invalid aggregation. For nested tables use Inner or LeftOuter and 1 to 32 values.").to_owned()
    };
    if !matches!(kind, JoinKind::Inner | JoinKind::LeftOuter)
        || !ex.fields.is_empty()
        || !ex.names.is_empty()
        || ex.summaries.len() > 32
    {
        return Err(bad());
    }
    let mut columns = a.columns.clone();
    let mut fields = Vec::new();
    for spec in &ex.summaries {
        if matches!(
            spec.method,
            Method::Rows | Method::DistinctCount | Method::Percentile { .. }
        ) {
            return Err(bad());
        }
        fields.push(index(b, spec.field.as_deref().ok_or_else(bad)?)?);
        columns.push(spec.name.clone());
    }
    let mut out = Output::new(columns)?;
    if schema {
        return Ok(out);
    }
    let mut lookup = HashMap::<_, (Vec<usize>, Option<usize>)>::new();
    for (i, row) in b.rows.iter().enumerate() {
        lookup.entry(key(row, ri)).or_default().0.push(i);
    }
    let mut empty = (vec![], None);
    for left in &a.rows {
        let (group, first) = lookup.get_mut(&key(left, li)).unwrap_or(&mut empty);
        if group.is_empty() && kind == JoinKind::Inner {
            continue;
        }
        let mut row = left.clone();
        if let Some(i) = *first {
            row.extend_from_slice(&out.rows[i][a.columns.len()..]);
        } else {
            let mut used = out.used;
            for (spec, &j) in ex.summaries.iter().zip(&fields) {
                let value = etl::aggregate(b, group, j, spec.method)?;
                used = used.saturating_add(value.len());
                if used > MAX_EXTRA {
                    return Err(limit());
                }
                row.push(value);
            }
            *first = Some(out.rows.len());
        }
        out.push(row)?;
    }
    Ok(out)
}

fn unpivot(t: &Table, fields: &[String], other: bool, attribute: &str, value: &str) -> Res<Output> {
    let selected = indices(t, fields)?;
    let rest: Vec<_> = (0..t.columns.len())
        .filter(|i| !selected.contains(i))
        .collect();
    let (keys, ids) = if other {
        (selected, rest)
    } else {
        (rest, selected)
    };
    if ids.is_empty() {
        return Err(tr("Keine Spalten zum Entpivotieren.", "No columns to unpivot.").into());
    }
    let mut cols: Vec<_> = keys.iter().map(|&i| t.columns[i].clone()).collect();
    cols.extend([attribute.to_owned(), value.to_owned()]);
    let mut out = Output::new(cols)?;
    for row in &t.rows {
        for &i in &ids {
            if row[i].is_empty() {
                continue;
            }
            let mut next: Vec<_> = keys.iter().map(|&j| row[j].clone()).collect();
            next.extend([t.columns[i].clone(), row[i].clone()]);
            out.push(next)?;
        }
    }
    Ok(out)
}
pub(super) fn pivot_into(
    t: &mut Table,
    headers: &[String],
    attribute: &str,
    value: &str,
    method: Option<Method>,
) -> Res<()> {
    pivot(t, headers, attribute, value, method)?.finish(t);
    Ok(())
}

fn pivot(
    t: &Table,
    headers: &[String],
    attribute: &str,
    value: &str,
    method: Option<Method>,
) -> Res<Output> {
    let attr = index(t, attribute)?;
    let amount = index(t, value)?;
    if headers.is_empty()
        || attr == amount
        || !matches!(
            method,
            None | Some(Method::Sum | Method::Average | Method::Min | Method::Max)
        )
    {
        return Err(tr(
            "Pivotwerte und unterschiedliche Attribut- und Wertspalten angeben.",
            "Specify pivot values and distinct attribute and value columns.",
        )
        .into());
    }
    let ids: Vec<_> = (0..t.columns.len())
        .filter(|&j| j != attr && j != amount)
        .collect();
    let mut cols: Vec<_> = ids.iter().map(|&j| t.columns[j].clone()).collect();
    cols.extend_from_slice(headers);
    let mut out = Output::new(cols)?;
    let lookup: HashMap<_, _> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| (h, ids.len() + i))
        .collect();
    let mut groups = HashMap::new();
    let mut acc = HashMap::<(usize, usize), (f64, usize)>::new();
    for (n, row) in t.rows.iter().enumerate() {
        let &j = lookup.get(&row[attr]).ok_or_else(|| {
            format!(
                "{} · {}",
                tr("Unbekannter Pivotwert", "Unknown pivot value"),
                row[attr]
            )
        })?;
        let i = match groups.entry(key(row, &ids)) {
            std::collections::hash_map::Entry::Occupied(e) => *e.get(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let mut next: Vec<_> = ids.iter().map(|&k| row[k].clone()).collect();
                next.resize(out.columns.len(), String::new());
                out.push(next)?;
                *e.insert(out.rows.len() - 1)
            }
        };
        let input = &row[amount];
        if input.is_empty() {
            continue;
        }
        if let Some(method) = method {
            let x = etl::as_number(input, value, n)?;
            let (total, count) = acc.entry((i, j)).or_default();
            *count += 1;
            *total = match method {
                Method::Average => *total + (x - *total) / *count as f64,
                Method::Min if *count > 1 => total.min(x),
                Method::Max if *count > 1 => total.max(x),
                _ => *total + x,
            };
            if !total.is_finite() {
                return Err(tr("Pivotwert zu groß.", "Pivot value out of range.").into());
            }
        } else if !out.rows[i][j].is_empty() {
            return Err(tr(
                "Mehrere Werte in einer Pivotzelle. Aggregation wie List.Sum angeben.",
                "Multiple values in one pivot cell. Specify an aggregation such as List.Sum.",
            )
            .into());
        } else {
            out.rows[i][j].clone_from(input);
        }
    }
    for ((i, j), (total, _)) in acc {
        out.rows[i][j] = etl::decimal(total);
    }
    if out.rows.iter().flatten().map(String::len).sum::<usize>() > MAX_EXTRA {
        return Err(limit());
    }
    Ok(out)
}

/// Follow the same validated plan used during refresh.
pub(super) fn dependencies(ui: &mut Ui, book: &Book, selected: usize) {
    let Ok(graph) = plan(book) else { return };
    let mut inputs = vec![vec![]; book.tables.len()];
    for (i, next) in graph.children.iter().enumerate() {
        for &to in next {
            inputs[to].push(i);
        }
    }
    ui.small(tr(
        "Reihenfolge beim Aktualisieren. Pfeile zeigen von Eingaben zum Ergebnis.",
        "Refresh order. Arrows run from inputs to results.",
    ));
    ScrollArea::both()
        .id_salt("dependency_view")
        .max_height(190.)
        .show(ui, |ui| {
            for &target in &graph.order {
                ui.horizontal(|ui| {
                    for (i, &parent) in inputs[target].iter().enumerate() {
                        if i > 0 {
                            ui.label("+");
                        }
                        ui.label(RichText::new(&book.tables[parent].name).color(
                            if parent == selected {
                                accent()
                            } else {
                                muted()
                            },
                        ));
                    }
                    if !inputs[target].is_empty() {
                        ui.label("→");
                    }
                    let text = RichText::new(&book.tables[target].name);
                    ui.label(if selected == target {
                        text.color(accent()).strong()
                    } else {
                        text.strong()
                    });
                    ui.small(format!(
                        "{} {}",
                        book.tables[target].rows.len(),
                        tr("Zeilen", "rows")
                    ));
                });
            }
        });
}
