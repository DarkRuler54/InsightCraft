//! Small, bounded aggregate expression evaluator. Compiled once per visual,
//! evaluated independently for each cell, subtotal and filtered grand total.
use super::*;

/// Keep the fast streaming path for ordinary aggregates and 1.1 formulas.
/// Context-aware expressions retain only row indices for each cell.
#[derive(Default)]
pub(super) struct Accumulator<'a> {
    sums: Vec<Group<'a>>,
    rows: Vec<usize>,
}
impl Accumulator<'_> {
    pub(super) fn clear(&mut self) {
        self.sums.clear();
        self.rows.clear();
    }
}
pub(super) enum Metric<'a> {
    Streaming(Measure),
    Context(Box<dax::Program<'a>>),
}
impl<'a> Metric<'a> {
    pub(super) fn new(
        book: &'a Book,
        c: &'a Chart,
        masks: &'a [Vec<bool>],
        page: Option<usize>,
        raw: bool,
    ) -> Result<Self, String> {
        let t = &book.tables[c.table];
        if raw {
            return Ok(Self::Streaming(Measure::simple(0, 2)));
        }
        match Measure::compile(c, t) {
            Ok(mut metric) => {
                metric.prepare(t);
                Ok(Self::Streaming(metric))
            }
            Err(error) if c.options.measure.trim().is_empty() => Err(error),
            Err(_) => Ok(Self::Context(Box::new(dax::Program::new(
                book, c, masks, page,
            )?))),
        }
    }
    pub(super) fn is_advanced(&self) -> bool {
        matches!(self, Self::Context(_))
    }
    /// Compute independent aggregates directly on typed columns. Keep one
    /// pass per aggregate in source order so floating point results and
    /// filtered blanks match the ordinary row path, even for mixed formulas.
    pub(super) fn columnar(&self, state: &mut Accumulator<'_>, mask: &[bool]) -> bool {
        let Self::Streaming(m) = self else {
            return false;
        };
        if mask.len() < 1024
            || m.fields.is_empty()
            || m.fields
                .iter()
                .zip(&m.cached)
                .any(|((_, agg), cache)| *agg != 2 && cache.is_none())
        {
            return false;
        }
        let count = mask.iter().filter(|v| **v).count();
        if count == 0 {
            return true;
        }
        state.sums.resize_with(m.fields.len(), Group::default);
        for (((_, agg), cached), group) in m.fields.iter().zip(&m.cached).zip(&mut state.sums) {
            if *agg == 2 {
                group.rows = count;
                continue;
            }
            let col = cached.as_ref().unwrap();
            match *agg {
                0 | 10 => {
                    let mut sum = 0.;
                    let mut n = 0;
                    for (&value, &enabled) in col.iter().zip(mask) {
                        if enabled && value.is_finite() {
                            sum += value;
                            n += 1;
                        }
                    }
                    group.n = n;
                    group.sum = sum;
                }
                _ => {
                    for (&value, &enabled) in col.iter().zip(mask) {
                        if enabled {
                            group.add("", *agg, Some(value));
                        }
                    }
                }
            }
        }
        true
    }
    pub(super) fn add<'b>(&self, state: &mut Accumulator<'b>, row: &'b [String], index: usize) {
        match self {
            Self::Streaming(m) => m.add(&mut state.sums, row, index),
            Self::Context(_) => state.rows.push(index),
        }
    }
    pub(super) fn finish(
        &self,
        state: &mut Accumulator<'_>,
        level: u8,
    ) -> Result<Option<f64>, String> {
        match self {
            Self::Streaming(m) => Ok(m.finish(&mut state.sums)),
            Self::Context(p) => p.run(&state.rows, level),
        }
    }
}

pub(super) struct Measure {
    fields: Vec<(usize, usize)>,
    code: Vec<Op>,
    cached: Vec<Option<Arc<[f64]>>>,
}
enum Op {
    Constant(f64),
    Field(usize),
    Neg,
    Add,
    Sub,
    Mul,
    Div,
}
struct Parser<'a> {
    rest: &'a str,
    table: &'a Table,
    result: Measure,
}
impl Parser<'_> {
    fn take(&mut self, c: char) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(after) = self.rest.strip_prefix(c) {
            self.rest = after;
            return true;
        }
        false
    }
    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.take(c) {
            Ok(())
        } else {
            Err(if crate::locale::english() {
                format!("Expected “{c}”.")
            } else {
                format!("Zeichen „{c}“ erwartet.")
            })
        }
    }
    fn expr(&mut self, prec: usize, depth: usize) -> Result<(), String> {
        if depth > 24 || self.result.code.len() >= 128 {
            return Err(
                crate::locale::tr("Zu komplexe Kennzahl.", "The measure is too complex.").into(),
            );
        }
        if self.take('(') {
            self.expr(1, depth + 1)?;
            self.expect(')')?;
        } else if self.take('-') || self.take('−') {
            self.expr(3, depth + 1)?;
            self.result.code.push(Op::Neg);
        } else if self
            .rest
            .starts_with(|x: char| x.is_ascii_digit() || x == '.')
        {
            let len = self
                .rest
                .bytes()
                .take_while(|x| x.is_ascii_digit() || *x == b'.')
                .count();
            let x = number(&self.rest[..len]).ok_or(crate::locale::tr(
                "Bitte Dezimalpunkt verwenden.",
                "Use a decimal point.",
            ))?;
            self.rest = &self.rest[len..];
            self.result.code.push(Op::Constant(x));
        } else {
            let len = self
                .rest
                .bytes()
                .take_while(|x| x.is_ascii_alphabetic())
                .count();
            let name = self.rest[..len].to_ascii_uppercase();
            self.rest = &self.rest[len..];
            self.expect('(')?;
            if name == "DIVIDE" {
                self.expr(1, depth + 1)?;
                if !self.take(';') {
                    self.expect(',')?;
                }
                self.expr(1, depth + 1)?;
                self.result.code.push(Op::Div);
            } else {
                let agg = match name.as_str() {
                    "SUM" | "SUMME" => 0,
                    "AVERAGE" | "AVG" | "MITTELWERT" => 1,
                    "COUNTROWS" => 2,
                    "MIN" => 3,
                    "MAX" => 4,
                    "COUNTA" => 5,
                    "MEDIAN" => 6,
                    "STDEV" => 7,
                    "VAR" => 8,
                    "DISTINCTCOUNT" => DAX_DISTINCT,
                    "COUNT" => 10,
                    _ => {
                        return Err(if crate::locale::english() {
                            format!("Unknown function {name}.")
                        } else {
                            format!("Unbekannte Funktion {name}.")
                        })
                    }
                };
                let col = if agg == 2 {
                    0
                } else {
                    self.expect('[')?;
                    let (field, rest) = read_name(self.rest).ok_or(crate::locale::tr(
                        "Spaltenname ohne ]",
                        "Missing ] after column name",
                    ))?;
                    self.rest = rest;
                    self.table
                        .columns
                        .iter()
                        .position(|s| s.to_lowercase() == field.trim().to_lowercase())
                        .ok_or_else(|| {
                            if crate::locale::english() {
                                format!("Missing column [{field}].")
                            } else {
                                format!("Spalte [{field}] fehlt.")
                            }
                        })?
                };
                let pos = if let Some(i) = self.result.fields.iter().position(|x| *x == (col, agg))
                {
                    i
                } else {
                    if self.result.fields.len() >= 12 {
                        return Err(crate::locale::tr(
                            "Höchstens zwölf Aggregationen pro Kennzahl.",
                            "A measure supports up to twelve aggregations.",
                        )
                        .into());
                    }
                    self.result.fields.push((col, agg));
                    self.result.fields.len() - 1
                };
                self.result.code.push(Op::Field(pos));
            }
            self.expect(')')?;
        }
        loop {
            self.rest = self.rest.trim_start();
            let Some(ch) = self.rest.chars().next() else {
                break;
            };
            let (priority, op) = match ch {
                '+' => (1, Op::Add),
                '-' | '−' => (1, Op::Sub),
                '*' | '×' => (2, Op::Mul),
                '/' | '÷' => (2, Op::Div),
                _ => break,
            };
            if priority < prec {
                break;
            }
            self.rest = &self.rest[ch.len_utf8()..];
            self.expr(priority + 1, depth + 1)?;
            self.result.code.push(op);
        }
        Ok(())
    }
}
fn read_name(mut s: &str) -> Option<(String, &str)> {
    let mut name = String::new();
    loop {
        let (part, after) = s.split_once(']')?;
        name.push_str(part);
        if let Some(tail) = after.strip_prefix(']') {
            s = tail;
            name.push(']');
        } else {
            return Some((name, after));
        }
    }
}

impl Measure {
    fn simple(col: usize, agg: usize) -> Self {
        Self {
            fields: vec![(col, agg)],
            code: vec![Op::Field(0)],
            cached: vec![],
        }
    }
    pub(super) fn compile(c: &Chart, t: &Table) -> Result<Self, String> {
        if c.options.mode == SLICER {
            return Ok(Self::simple(0, 2));
        }
        let expr = c.options.measure.trim();
        if expr.is_empty() {
            if c.options.needs_value {
                return Err(crate::locale::tr(
                    "Wertspalte entfernt. Bitte neu zuordnen.",
                    "Value column removed. Assign a new one.",
                )
                .into());
            }
            return Ok(Self::simple(c.y.unwrap_or_default(), c.agg));
        }
        if expr.len() > 4096 {
            return Err(crate::locale::tr("Kennzahl zu lang.", "Measure too long.").into());
        }
        let mut p = Parser {
            rest: expr,
            table: t,
            result: Self {
                fields: vec![],
                code: vec![],
                cached: vec![],
            },
        };
        p.take('=');
        p.expr(1, 0)?;
        if !p.rest.trim().is_empty() {
            return Err(crate::locale::tr(
                "Ausdruck unvollständig. Dezimalpunkt verwenden.",
                "Incomplete expression. Use a decimal point.",
            )
            .into());
        }
        Ok(p.result)
    }
    pub(super) fn prepare(&mut self, table: &Arc<Table>) {
        self.cached = self
            .fields
            .iter()
            .map(|&(col, agg)| {
                if matches!(agg, 2 | 5 | 9 | DAX_DISTINCT) {
                    None
                } else {
                    column_cache::column(table, col)
                }
            })
            .collect();
    }
    pub(super) fn add<'a>(&self, groups: &mut Vec<Group<'a>>, row: &'a [String], index: usize) {
        groups.resize_with(self.fields.len(), Group::default);
        for ((&(col, agg), cached), g) in self.fields.iter().zip(&self.cached).zip(groups) {
            g.add(&row[col], agg, cached.as_ref().map(|v| v[index]));
        }
    }
    pub(super) fn finish(&self, groups: &mut [Group<'_>]) -> Option<f64> {
        if groups.len() != self.fields.len() {
            return None;
        }
        if let [Op::Field(0)] = self.code.as_slice() {
            return groups[0].finish(self.fields[0].1);
        }
        let mut stack: Vec<f64> = Vec::with_capacity(8);
        for instruction in &self.code {
            let v = match instruction {
                Op::Constant(n) => *n,
                Op::Field(i) => groups[*i].finish(self.fields[*i].1)?,
                Op::Neg => -stack.pop()?,
                _ => {
                    let b = stack.pop()?;
                    let a = stack.pop()?;
                    match instruction {
                        Op::Add => a + b,
                        Op::Sub => a - b,
                        Op::Mul => a * b,
                        Op::Div if b != 0. => a / b,
                        _ => return None,
                    }
                }
            };
            if !v.is_finite() {
                return None;
            }
            stack.push(v);
        }
        stack.pop()
    }
}
