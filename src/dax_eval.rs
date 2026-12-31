//! Evaluation over row indices in the current group, with page-filter context.
use super::*;
use std::cell::Cell;
#[path = "calendar.rs"]
mod calendar;
#[path = "dax_cashflow.rs"]
mod cashflow;
#[path = "dax_links.rs"]
mod links;
#[path = "dax_scalar.rs"]
mod scalar;
#[path = "dax_text.rs"]
mod text;
#[path = "dax_virtual.rs"]
mod virtuals;
use calendar::{Date, Window};
type RelationContext = (Book, Vec<Vec<bool>>, usize);

#[derive(Clone, Debug)]
enum Value<'a> {
    Blank,
    Data(usize, std::rc::Rc<virtuals::Data<'a>>),
    Day(Date),
    Number(f64),
    Text(&'a str),
    Owned(std::rc::Rc<str>),
}
impl<'a> Value<'a> {
    fn detached(self) -> Res<Value<'static>> {
        Ok(match self {
            Self::Text(v) => Value::Owned(v.into()),
            Self::Owned(v) => Value::Owned(v),
            Self::Number(n) => Value::Number(n),
            Self::Day(d) => Value::Day(d),
            Self::Blank => Value::Blank,
            Self::Data(..) => return Err(invalid()),
        })
    }
    fn text(&self) -> Option<&str> {
        match self {
            Self::Text(t) => Some(t),
            Self::Owned(s) => Some(s),
            _ => None,
        }
    }
    fn numeric(&self) -> Option<f64> {
        match self {
            Self::Blank | Self::Day(_) | Self::Data(_, _) => None,
            Self::Text(t) => number(t),
            Self::Owned(s) => number(s),
            Self::Number(n) => Some(*n),
        }
    }
    fn date(&self) -> Option<Date> {
        match self {
            Self::Day(d) => Some(*d),
            Self::Text(s) => Date::parse(s),
            Self::Owned(s) => Date::parse(s),
            _ => None,
        }
    }
    fn blank(&self) -> bool {
        matches!(self, Self::Blank) || self.text() == Some("")
    }
    fn truth(&self) -> bool {
        self.numeric().is_some_and(|x| x != 0.)
    }
    fn from_num(n: f64) -> Self {
        if n.is_finite() {
            Self::Number(n)
        } else {
            Self::Blank
        }
    }
    fn from_bool(b: bool) -> Self {
        Self::Number(if b { 1. } else { 0. })
    }
    fn compare(&self, other: Self, op: &str) -> bool {
        use std::cmp::Ordering::*;
        let order = match (self.clone(), other) {
            (a, b) if op == "==" && (a.blank() || b.blank()) => return a.blank() && b.blank(),
            (a, b) if a.blank() && b.numeric().is_some() => 0f64
                .partial_cmp(&b.numeric().unwrap_or_default())
                .unwrap_or(Equal),
            (a, b) if b.blank() && a.numeric().is_some() => a
                .numeric()
                .unwrap_or_default()
                .partial_cmp(&0.)
                .unwrap_or(Equal),
            (Self::Day(a), x) => {
                if let Some(b) = x.date() {
                    a.cmp(&b)
                } else {
                    return op == "<>";
                }
            }
            (x, Self::Day(b)) => {
                if let Some(a) = x.date() {
                    a.cmp(&b)
                } else {
                    return op == "<>";
                }
            }
            (a, b) if a.text().is_some() && b.text().is_some() => a
                .text()
                .unwrap_or_default()
                .to_lowercase()
                .cmp(&b.text().unwrap_or_default().to_lowercase()),
            (a, b) if a.blank() && b.blank() => Equal,
            (a, b) => match (a.numeric(), b.numeric()) {
                (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Equal),
                _ => return op == "<>",
            },
        };
        match op {
            "=" | "==" => order == Equal,
            "<>" => order != Equal,
            "<" => order == Less,
            ">" => order == Greater,
            "<=" => order != Greater,
            ">=" => order != Less,
            _ => false,
        }
    }
}
pub(in crate::model) struct Program<'a> {
    root: Node,
    book: &'a Book,
    chart: &'a Chart,
    current: Cell<usize>,
    masks: &'a [Vec<bool>],
    paths: links::Paths,
    children: links::Children,
    scopes: std::cell::RefCell<Vec<(usize, HashSet<usize>)>>,
    page: Option<usize>,
    budget: std::rc::Rc<Cell<usize>>,
    level: Cell<u8>,
    virtual_budget: std::rc::Rc<Cell<usize>>,
    lookup: scalar::Lookup<'a>,
    scopes_fields: std::cell::RefCell<Vec<Vec<Field>>>,
}
impl<'a> Program<'a> {
    pub(in crate::model) fn new(
        book: &'a Book,
        c: &'a Chart,
        masks: &'a [Vec<bool>],
        page: Option<usize>,
    ) -> Res<Self> {
        let root = compile(book, c.table, &c.options.measure)?;

        let page = page
            .or_else(|| {
                book.pages
                    .iter()
                    .position(|p| p.charts.iter().any(|other| std::ptr::eq(other, c)))
            })
            .or_else(|| {
                (book.pages.len() == 1
                    && !book.pages[0].filters.is_empty()
                    && book.masks(0) == masks)
                    .then_some(0)
            });
        Ok(Self {
            root,
            book,
            chart: c,
            current: Cell::new(c.table),
            masks,
            paths: Default::default(),
            children: Default::default(),
            scopes: Default::default(),
            page,
            budget: Cell::new(32_000_000).into(),
            level: Cell::new(0),
            virtual_budget: Cell::new(2_000_000).into(),
            lookup: Default::default(),
            scopes_fields: Default::default(),
        })
    }
    /// Build a child scope, preserving page and axis filters while changing
    /// only the filter route. Never widen arbitrary external row masks.
    fn relation_context(&self, filters: &[Node], rows: &[usize]) -> Res<Option<RelationContext>> {
        let Some(mut changed) = Node::relationship_model(self.book, filters)? else {
            return Ok(None);
        };
        let unsupported = || {
            tr("Beziehungswechsel hier nicht eindeutig. Als eigene Kennzahl auf der Werttabelle verwenden.","Ambiguous relationship change. Use a separate measure on the value table.").to_owned()
        };
        if self.current.get() != self.chart.table || !self.scopes_fields.borrow().is_empty() {
            return Err(unsupported());
        }
        let page = self.page.unwrap_or(0);
        self.charge(changed.tables.iter().map(|t| t.rows.len()).sum())?;
        if self.page.is_none() {
            if self.masks.iter().flatten().any(|x| !*x) {
                return Err(unsupported());
            }
            changed.pages[page].filters.clear();
        }
        if self.level.get() == 0
            && self.masks[self.current.get()]
                .iter()
                .filter(|v| **v)
                .count()
                != rows.len()
        {
            return Err(unsupported());
        }
        if self.level.get() > 0 {
            let anchor = rows.first().copied().ok_or_else(unsupported)?;
            let c = self.chart;
            if let Some(col) = c.x {
                let key = self
                    .read(Field::new(c.axis_table(), col), anchor)?
                    .ok_or_else(unsupported)?;
                let key = if c.options.period > 0 {
                    date_label(key, c.options.period).ok_or_else(unsupported)?
                } else {
                    key.to_owned()
                };
                changed.pages[page]
                    .filters
                    .push(c.axis_filter(key).ok_or_else(unsupported)?);
            }
            if self.level.get() == 2 {
                let col = c.options.detail.ok_or_else(unsupported)?;
                changed.pages[page].filters.push(Filter {
                    table: c.table,
                    col,
                    term: self.table().rows[anchor][col].clone(),
                    op: 0,
                });
            }
        }
        let masks = changed.masks(page);
        Ok(Some((changed, masks, page)))
    }
    fn fork<'b>(&'b self, book: &'b Book, masks: &'b [Vec<bool>], page: usize) -> Program<'b> {
        Program {
            root: Node::Num(0.),
            book,
            masks,
            chart: self.chart,
            current: Cell::new(self.current.get()),
            page: Some(page),
            budget: self.budget.clone(),
            virtual_budget: self.virtual_budget.clone(),
            level: Cell::new(0),
            paths: Default::default(),
            children: Default::default(),
            scopes: Default::default(),
            scopes_fields: Default::default(),
            lookup: Default::default(),
        }
    }
    fn charge(&self, n: usize) -> Res<()> {
        let remaining = self.budget.get().checked_sub(n).ok_or_else(|| {
            tr(
                "Berechnungsgrenze erreicht. Bitte zuerst filtern.",
                "Calculation limit reached. Filter the rows first.",
            )
            .to_owned()
        })?;
        self.budget.set(remaining);
        Ok(())
    }
    pub(in crate::model) fn run(&self, rows: &[usize], level: u8) -> Res<Option<f64>> {
        self.level.set(level);
        let value = self.eval(&self.root, rows, None, &mut Vec::new())?;
        if !value.blank() && value.numeric().is_none() {
            return Err(tr(
                "Die Kennzahl muss eine Zahl ergeben.",
                "The measure must return a number.",
            )
            .into());
        }
        Ok(value.numeric())
    }
    fn aggregate(&self, op: &str, col: usize, rows: &[usize]) -> Res<Option<f64>> {
        self.charge(rows.len())?;
        if matches!(
            op,
            "COUNTBLANK" | "DISTINCTCOUNTNOBLANK" | "PRODUCT" | "GEOMEAN" | "VAR.P" | "STDEV.P"
        ) {
            let values = rows.iter().map(|&i| self.table().rows[i][col].trim());
            if op == "COUNTBLANK" {
                return Ok(Some(values.filter(|v| v.is_empty()).count() as f64));
            }
            if op == "DISTINCTCOUNTNOBLANK" {
                return Ok(Some(
                    values
                        .filter(|v| !v.is_empty())
                        .collect::<HashSet<_>>()
                        .len() as f64,
                ));
            }
            let (mut n, mut mean, mut sum, mut product) = (0., 0., 0., 1.);
            for v in values.filter_map(number) {
                n += 1.;
                if op == "GEOMEAN" {
                    if v <= 0. {
                        return Ok(None);
                    }
                    sum += v.ln();
                } else if op == "PRODUCT" {
                    product *= v;
                } else {
                    let delta = v - mean;
                    mean += delta / n;
                    sum += delta * (v - mean);
                }
            }
            if n == 0. {
                return Ok(None);
            }
            let result = match op {
                "GEOMEAN" => (sum / n).exp(),
                "PRODUCT" => product,
                "VAR.P" => sum / n,
                _ => (sum / n).sqrt(),
            };
            return Ok(result.is_finite().then_some(result));
        }
        let agg = match op {
            "SUM" => 0,
            "AVERAGE" => 1,
            "MIN" => 3,
            "MAX" => 4,
            "COUNTA" => 5,
            "MEDIAN" => 6,
            "STDEV" => 7,
            "VAR" => 8,
            "DISTINCTCOUNT" => DAX_DISTINCT,
            "COUNT" => 10,
            _ => return Err(invalid()),
        };
        let cache = if !matches!(agg, 5 | 9 | DAX_DISTINCT) && rows.len() >= 1024 {
            column_cache::column(&self.book.tables[self.current.get()], col)
        } else {
            None
        };
        let mut group = Group::default();
        for &i in rows {
            group.add(
                &self.table().rows[i][col],
                agg,
                cache.as_ref().map(|v| v[i]),
            );
        }
        Ok(group.finish(agg))
    }

    fn filtered<'b>(
        &'b self,
        rows: &[usize],
        predicate: &'b Node,
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Vec<usize>> {
        self.charge(rows.len())?;
        let mut out = Vec::new();
        for &i in rows {
            if self.eval(predicate, rows, Some(i), vars)?.truth() {
                out.push(i);
            }
        }
        Ok(out)
    }
    fn calculate<'b>(
        &'b self,
        body: &'b Node,
        filters: &'b [Node],
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
        total: Option<&str>,
    ) -> Res<Value<'b>> {
        if let Some((book, masks, page)) = self.relation_context(filters, rows)? {
            let scope = self.fork(&book, &masks, page);
            let mut vars = vars.clone();
            return scope
                .calculate(body, filters, &scope.visible_rows(), &mut vars, total)?
                .detached();
        }
        let target = body.calculation_table(self.book, self.current.get());
        if target != self.current.get() {
            return self.in_table(target, rows, |r| {
                self.calculate(body, filters, r, vars, total)
            });
        }
        let Some(chosen) = self.selection(filters, rows, vars, total)? else {
            return Ok(Value::Blank);
        };
        self.with_filters(filters, || self.eval(body, &chosen, None, vars))
    }
    fn selection<'b>(
        &'b self,
        filters: &'b [Node],
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
        total: Option<&str>,
    ) -> Res<Option<Vec<usize>>> {
        let mut release = vec![];
        let mut visual_release = vec![];
        let mut all = false;
        let mut selected = false;
        let mut predicates = vec![];
        let mut windows = vec![];
        let (filters, fiscal) = match (total, filters.split_last()) {
            (Some("TOTALYTD"), Some((node @ Node::Text(_), rest))) => {
                (rest, Some(node.year_end()?))
            }
            _ => (filters, None),
        };
        for (i, filter) in filters.iter().enumerate() {
            if filter.relationship_filter() {
                continue;
            }
            if let Some(name) = total.filter(|_| i == 0) {
                let col = filter.col()?;
                windows.push((
                    col,
                    fiscal
                        .map(Window::Fiscal)
                        .unwrap_or_else(|| Window::new(name, 0, "")),
                ));
                release.push(col);
                continue;
            }
            if let Node::Call(op, a) = filter {
                if matches!(op.as_str(), "FILTER" | "TOPN") {
                    if let Some(Node::Call(modifier, fields)) = a.get(usize::from(op == "TOPN")) {
                        if modifier == "ALL"
                            && matches!(fields.first(),Some(Node::Table(t)) if *t==self.current.get())
                        {
                            all = true;
                        }
                        for f in fields.iter().filter_map(|n| n.col().ok()) {
                            if modifier == "ALL" {
                                release.push(f);
                            }
                            if modifier == "ALLSELECTED" {
                                visual_release.push(f);
                            }
                        }
                    }
                }
                match op.as_str() {
                    "FIRSTNONBLANK" | "LASTNONBLANK" => {
                        release.push(a[0].col()?);
                    }
                    "ALLEXCEPT" => {
                        let Node::Table(owner) = a[0] else {
                            return Err(invalid());
                        };
                        let keep = a[1..].iter().map(Node::col).collect::<Res<Vec<_>>>()?;
                        release.extend(
                            self.context_fields().into_iter().filter(|f| {
                                self.book.can_group(f.table, owner) && !keep.contains(f)
                            }),
                        );
                        continue;
                    }
                    "ALL" | "REMOVEFILTERS" => {
                        if let Some(Node::Column(_)) = a.first() {
                            release.extend(a.iter().filter_map(|n| n.col().ok()));
                        } else if let Some(Node::Table(t)) = a
                            .first()
                            .filter(|n| matches!(n,Node::Table(t) if *t!=self.current.get()))
                        {
                            release.extend(
                                (0..self.book.tables[*t].columns.len())
                                    .map(|col| Field::new(*t, col)),
                            );
                        } else {
                            all = true;
                        }
                        continue;
                    }
                    "ALLSELECTED" => {
                        if let Some(Node::Column(_)) = a.first() {
                            visual_release.extend(a.iter().filter_map(|n| n.col().ok()));
                        } else if let Some(Node::Table(t)) = a
                            .first()
                            .filter(|n| matches!(n,Node::Table(t) if *t!=self.current.get()))
                        {
                            visual_release.extend(
                                (0..self.book.tables[*t].columns.len())
                                    .map(|col| Field::new(*t, col)),
                            );
                        } else {
                            selected = true;
                        }
                        continue;
                    }
                    "FILTER" if matches!(a.first(), Some(Node::Table(_))) => {
                        predicates.push(&a[1]);
                        continue;
                    }
                    "KEEPFILTERS" => {
                        predicates.push(&a[0]);
                        continue;
                    }
                    "DATESBETWEEN" | "DATESINPERIOD" => {
                        let col = a[0].col()?;
                        let arg1 = self.eval(&a[1], rows, None, vars)?;
                        let arg2 = self.eval(&a[2], rows, None, vars)?;
                        let window = if op == "DATESBETWEEN" {
                            let lo = if arg1.blank() {
                                Date(1, 1, 1)
                            } else {
                                arg1.date().ok_or_else(invalid)?
                            };
                            let hi = if arg2.blank() {
                                Date(9999, 12, 31)
                            } else {
                                arg2.date().ok_or_else(invalid)?
                            };
                            Window::Between(lo, hi)
                        } else {
                            let d = arg1.date().ok_or_else(invalid)?;
                            let n = arg2.numeric().ok_or_else(invalid)?;
                            if n.fract() != 0. || n.abs() > 3650. {
                                return Err(invalid());
                            }
                            let Node::Text(unit) = &a[3] else {
                                return Err(invalid());
                            };
                            Window::period(d, n as i32, unit)
                        };
                        windows.push((col, window));
                        release.push(col);
                        continue;
                    }
                    "PARALLELPERIOD" | "PREVIOUSDAY" | "NEXTDAY" | "SAMEPERIODLASTYEAR"
                    | "PREVIOUSMONTH" | "PREVIOUSQUARTER" | "PREVIOUSYEAR" | "NEXTMONTH"
                    | "NEXTQUARTER" | "NEXTYEAR" | "DATEADD" | "DATESMTD" | "DATESYTD"
                    | "DATESQTD" => {
                        let col = a[0].col()?;
                        let (amount, unit) = if matches!(op.as_str(), "DATEADD" | "PARALLELPERIOD")
                        {
                            let x = self
                                .eval(&a[1], rows, None, vars)?
                                .numeric()
                                .ok_or_else(invalid)?;
                            if x.fract() != 0. || x.abs() > 3650. {
                                return Err(invalid());
                            }
                            let Node::Text(unit) = &a[2] else {
                                return Err(invalid());
                            };
                            (x as i32, unit.as_str())
                        } else {
                            (0, "")
                        };
                        let window = if op == "DATESYTD" && a.len() == 2 {
                            Window::Fiscal(a[1].year_end()?)
                        } else {
                            Window::new(op, amount, unit)
                        };
                        windows.push((col, window));
                        release.push(col);
                        continue;
                    }
                    "TREATAS" => release.extend(a[1..].iter().filter_map(|n| n.col().ok())),
                    "IN" | "=" | "==" | "<>" | "<" | ">" | "<=" | ">=" => {
                        if let Some(Node::Column(col)) = a.first() {
                            release.push(*col);
                        }
                    }
                    _ => {}
                }
            }
            if let Node::TableVar(_, shape) = filter {
                if let Some(keys) = &shape.keys {
                    release.extend(keys.iter().copied());
                }
            }
            predicates.push(filter);
        }
        let mut chosen = if all {
            self.charge(self.table().rows.len())?;
            (0..self.table().rows.len()).collect()
        } else if selected {
            self.charge(self.table().rows.len())?;
            self.visible_rows()
        } else {
            self.widen(rows, &release, &visual_release)?
        };
        for (col, window) in windows {
            self.charge(rows.len() + chosen.len())?;
            let period = if self.chart.axis_table() == col.table
                && self.chart.x == Some(col.col)
                && self.level.get() > 0
            {
                self.chart.options.period
            } else {
                self.page
                    .and_then(|p| {
                        self.book.pages[p]
                            .filters
                            .iter()
                            .filter(|f| {
                                f.col == col.col && f.table == col.table && (7..=10).contains(&f.op)
                            })
                            .map(|f| f.op - 6)
                            .max()
                    })
                    .unwrap_or_default()
            };
            let dates = rows.iter().map(|&i| self.read(col, i));
            let Some((lo, hi)) = window.span(dates, period)? else {
                return Ok(None);
            };
            let mut matching = Vec::new();
            for i in chosen {
                if self
                    .read(col, i)?
                    .and_then(Date::parse)
                    .is_some_and(|d| d >= lo && d <= hi)
                {
                    matching.push(i);
                }
            }
            chosen = matching;
        }
        for f in predicates {
            if let Node::Call(op, a) = f {
                if matches!(op.as_str(), "FIRSTNONBLANK" | "LASTNONBLANK") {
                    let v = self.nonblank(op, a, rows, vars)?;
                    let key = a[0].col()?;
                    self.charge(chosen.len())?;
                    if v.blank() {
                        chosen.clear();
                    } else {
                        let mut matched = Vec::new();
                        for i in chosen {
                            if self.read(key, i)? == v.text() {
                                matched.push(i)
                            }
                        }
                        chosen = matched;
                    }
                    continue;
                }
                if op == "TREATAS" {
                    chosen = self.apply_treatas(a, rows, vars, chosen)?;
                    continue;
                }
            }
            if f.shape().is_some() {
                let allowed = self.virtual_filter(f, rows, vars)?;
                chosen.retain(|i| allowed.contains(i));
            } else {
                chosen = self.filtered(&chosen, f, vars)?;
            }
        }
        Ok(Some(chosen))
    }
    fn eval<'b>(
        &'b self,
        node: &'b Node,
        rows: &[usize],
        row: Option<usize>,
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        self.charge(1)?;
        match node {
            Node::Num(n) => Ok(Value::Number(*n)),
            Node::Text(s) => Ok(Value::Text(s)),
            Node::Column(col) => {
                let i = row.or_else(|| rows.first().copied()).ok_or_else(invalid)?;
                let text = self.read(*col, i)?;
                if row.is_none() {
                    self.charge(rows.len())?;
                    for &j in &rows[1..] {
                        if self.read(*col, j)? != text {
                            return Err(tr("Mehrere Werte in der Gruppe. Spalte gruppieren oder aggregieren.","Multiple values in the group. Group by the column or aggregate it.").into());
                        }
                    }
                }
                Ok(text.map_or(Value::Blank, Value::Text))
            }
            Node::Table(_) | Node::TableVar(_, _) => Err(invalid()),
            Node::Var(i) => vars.get(*i).cloned().ok_or_else(invalid),
            Node::Ref(tab, expr) => {
                let slice = row.as_slice();
                let source = if row.is_some() { slice } else { rows };
                self.in_table(*tab, source, |selection| {
                    self.eval(expr, selection, None, &mut Vec::new())
                })
            }
            Node::Let(value, body) => {
                let x = if value.shape().is_some() {
                    let current = self.current.get();
                    let independent = value.independent_origin(current)?;
                    let (source, data) = if independent != current
                        && !self.book.can_group(current, independent)
                        && !self.book.can_group(independent, current)
                    {
                        (
                            independent,
                            self.own_rows(value, rows, |r| self.materialize(value, r, vars))?,
                        )
                    } else {
                        let source = value.source().unwrap_or(current);
                        (
                            source,
                            self.in_table(source, rows, |r| self.materialize(value, r, vars))?,
                        )
                    };
                    Value::Data(source, std::rc::Rc::new(data))
                } else {
                    self.eval(value, rows, row, vars)?
                };
                vars.push(x);
                let result = self.eval(body, rows, row, vars);
                vars.pop();
                result
            }
            Node::Call(op, a) => self.call(op, a, rows, row, vars),
        }
    }
    fn call<'b>(
        &'b self,
        op: &str,
        a: &'b [Node],
        rows: &[usize],
        row: Option<usize>,
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        use Value::{Blank, Number, Text};
        macro_rules! arg {
            ($i:expr) => {
                self.eval(&a[$i], rows, row, vars)?
            };
        }
        macro_rules! num {
            ($i:expr) => {
                match arg!($i).numeric() {
                    Some(n) => n,
                    None => return Ok(Blank),
                }
            };
        }
        let result = match op {
            "FIRSTNONBLANK" | "LASTNONBLANK" | "FIRSTNONBLANKVALUE" | "LASTNONBLANKVALUE" => {
                return self.nonblank(op, a, rows, vars)
            }
            "XIRR" | "XNPV" => return self.cashflow(op, a, rows, vars),
            "GEOMEANX" => return self.iterate_virtual(op, a, rows, vars),
            "MAX" | "MIN" if a.len() == 2 => {
                let x = arg!(0);
                let y = arg!(1);
                if x.blank() && y.blank() {
                    return Ok(Blank);
                }
                let x = if x.blank() { Number(0.) } else { x };
                let y = if y.blank() { Number(0.) } else { y };
                if x.compare(y.clone(), if op == "MAX" { ">" } else { "<" }) {
                    x
                } else {
                    y
                }
            }
            "SUM"
            | "AVERAGE"
            | "COUNT"
            | "COUNTA"
            | "MIN"
            | "MAX"
            | "MEDIAN"
            | "DISTINCTCOUNT"
            | "VAR"
            | "STDEV"
            | "PRODUCT"
            | "GEOMEAN"
            | "VAR.P"
            | "STDEV.P"
            | "COUNTBLANK"
            | "DISTINCTCOUNTNOBLANK" => {
                let f = a[0].col()?;
                self.in_table(f.table, rows, |r| {
                    if let Some(n) = self.aggregate(op, f.col, r)? {
                        return Ok(Number(n));
                    }
                    if matches!(op, "MAX" | "MIN") {
                        self.charge(r.len())?;
                        let dates = r
                            .iter()
                            .filter_map(|&i| Date::parse(&self.table().rows[i][f.col]));
                        let d = if op == "MAX" {
                            dates.max()
                        } else {
                            dates.min()
                        };
                        return Ok(d.map_or(Blank, Value::Day));
                    }
                    Ok(Blank)
                })?
            }
            "RELATED" => arg!(0),
            "FIRSTDATE" | "LASTDATE" | "STARTOFMONTH" | "STARTOFQUARTER" | "STARTOFYEAR"
            | "ENDOFMONTH" | "ENDOFQUARTER" | "ENDOFYEAR" => {
                let f = a[0].col()?;
                self.in_table(f.table, rows, |r| {
                    self.charge(r.len())?;
                    let dates = r
                        .iter()
                        .filter_map(|&i| Date::parse(&self.table().rows[i][f.col]));
                    let start = op.starts_with("START") || op == "FIRSTDATE";
                    let Some(date) = (if start { dates.min() } else { dates.max() }) else {
                        return Ok(Blank);
                    };
                    let period = if op.ends_with("YEAR") {
                        1
                    } else if op.ends_with("QUARTER") {
                        2
                    } else if op.ends_with("MONTH") {
                        3
                    } else {
                        0
                    };
                    let (lo, hi) = date.bounds(period);
                    Ok(Value::Day(if start { lo } else { hi }))
                })?
            }
            "PERCENTILE.INC" | "PERCENTILE.EXC" => {
                let f = a[0].col()?;
                let p = num!(1);
                self.in_table(f.table, rows, |r| {
                    self.charge(r.len())?;
                    let numbers = r
                        .iter()
                        .filter_map(|&i| number(&self.table().rows[i][f.col]))
                        .collect();
                    virtuals::statistic(op, numbers, p)
                })?
            }
            "MEDIANX" | "VARX.S" | "VARX.P" | "STDEVX.P" | "STDEVX.S" | "PERCENTILEX.INC"
            | "PERCENTILEX.EXC" => return self.iterate_virtual(op, a, rows, vars),
            "LOOKUPVALUE" => return self.lookup_value(a, rows, row, vars),
            "ISFILTERED" | "ISCROSSFILTERED" | "ISINSCOPE" | "HASONEFILTER" => {
                Value::from_bool(self.scope_test(op, a[0].col()?, rows)?)
            }
            "RANKX" => return self.rank(a, rows, row, vars),
            "ISEMPTY" => Value::from_bool(!self.call("COUNTROWS", a, rows, row, vars)?.truth()),
            "CONTAINS" => return self.contains_fields(a, rows, row, vars),
            "CONTAINSROW" => return self.contains_row(a, rows, row, vars),
            "IN" => {
                let value = arg!(0);
                for candidate in &a[1..] {
                    if value.compare(self.eval(candidate, rows, row, vars)?, "==") {
                        return Ok(Number(1.));
                    }
                }
                Number(0.)
            }
            "SELECTEDVALUE" | "HASONEVALUE" => {
                let col = a[0].col()?;
                let unique =
                    if col.table != self.current.get() && self.book.is_selector(col.table) {
                        // A standalone parameter table is governed by its own
                        // page selection, independent of the current fact group.
                        let source = &self.book.tables[col.table];
                        self.charge(source.rows.len())?;
                        let mut visible = source
                            .rows
                            .iter()
                            .zip(&self.masks[col.table])
                            .filter_map(|(r, &ok)| ok.then_some(r[col.col].as_str()));
                        visible.next().filter(|v| visible.all(|s| s == *v))
                    } else {
                        self.charge(rows.len())?;
                        self.in_table(col.table, rows, |r| {
                            let first = r.first().map(|i| self.table().rows[*i][col.col].as_str());
                            Ok(first
                                .filter(|v| r.iter().all(|i| self.table().rows[*i][col.col] == *v)))
                        })?
                    };
                if op == "HASONEVALUE" {
                    Value::from_bool(unique.is_some())
                } else if let Some(v) = unique {
                    Text(v)
                } else if a.len() > 1 {
                    arg!(1)
                } else {
                    Blank
                }
            }
            "SUMX" | "PRODUCTX" | "AVERAGEX" | "COUNTX" | "MINX" | "MAXX" | "COUNTROWS" => {
                if (a.len() == 2 || op == "COUNTROWS") && !a.is_empty() {
                    let simple = matches!(&a[0], Node::Table(_))
                        || matches!(&a[0],Node::Call(name,f) if name=="RELATEDTABLE" || (name=="FILTER" && matches!(f.first(),Some(Node::Table(_)))));
                    if !simple {
                        return self.iterate_virtual(op, a, rows, vars);
                    }
                }
                if (a.len() == 2 || op == "COUNTROWS") && !a.is_empty() {
                    let source = a[0].source()?;
                    if source != self.current.get() {
                        let related = matches!(&a[0],Node::Call(name,_) if name=="RELATEDTABLE");
                        let subset = if related && row.is_some() {
                            row.as_slice()
                        } else {
                            rows
                        };
                        return self.in_table(source, subset, |r| self.call(op, a, r, None, vars));
                    }
                }
                let filtered;
                let selection = if (a.len() == 2 || op == "COUNTROWS")
                    && matches!(a.first(), Some(Node::Call(name, _)) if name=="FILTER")
                {
                    let Some(Node::Call(_, f)) = a.first() else {
                        return Err(invalid());
                    };
                    filtered = self.filtered(rows, &f[1], vars)?;
                    &filtered[..]
                } else {
                    rows
                };
                if op == "COUNTROWS" {
                    return Ok(Number(selection.len() as f64));
                }
                self.charge(selection.len())?;
                let mut n = 0usize;
                let mut total = 0_f64;
                let expr = a.last().ok_or_else(invalid)?;
                for &i in selection {
                    let v = self.eval(expr, selection, Some(i), vars)?;
                    if op == "COUNTX" {
                        n += usize::from(!v.blank());
                    } else if let Some(v) = v.numeric() {
                        total = match op {
                            "PRODUCTX" if n > 0 => total * v,
                            "MINX" if n > 0 => total.min(v),
                            "MAXX" if n > 0 => total.max(v),
                            _ => total + v,
                        };
                        n += 1;
                    }
                }
                if op == "COUNTX" {
                    Number(n as f64)
                } else if n == 0 {
                    Blank
                } else {
                    Value::from_num(if op == "AVERAGEX" {
                        total / n as f64
                    } else {
                        total
                    })
                }
            }
            "CALCULATE" => {
                return self.calculate(
                    &a[0],
                    &a[1..],
                    if row.is_some() { row.as_slice() } else { rows },
                    vars,
                    None,
                )
            }
            "TOTALYTD"
            | "TOTALMTD"
            | "TOTALQTD"
            | "OPENINGBALANCEMONTH"
            | "CLOSINGBALANCEMONTH"
            | "OPENINGBALANCEQUARTER"
            | "CLOSINGBALANCEQUARTER"
            | "OPENINGBALANCEYEAR"
            | "CLOSINGBALANCEYEAR" => return self.calculate(&a[0], &a[1..], rows, vars, Some(op)),
            "IF" => {
                if arg!(0).truth() {
                    arg!(1)
                } else if a.len() == 3 {
                    arg!(2)
                } else {
                    Blank
                }
            }
            "IFERROR" => {
                // Invalid conversions may use a fallback. Model errors and the
                // execution budget must still stop the entire calculation.
                match self.eval(&a[0], rows, row, vars) {
                    Ok(v) if !v.blank() => v,
                    Ok(_) => arg!(1),
                    Err(e) if e == invalid() => arg!(1),
                    Err(e) => return Err(e),
                }
            }
            "SWITCH" => {
                let x = arg!(0);
                for i in (1..a.len() - 1).step_by(2) {
                    if x.compare(arg!(i), "=") {
                        return Ok(arg!(i + 1));
                    }
                }
                if a.len().is_multiple_of(2) {
                    arg!(a.len() - 1)
                } else {
                    Blank
                }
            }
            "COALESCE" => {
                for arg in a {
                    let v = self.eval(arg, rows, row, vars)?;
                    if !v.blank() {
                        return Ok(v);
                    }
                }
                Blank
            }
            "TRUE" => Number(1.),
            "FALSE" => Number(0.),
            "BLANK" => Blank,
            "ISBLANK" => Value::from_bool(arg!(0).blank()),
            "NOT" => Value::from_bool(!arg!(0).truth()),
            "AND" | "&&" => Value::from_bool(arg!(0).truth() && arg!(1).truth()),
            "OR" | "||" => Value::from_bool(arg!(0).truth() || arg!(1).truth()),
            "KEEPFILTERS" => arg!(0),
            "=" | "==" | "<>" | "<" | ">" | "<=" | ">=" => {
                Value::from_bool(arg!(0).compare(arg!(1), op))
            }
            "DATEVALUE" => Value::Day(arg!(0).date().ok_or_else(invalid)?),
            "DATE" => {
                let (yr, mo, day) = (num!(0), num!(1), num!(2));
                let d = Date(yr as i32, mo as i32, day as i32);
                if yr.fract() != 0.
                    || mo.fract() != 0.
                    || day.fract() != 0.
                    || !(1..=9999).contains(&d.0)
                    || !(1..=12).contains(&d.1)
                    || !(1..=d.days()).contains(&d.2)
                {
                    return Err(invalid());
                }
                Value::Day(d)
            }
            "EDATE" | "EOMONTH" => {
                let Some(d) = arg!(0).date() else {
                    return Ok(Blank);
                };
                let n = num!(1);
                if n.fract() != 0. || n.abs() > 120000. {
                    return Err(invalid());
                }
                let mut d = d.months(n as i32);
                if !(1..=9999).contains(&d.0) {
                    return Err(invalid());
                }
                if op == "EOMONTH" {
                    d.2 = d.days();
                }
                Value::Day(d)
            }
            "NETWORKDAYS" => {
                let (Some(x), Some(y)) = (arg!(0).date(), arg!(1).date()) else {
                    return Ok(Blank);
                };
                let mode = if a.len() > 2 { num!(2) } else { 1. };
                if mode.fract() != 0. || !(matches!(mode as i32,1..=7|11..=17)) {
                    return Err(invalid());
                }
                let first = x.index("DAY");
                let last = y.index("DAY");
                let (lo, hi) = (first.min(last), first.max(last));
                let weekend = |d: i32| -> bool {
                    let w = d.rem_euclid(7);
                    let m = mode as i32;
                    if m >= 11 {
                        w == (m - 5) % 7
                    } else {
                        w == (m + 4) % 7 || w == (m + 5) % 7
                    }
                };
                let n = hi - lo + 1;
                let mut count = (n / 7) * (if mode >= 11. { 6 } else { 5 });
                count += (lo..lo + n % 7).filter(|&d| !weekend(d)).count() as i32;
                if let Some(holidays) = a.get(3) {
                    for d in self.holidays(holidays, rows, vars)? {
                        if (lo..=hi).contains(&d) && !weekend(d) {
                            count -= 1;
                        }
                    }
                }
                Number((if first <= last { count } else { -count }) as f64)
            }
            "DATEDIFF" => {
                let (Some(x), Some(y), Text(unit)) = (arg!(0).date(), arg!(1).date(), arg!(2))
                else {
                    return Ok(Blank);
                };
                Number((y.index(unit) - x.index(unit)) as f64)
            }
            "YEAR" | "MONTH" | "DAY" | "QUARTER" | "WEEKDAY" | "WEEKNUM" => {
                let Some(d) = arg!(0).date() else {
                    return Ok(Blank);
                };
                Number(match op {
                    "YEAR" => d.0,
                    "MONTH" => d.1,
                    "QUARTER" => (d.1 - 1) / 3 + 1,
                    "WEEKNUM" | "WEEKDAY" => {
                        let mode = if a.len() == 2 { num!(1) } else { 1. };
                        if op == "WEEKNUM" && mode == 21. {
                            return Ok(Number(d.iso_week() as f64));
                        }
                        if !matches!(mode, 1. | 2. | 3.) || (op == "WEEKNUM" && mode == 3.) {
                            return Err(invalid());
                        }
                        let day = d.index("DAY");
                        let offset = i32::from(mode == 1.);
                        if op == "WEEKDAY" {
                            (day + offset) % 7 + i32::from(mode != 3.)
                        } else {
                            (day + offset) / 7 - (Date(d.0, 1, 1).index("DAY") + offset) / 7 + 1
                        }
                    }
                    _ => d.2,
                } as f64)
            }
            "DIVIDE" | "/" => {
                let den = arg!(1).numeric().unwrap_or(0.);
                if den == 0. {
                    if a.len() == 3 {
                        arg!(2)
                    } else {
                        Blank
                    }
                } else {
                    Value::from_num(num!(0) / den)
                }
            }
            "PV" | "FV" | "PMT" | "NPER" => {
                // Cash flows have opposite signs for receipts and payments.
                // exp_m1/ln_1p avoid cancellation for small periodic rates.
                let rate = num!(0);
                let b = num!(1);
                let c = num!(2);
                let d = if a.len() >= 4 { num!(3) } else { 0. };
                let due = if a.len() >= 5 { num!(4) } else { 0. };
                if rate <= -1. || !matches!(due, 0. | 1.) {
                    return Err(invalid());
                }
                let timing = 1. + rate * due;
                let result = if op == "NPER" {
                    if rate == 0. {
                        -(c + d) / b
                    } else {
                        ((b * timing - d * rate) / (b * timing + c * rate)).ln() / rate.ln_1p()
                    }
                } else {
                    let growth = (rate.ln_1p() * b).exp_m1();
                    let annuity = if rate == 0. {
                        b
                    } else {
                        timing * growth / rate
                    };
                    match op {
                        "FV" => -(d * (1. + growth) + c * annuity),
                        "PV" => -(d + c * annuity) / (1. + growth),
                        _ => -(c * (1. + growth) + d) / annuity,
                    }
                };
                if !result.is_finite() {
                    return Err(invalid());
                }
                Number(result)
            }
            "LOG" => {
                let x = num!(0);
                let base = if a.len() == 2 { num!(1) } else { 10. };
                if x <= 0. || base <= 0. || base == 1. {
                    return Err(invalid());
                }
                Value::from_num(x.log(base))
            }
            "TRUNC" => {
                let places = if a.len() > 1 { num!(1) } else { 0. };
                if places.abs() > 12. || places.fract() != 0. {
                    return Err(invalid());
                }
                let scale = 10f64.powi(places as i32);
                Value::from_num((num!(0) * scale).trunc() / scale)
            }
            "QUOTIENT" => {
                let y = num!(1);
                if y == 0. {
                    return Err(invalid());
                }
                Value::from_num((num!(0) / y).trunc())
            }
            "MROUND" | "CEILING" | "FLOOR" => {
                let x = num!(0);
                let m = num!(1);
                if m == 0. {
                    return if op == "FLOOR" {
                        Err(invalid())
                    } else {
                        Ok(Number(0.))
                    };
                }
                if x > 0. && m < 0. || x < 0. && m > 0. && op != "CEILING" {
                    return Err(invalid());
                }
                let ratio = x / m;
                let k = match op {
                    "MROUND" => ratio.round(),
                    "CEILING" => ratio.ceil(),
                    _ => ratio.floor(),
                };
                Value::from_num(k * m)
            }
            "MOD" => {
                let d = num!(1);
                let x = num!(0);
                Value::from_num(x - d * (x / d).floor())
            }
            "SIGN" => {
                let x = num!(0);
                Number(if x == 0. { 0. } else { x.signum() })
            }
            "LN" => Value::from_num(num!(0).ln()),
            "LOG10" => Value::from_num(num!(0).log10()),
            "EXP" => Value::from_num(num!(0).exp()),
            "CONCATENATEX"
            | "LEN"
            | "CONTAINSSTRING"
            | "CONTAINSSTRINGEXACT"
            | "LEFT"
            | "RIGHT"
            | "MID"
            | "LOWER"
            | "UPPER"
            | "TRIM"
            | "EXACT"
            | "VALUE"
            | "CONCATENATE"
            | "&"
            | "SUBSTITUTE"
            | "FIND"
            | "SEARCH"
            | "REPLACE"
            | "UNICHAR"
            | "UNICODE"
            | "REPT"
            | "ISTEXT"
            | "ISNUMBER"
            | "ISNONTEXT" => {
                return self.text_function(op, a, rows, row, vars);
            }
            "ROUND" | "ROUNDUP" | "ROUNDDOWN" => {
                let x = num!(0);
                let places = num!(1);
                if places.abs() > 12. || places.fract() != 0. {
                    return Err(invalid());
                }
                let scale = 10f64.powi(places as i32);
                let v = x * scale;
                Value::from_num(
                    match op {
                        "ROUNDUP" => v.abs().ceil().copysign(v),
                        "ROUNDDOWN" => v.trunc(),
                        _ => crate::formula::round_scaled(v),
                    } / scale,
                )
            }
            "NEG" => Number(-num!(0)),
            "ABS" => Number(num!(0).abs()),
            "INT" => Number(num!(0).floor()),
            "SQRT" => Value::from_num(num!(0).sqrt()),
            "POWER" | "^" => Value::from_num(num!(0).powf(num!(1))),
            "+" | "-" => {
                let (x, y) = (arg!(0), arg!(1));
                let sign = if op == "+" { 1. } else { -1. };
                if x.blank() && y.blank() {
                    return Ok(Blank);
                }
                let num = |v: &Value<'_>| if v.blank() { Some(0.) } else { v.numeric() };
                if let (Some(a), Some(b)) = (num(&x), num(&y)) {
                    return Ok(Value::from_num(a + sign * b));
                }
                let (day, offset) = match (x.date(), y.date()) {
                    (Some(a), Some(b)) if op == "-" => {
                        return Ok(Number(f64::from(a.index("DAY") - b.index("DAY"))))
                    }
                    (Some(d), None) => (d, num(&y).map(|n| n * sign)),
                    (None, Some(d)) if op == "+" => (d, num(&x)),
                    _ => return Ok(Blank),
                };
                let Some(offset) = offset else {
                    return Ok(Blank);
                };
                if offset.fract() != 0. || offset.abs() > 3_652_059. {
                    return Err(invalid());
                }
                self.charge(offset.abs() as usize / 28)?;
                let result = day.shift_day(offset as i32);
                if !(1..=9999).contains(&result.0) {
                    return Err(invalid());
                }
                Value::Day(result)
            }
            "*" => Value::from_num(num!(0) * num!(1)),
            _ => return Err(invalid()),
        };
        Ok(result)
    }
}
