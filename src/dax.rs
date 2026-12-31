//! Small, bounded parser for scalar expressions and aggregate context.
//! All expressions are interpreted locally. Unknown functions are rejected.
use super::measure_library::same;
use super::*;
use crate::locale::tr;
#[path = "dax_eval.rs"]
mod eval;
#[path = "dax_tables.rs"]
mod tables;
pub(super) use eval::Program;
use tables::{Shape, Symbol};
#[path = "dax_modifiers.rs"]
mod modifiers;
pub(super) use modifiers::visual_model;

type Res<T> = Result<T, String>;
fn complex() -> String {
    tr(
        "Kennzahl zu komplex oder zu tief verschachtelt.",
        "Measure is too complex or deeply nested.",
    )
    .to_owned()
}
fn invalid() -> String {
    tr(
        "Ausdruck oder Argumente ungültig.",
        "Invalid expression or arguments.",
    )
    .to_owned()
}
#[derive(Clone, Debug, PartialEq)]
enum Token {
    Name(String),
    Quoted(String),
    Field(String),
    Text(String),
    Val(f64),
    Op(&'static str),
    End,
}
fn lex(mut s: &str) -> Res<Vec<Token>> {
    if s.len() > 4096 || s.trim().is_empty() {
        return Err(tr(
            "Formel erforderlich, höchstens 4096 Byte.",
            "Enter an expression up to 4096 bytes.",
        )
        .into());
    }
    let mut tokens = Vec::new();
    s = s.trim().strip_prefix('=').unwrap_or(s.trim());
    while let Some(c) = s.trim_start().chars().next() {
        s = s.trim_start();
        if s.starts_with("//") || s.starts_with("--") {
            s = s.split_once(['\r', '\n']).map_or("", |(_, tail)| tail);
            continue;
        }
        if let Some(comment) = s.strip_prefix("/*") {
            s = comment.split_once("*/").ok_or_else(invalid)?.1;
            continue;
        }
        if tokens.len() >= 384 {
            return Err(complex());
        }
        if c == '[' || c == '"' || c == '\'' {
            let end = if c == '[' { ']' } else { c };
            s = &s[1..];
            let mut word = String::new();
            loop {
                let (head, tail) = s.split_once(end).ok_or_else(invalid)?;
                word.push_str(head);
                if let Some(after) = tail.strip_prefix(end) {
                    word.push(end);
                    s = after;
                } else {
                    s = tail;
                    break;
                }
            }
            tokens.push(match c {
                '[' => Token::Field(word),
                '\'' => Token::Quoted(word),
                _ => Token::Text(word),
            });
        } else if c.is_alphabetic() || c == '_' {
            let len = s
                .find(|c: char| !c.is_alphanumeric() && c != '_' && c != '.')
                .unwrap_or(s.len());
            if s[..len].eq_ignore_ascii_case("IN") {
                tokens.push(Token::Op("IN"));
            } else {
                tokens.push(Token::Name(s[..len].to_string()));
            }
            s = &s[len..];
        } else if c.is_ascii_digit() || c == '.' {
            let len = s
                .bytes()
                .take_while(|c| c.is_ascii_digit() || *c == b'.')
                .count();
            tokens.push(Token::Val(number(&s[..len]).ok_or_else(invalid)?));
            s = &s[len..];
        } else {
            let op = [
                "<>", "!=", "==", ">=", "<=", "&&", "||", "(", ")", "+", "-", "*", "/", "^", "<",
                ">", "=", ";", ",", "−", "×", "÷", "{", "}", "&",
            ]
            .into_iter()
            .find(|op| s.starts_with(op))
            .ok_or_else(invalid)?;
            s = &s[op.len()..];
            tokens.push(Token::Op(match op {
                "," => ";",
                "−" => "-",
                "×" => "*",
                "÷" => "/",
                "!=" => "<>",
                other => other,
            }));
        }
    }
    tokens.push(Token::End);
    Ok(tokens)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Field {
    table: usize,
    col: usize,
}
impl Field {
    fn new(table: usize, col: usize) -> Self {
        Self { table, col }
    }
}
#[derive(Debug)]
enum Node {
    Num(f64),
    Text(String),
    Column(Field),
    Table(usize),
    TableVar(usize, Shape),
    Var(usize),
    Let(Box<Node>, Box<Node>),
    Ref(usize, Box<Node>),
    Call(String, Vec<Node>),
}
impl Book {
    fn is_selector(&self, table: usize) -> bool {
        self.links
            .iter()
            .all(|l| l.inactive || (l.from != table && l.to != table))
    }
}
impl Node {
    // When a dimension-owned measure aggregates a related fact table,
    // apply its filters at fact granularity (including sibling dimensions).
    fn calculation_table(&self, book: &Book, owner: usize) -> usize {
        let target = match self {
            Self::Ref(t, _) => Some(*t),
            Self::Call(op, a)
                if matches!(
                    op.as_str(),
                    "SUM"
                        | "AVERAGE"
                        | "COUNT"
                        | "COUNTA"
                        | "MAX"
                        | "MIN"
                        | "MEDIAN"
                        | "DISTINCTCOUNT"
                        | "STDEV"
                        | "VAR"
                        | "VAR.P"
                        | "STDEV.P"
                        | "GEOMEAN"
                        | "PRODUCT"
                        | "COUNTBLANK"
                        | "DISTINCTCOUNTNOBLANK"
                ) =>
            {
                a.first().and_then(|n| n.col().ok()).map(|f| f.table)
            }
            Self::Call(op, a)
                if matches!(
                    op.as_str(),
                    "SUMX"
                        | "AVERAGEX"
                        | "PRODUCTX"
                        | "MINX"
                        | "MAXX"
                        | "COUNTROWS"
                        | "COUNTX"
                        | "GEOMEANX"
                        | "XIRR"
                        | "XNPV"
                ) =>
            {
                a.first().and_then(|n| n.source().ok())
            }
            _ => None,
        };
        target
            .filter(|&t| t != owner && book.can_group(owner, t))
            .unwrap_or(owner)
    }
    fn bind(&self, book: &Book, table: usize) -> Res<()> {
        let linked = |other: usize| {
            if other == table || book.can_group(table, other) || book.can_group(other, table) {
                Ok(())
            } else {
                Err(tr(
                    "Eine eindeutige Beziehung zwischen den Tabellen ist erforderlich.",
                    "A unique relationship between the tables is required.",
                )
                .to_owned())
            }
        };
        match self {
            Self::Column(field) => linked(field.table)?,
            Self::Table(i) => linked(*i)?,
            Self::TableVar(_, shape) => {
                if let Some(source) = shape.origin {
                    linked(source)?;
                }
            }
            Self::Call(_, a) if self.relationship_filter() => {
                self.relationship_index(book)?;
                for f in &a[..2] {
                    f.col()?;
                }
            }
            Self::Call(op, a)
                if matches!(op.as_str(), "CALCULATE" | "CALCULATETABLE")
                    && a[1..].iter().any(Self::relationship_filter) =>
            {
                let scoped = Self::relationship_model(book, &a[1..])?;
                let local = scoped.as_ref().unwrap_or(book);
                let owner = a[0].calculation_table(local, table);
                for child in a {
                    child.bind(local, owner)?;
                }
            }
            Self::Call(op, a) if op == "CROSSJOIN" => {
                for child in a {
                    child.bind(book, child.independent_origin(table)?)?;
                }
            }
            Self::Call(op, a) if matches!(op.as_str(), "UNION" | "INTERSECT" | "EXCEPT") => {
                a[0].bind(book, table)?;
                for child in &a[1..] {
                    let origin = child.independent_origin(table)?;
                    child.bind(book, origin)?;
                    if op == "UNION"
                        && origin != table
                        && !child
                            .shape()
                            .is_some_and(|s| s.keys.is_some_and(|v| v.is_empty()))
                    {
                        return Err(tr(
                            "Tabellenübergreifendes UNION benötigt SELECTCOLUMNS.",
                            "Use SELECTCOLUMNS for a cross-table UNION.",
                        )
                        .into());
                    }
                }
            }
            Self::Call(op, a) if op == "NETWORKDAYS" && a.len() == 4 => {
                for child in &a[..3] {
                    child.bind(book, table)?;
                }
                a[3].bind(book, a[3].independent_origin(table)?)?;
            }
            Self::Call(op, a) if op == "TREATAS" => {
                let origin = a[0].independent_origin(table)?;
                a[0].bind(book, origin)?;
                for child in &a[1..] {
                    child.bind(book, table)?;
                }
            }
            Self::Call(op, a) if matches!(op.as_str(), "SELECTEDVALUE" | "HASONEVALUE") => {
                let target = a[0].col()?.table;
                if !book.is_selector(target) {
                    linked(target)?;
                }
                for arg in &a[1..] {
                    arg.bind(book, table)?;
                }
            }
            Self::Call(op, a) if op == "LOOKUPVALUE" => {
                let target = a[0].col()?.table;
                for pair in a[1..].as_chunks::<2>().0 {
                    if pair[0].col()?.table != target {
                        return Err(invalid());
                    }
                    pair[1].bind(book, table)?;
                }
                if a.len().is_multiple_of(2) {
                    a.last().ok_or_else(invalid)?.bind(book, table)?;
                }
            }
            Self::Ref(i, expr) => {
                linked(*i)?;
                expr.bind(book, *i)?;
            }
            Self::Let(a, b) => {
                let origin = if a.shape().is_some() {
                    a.independent_origin(table)?
                } else {
                    table
                };
                let owner = if linked(origin).is_err() {
                    origin
                } else {
                    table
                };
                a.bind(book, owner)?;
                b.bind(book, table)?;
            }
            Self::Call(op, a)
                if matches!(
                    op.as_str(),
                    "CALCULATE"
                        | "TOTALYTD"
                        | "TOTALMTD"
                        | "TOTALQTD"
                        | "OPENINGBALANCEMONTH"
                        | "CLOSINGBALANCEMONTH"
                        | "OPENINGBALANCEQUARTER"
                        | "CLOSINGBALANCEQUARTER"
                        | "OPENINGBALANCEYEAR"
                        | "CLOSINGBALANCEYEAR"
                ) =>
            {
                let context = a[0].calculation_table(book, table);
                for child in a {
                    child.bind(book, context)?;
                }
            }
            Self::Call(op, _) if op == "RELATEDTABLE" => {
                let target = self.source()?;
                if target == table {
                    return Err(invalid());
                }
                book.path(table, target)?;
            }
            Self::Call(op, a) if op == "RELATED" => {
                let src = a[0].col()?.table;
                if src == table {
                    return Err(tr(
                        "RELATED benötigt eine verknüpfte Tabelle.",
                        "RELATED requires a related table.",
                    )
                    .into());
                }
                book.path(src, table)?;
            }
            Self::Call(op, a)
                if matches!(
                    op.as_str(),
                    "SUMX"
                        | "PRODUCTX"
                        | "COUNTX"
                        | "GEOMEANX"
                        | "AVERAGEX"
                        | "MINX"
                        | "MAXX"
                        | "MEDIANX"
                        | "PERCENTILEX.INC"
                        | "PERCENTILEX.EXC"
                        | "STDEVX.P"
                        | "STDEVX.S"
                        | "VARX.P"
                        | "VARX.S"
                ) && a.len() >= 2 =>
            {
                a[0].bind(book, table)?;
                a[1].bind(book, a[0].source().unwrap_or(table))?;
                if let Some(p) = a.get(2) {
                    p.bind(book, table)?;
                }
            }
            Self::Call(op, a) if matches!(op.as_str(), "XIRR" | "XNPV") => {
                let src = a[0].source().unwrap_or(table);
                for (i, node) in a.iter().enumerate() {
                    node.bind(book, if matches!(i, 1 | 2) { src } else { table })?;
                }
            }
            Self::Call(op, a) if op == "CONCATENATEX" => {
                let src = a[0].source().unwrap_or(table);
                a[0].bind(book, table)?;
                for (i, n) in a.iter().enumerate().skip(1) {
                    n.bind(book, if i == 2 { table } else { src })?;
                }
            }
            Self::Call(op, a)
                if matches!(
                    op.as_str(),
                    "FILTER"
                        | "ADDCOLUMNS"
                        | "SELECTCOLUMNS"
                        | "SUMMARIZE"
                        | "TOPN"
                        | "CALCULATETABLE"
                ) =>
            {
                let src = self.source().unwrap_or(table);
                linked(src)?;
                let k = usize::from(op == "TOPN");
                if k == 1 {
                    a[0].bind(book, table)?;
                }
                a[k].bind(book, table)?;
                for child in &a[k + 1..] {
                    child.bind(book, src)?;
                }
            }
            Self::Call(_, a) => {
                for child in a {
                    child.bind(book, table)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn source(&self) -> Res<usize> {
        match self {
            Self::Table(t) => Ok(*t),
            Self::TableVar(_, shape) => shape.origin.ok_or_else(invalid),
            Self::Call(op, a)
                if matches!(
                    op.as_str(),
                    "FILTER"
                        | "RELATEDTABLE"
                        | "ADDCOLUMNS"
                        | "SELECTCOLUMNS"
                        | "CALCULATETABLE"
                        | "SUMMARIZE"
                        | "ALL"
                        | "ALLSELECTED"
                ) =>
            {
                a.first().ok_or_else(invalid)?.source()
            }
            Self::Call(op, a) if op == "TOPN" => a.get(1).ok_or_else(invalid)?.source(),
            Self::Call(op, a)
                if matches!(op.as_str(), "UNION" | "INTERSECT" | "EXCEPT" | "DISTINCT") =>
            {
                a.first().ok_or_else(invalid)?.source()
            }
            _ => Err(invalid()),
        }
    }
    fn independent_origin(&self, fallback: usize) -> Res<usize> {
        let shape = self.shape().ok_or_else(invalid)?;
        Ok(shape
            .origin
            .or_else(|| shape.keys.as_ref()?.first().map(|f| f.table))
            .unwrap_or(fallback))
    }
    fn col(&self) -> Res<Field> {
        if let Self::Column(i) = self {
            Ok(*i)
        } else {
            Err(tr("Spaltenverweis erwartet.", "Expected a column reference.").into())
        }
    }
    fn check(&self, row: bool, depth: usize) -> Res<()> {
        if depth > 40 {
            return Err(complex());
        }
        match self {
            Self::Num(_) | Self::Text(_) | Self::Var(_) => Ok(()),
            Self::Column(_) if row => Ok(()),
            Self::Column(_) => Err(tr(
                "Spalte benötigt eine Aggregation oder Zeilenfunktion.",
                "A column needs an aggregation or row iterator.",
            )
            .into()),
            Self::Table(_) | Self::TableVar(_, _) => Err(invalid()),
            Self::Ref(_, expr) => expr.check(false, depth + 1),
            Self::Let(value, body) => {
                if value.shape().is_some() {
                    value.table_check(depth + 1)?;
                } else {
                    value.check(row, depth + 1)?;
                }
                body.check(row, depth + 1)
            }
            Self::Call(op, args) => {
                let n = args.len();
                let mut start = 0;
                match op.as_str() {
                    "MAX" | "MIN" if n == 2 => {}
                    "SUM"
                    | "AVERAGE"
                    | "COUNT"
                    | "COUNTA"
                    | "MIN"
                    | "MAX"
                    | "MEDIAN"
                    | "COUNTBLANK"
                    | "DISTINCTCOUNTNOBLANK"
                    | "PRODUCT"
                    | "GEOMEAN"
                    | "VAR.P"
                    | "STDEV.P"
                    | "DISTINCTCOUNT"
                    | "VAR"
                    | "STDEV"
                    | "SELECTEDVALUE"
                    | "HASONEVALUE" => {
                        if n != 1 && !(op == "SELECTEDVALUE" && n == 2) {
                            return Err(invalid());
                        }
                        args[0].col()?;
                        start = 1;
                    }
                    "ISFILTERED" | "ISCROSSFILTERED" | "ISINSCOPE" | "HASONEFILTER" if n == 1 => {
                        args[0].col()?;
                        return Ok(());
                    }
                    "FIRSTDATE" | "LASTDATE" | "STARTOFMONTH" | "STARTOFQUARTER"
                    | "STARTOFYEAR" | "ENDOFMONTH" | "ENDOFQUARTER" | "ENDOFYEAR"
                        if n == 1 =>
                    {
                        args[0].col()?;
                        return Ok(());
                    }
                    "PERCENTILE.INC" | "PERCENTILE.EXC" if n == 2 => {
                        args[0].col()?;
                        return args[1].check(false, depth + 1);
                    }
                    "PERCENTILEX.INC" | "PERCENTILEX.EXC" if n == 3 => {
                        args[0].table_check(depth + 1)?;
                        args[1].check(true, depth + 1)?;
                        return args[2].check(false, depth + 1);
                    }
                    "MEDIANX" | "VARX.S" | "VARX.P" | "STDEVX.P" | "STDEVX.S" if n == 2 => {
                        args[0].table_check(depth + 1)?;
                        return args[1].check(true, depth + 1);
                    }
                    "LOOKUPVALUE" if n >= 3 => {
                        args[0].col()?;
                        for pair in args[1..].as_chunks::<2>().0 {
                            pair[0].col()?;
                            pair[1].check(row, depth + 1)?;
                        }
                        if n.is_multiple_of(2) {
                            args[n - 1].check(row, depth + 1)?;
                        }
                        return Ok(());
                    }
                    "ISEMPTY" if n == 1 => return args[0].table_check(depth + 1),
                    "CONTAINS" if (3..=65).contains(&n) && n % 2 == 1 => {
                        args[0].table_check(depth + 1)?;
                        let shape = args[0].shape().ok_or_else(invalid)?;
                        for pair in args[1..].as_chunks::<2>().0 {
                            let key = pair[0].col()?;
                            if shape.keys.as_ref().is_some_and(|keys| !keys.contains(&key)) {
                                return Err(invalid());
                            }
                            pair[1].check(row, depth + 1)?;
                        }
                        return Ok(());
                    }
                    "CONTAINSROW" if (2..=33).contains(&n) => {
                        args[0].table_check(depth + 1)?;
                        let shape = args[0].shape().ok_or_else(invalid)?;
                        if let Some(keys) = shape.keys {
                            if keys.len() + shape.names.len() != n - 1 {
                                return Err(invalid());
                            }
                        }
                        start = 1;
                    }
                    "IN" if (2..=128).contains(&n) => {}
                    "FIRSTNONBLANK" | "LASTNONBLANK" | "FIRSTNONBLANKVALUE"
                    | "LASTNONBLANKVALUE"
                        if n == 2 =>
                    {
                        args[0].col()?;
                        return args[1].check(false, depth + 1);
                    }
                    "XIRR" | "XNPV"
                        if (op == "XIRR" && (3..=5).contains(&n)) || (op == "XNPV" && n == 4) =>
                    {
                        args[0].table_check(depth + 1)?;
                        args[1].check(true, depth + 1)?;
                        args[2].check(true, depth + 1)?;
                        for node in &args[3..] {
                            node.check(false, depth + 1)?;
                        }
                        return Ok(());
                    }
                    "GEOMEANX" if n == 2 => {
                        args[0].table_check(depth + 1)?;
                        return args[1].check(true, depth + 1);
                    }
                    "COUNTROWS" if n == 0 => {}
                    "COUNTROWS" if n == 1 => return args[0].table_check(depth + 1),
                    "SUMX" | "PRODUCTX" | "AVERAGEX" | "MINX" | "MAXX" | "COUNTX"
                        if (1..=2).contains(&n) =>
                    {
                        if n == 2 {
                            args[0].table_check(depth + 1)?;
                        }
                        return args[n - 1].check(true, depth + 1);
                    }
                    "CALCULATE" if n >= 1 => {
                        args[0].check(false, depth + 1)?;
                        Self::check_filters(&args[1..], depth + 1)?;
                        return Ok(());
                    }
                    "TOTALYTD"
                        if (3..=4).contains(&n) && matches!(args.last(), Some(Node::Text(_))) =>
                    {
                        args[1].col()?;
                        args[n - 1].year_end()?;
                        Self::check_filters(&args[2..n - 1], depth + 1)?;
                        return args[0].check(false, depth + 1);
                    }
                    "TOTALYTD"
                    | "TOTALMTD"
                    | "TOTALQTD"
                    | "OPENINGBALANCEMONTH"
                    | "CLOSINGBALANCEMONTH"
                    | "OPENINGBALANCEQUARTER"
                    | "CLOSINGBALANCEQUARTER"
                    | "OPENINGBALANCEYEAR"
                    | "CLOSINGBALANCEYEAR"
                        if (2..=3).contains(&n) =>
                    {
                        args[1].col()?;
                        if matches!(args.get(2), Some(Node::Text(_))) {
                            return Err(invalid());
                        }
                        Self::check_filters(&args[2..], depth + 1)?;
                        return args[0].check(false, depth + 1);
                    }
                    "RELATED" if row && n == 1 => {
                        args[0].col()?;
                        return Ok(());
                    }
                    "RANKX" if (2..=5).contains(&n) => {
                        args[0].table_check(depth + 1)?;
                        args[1].check(true, depth + 1)?;
                        if n >= 3 {
                            args[2].check(row, depth + 1)?;
                        }
                        if n >= 4
                            && !matches!(&args[3], Self::Num(0. | 1.))
                            && !matches!(&args[3],Self::Text(t) if matches!(t.to_ascii_uppercase().as_str(),"ASC"|"DESC"))
                        {
                            return Err(invalid());
                        }
                        if n >= 5
                            && !matches!(&args[4],Self::Text(t) if matches!(t.to_ascii_uppercase().as_str(),"DENSE"|"SKIP"))
                        {
                            return Err(invalid());
                        }
                        return Ok(());
                    }
                    "DATEDIFF"
                        if n == 3
                            && matches!(&args[2],Self::Text(t) if matches!(t.to_ascii_uppercase().as_str(),"DAY"|"WEEK"|"MONTH"|"QUARTER"|"YEAR")) =>
                        {}
                    "WEEKDAY" | "WEEKNUM" if (1..=2).contains(&n) => {}
                    "DATEVALUE" if n == 1 => {}
                    "DATE" if n == 3 => {}
                    "NETWORKDAYS" if (2..=4).contains(&n) => {
                        if n == 4 {
                            args[3].table_check(depth + 1)?;
                        }
                        for e in args.iter().take(3) {
                            e.check(row, depth + 1)?;
                        }
                        return Ok(());
                    }
                    "TRUNC" | "LOG" if (1..=2).contains(&n) => {}
                    "PMT" | "PV" | "FV" | "NPER" if (3..=5).contains(&n) => {}
                    "QUOTIENT" | "MROUND" | "CEILING" | "FLOOR" if n == 2 => {}
                    "EDATE" | "EOMONTH" if n == 2 => {}
                    "IF" | "DIVIDE" if (2..=3).contains(&n) => {}
                    "SWITCH" if n >= 3 => {}
                    "COALESCE" if n >= 2 => {}
                    "BLANK" | "TRUE" | "FALSE" if n == 0 => {}
                    "CONCATENATEX" if (2..=19).contains(&n) => {
                        args[0].table_check(depth + 1)?;
                        args[1].check(true, depth + 1)?;
                        if let Some(separator) = args.get(2) {
                            separator.check(row, depth + 1)?;
                            Self::check_order(&args[3..], depth)?;
                        }
                        return Ok(());
                    }
                    "LEFT" | "RIGHT" if (1..=2).contains(&n) => {}
                    "MID" if n == 3 => {}
                    "SUBSTITUTE" if (3..=4).contains(&n) => {}
                    "REPLACE" if n == 4 => {}
                    "FIND" | "SEARCH" if (2..=4).contains(&n) => {}
                    "LOWER" | "UPPER" | "TRIM" | "VALUE" | "UNICHAR" | "UNICODE" | "ISTEXT"
                    | "ISNUMBER" | "ISNONTEXT"
                        if n == 1 => {}
                    "CONTAINSSTRINGEXACT" | "EXACT" | "CONCATENATE" | "&" | "REPT" if n == 2 => {}
                    "ABS" | "ISBLANK" | "NOT" | "NEG" | "YEAR" | "MONTH" | "DAY" | "INT"
                    | "SQRT" | "KEEPFILTERS" | "QUARTER" | "SIGN" | "EXP" | "LN" | "LOG10"
                    | "LEN"
                        if n == 1 => {}
                    "+" | "-" | "*" | "/" | "^" | "=" | "==" | "<>" | "<" | ">" | ">=" | "<="
                    | "&&" | "||" | "AND" | "OR" | "POWER" | "ROUND" | "IFERROR" | "MOD"
                    | "ROUNDUP" | "ROUNDDOWN" | "CONTAINSSTRING"
                        if n == 2 => {}
                    _ => {
                        return Err(format!(
                            "{} · {op}",
                            tr(
                                "Unbekannte Funktion oder falsche Argumentzahl",
                                "Unknown function or wrong number of arguments"
                            )
                        ))
                    }
                }
                for arg in &args[start..] {
                    arg.check(row, depth + 1)?;
                }
                Ok(())
            }
        }
    }
}
struct Compiler<'a> {
    book: &'a Book,
    table: usize,
    stack: Vec<usize>,
    fuel: usize,
}
struct Parser<'a, 'b> {
    context: &'b mut Compiler<'a>,
    input: std::vec::IntoIter<Token>,
    vars: Vec<Symbol>,
}
impl Compiler<'_> {
    fn parse(&mut self, s: &str, depth: usize) -> Res<Node> {
        let tokens = lex(s)?;
        self.fuel = self.fuel.checked_sub(tokens.len()).ok_or_else(complex)?;
        let mut p = Parser {
            context: self,
            input: tokens.into_iter(),
            vars: vec![],
        };
        let node = p.expr(1, depth)?;
        if p.peek() != &Token::End {
            return Err(invalid());
        }
        Ok(node)
    }
    fn field(&mut self, table: usize, name: &str, depth: usize) -> Res<Node> {
        if let Some(col) = self.book.tables[table]
            .columns
            .iter()
            .position(|c| same(c, name))
        {
            return Ok(Node::Column(Field::new(table, col)));
        }
        let (i, m) = self
            .book
            .measures
            .iter()
            .enumerate()
            .find(|(_, m)| m.table == table && same(&m.name, name))
            .ok_or_else(|| format!("{} [{name}]", tr("Unbekanntes Feld", "Unknown field")))?;
        if self.stack.contains(&i) {
            return Err(format!(
                "{} [{name}]",
                tr("Zyklischer Bezug", "Circular reference")
            ));
        }
        self.stack.push(i);
        let owner = std::mem::replace(&mut self.table, table);
        let expr = self.parse(&m.expression, depth + 1)?;
        self.table = owner;
        self.stack.pop();
        Ok(Node::Ref(table, Box::new(expr)))
    }
}
impl Parser<'_, '_> {
    fn peek(&self) -> &Token {
        self.input.as_slice().first().unwrap_or(&Token::End)
    }
    fn eat(&mut self, s: &'static str) -> bool {
        if self.peek() == &Token::Op(s) {
            self.input.next();
            true
        } else {
            false
        }
    }
    fn word(&self, s: &str) -> bool {
        matches!(self.peek(),Token::Name(name) if name.eq_ignore_ascii_case(s))
    }
    fn expr(&mut self, minimum: usize, depth: usize) -> Res<Node> {
        if depth > 24 {
            return Err(complex());
        }
        let mut node = match self.input.next().ok_or_else(invalid)? {
            Token::Val(n) => Node::Num(n),
            Token::Text(s) => Node::Text(s),
            Token::Name(name)
                if name.eq_ignore_ascii_case("DT") && matches!(self.peek(), Token::Text(_)) =>
            {
                let Some(Token::Text(s)) = self.input.next() else {
                    return Err(invalid());
                };
                Node::Call("DATEVALUE".into(), vec![Node::Text(s)])
            }
            Token::Field(field) => {
                if let Some(i) = self
                    .vars
                    .iter()
                    .rposition(|v| v.alias && same(&v.name, &field))
                {
                    Node::Var(i)
                } else {
                    self.context.field(self.context.table, &field, depth)?
                }
            }
            Token::Op("{") => {
                let mut values = Vec::new();
                loop {
                    values.push(self.expr(1, depth + 1)?);
                    if self.eat("}") {
                        break;
                    }
                    if !self.eat(";") {
                        return Err(invalid());
                    }
                }
                Node::Call("{}".into(), values)
            }
            Token::Op("(") => {
                let x = self.expr(1, depth + 1)?;
                if !self.eat(")") {
                    return Err(invalid());
                }
                x
            }
            Token::Op("-") => Node::Call("NEG".into(), vec![self.expr(8, depth + 1)?]),
            Token::Op("+") => self.expr(8, depth + 1)?,
            Token::Name(name)
                if name.eq_ignore_ascii_case("VAR") && self.peek() != &Token::Op("(") =>
            {
                let Some(Token::Name(id)) = self.input.next() else {
                    return Err(invalid());
                };
                if !self.eat("=") {
                    return Err(invalid());
                }
                let value = self.expr(1, depth + 1)?;
                self.vars.push(Symbol {
                    name: id,
                    alias: false,
                    shape: value.shape(),
                });
                if self.word("RETURN") {
                    self.input.next();
                } else if !self.word("VAR") {
                    return Err(invalid());
                }
                let body = self.expr(1, depth + 1)?;
                self.vars.pop();
                Node::Let(Box::new(value), Box::new(body))
            }
            Token::Name(name) if self.eat("(") => {
                let mark = self.vars.len();
                let mut args = vec![];
                if !self.eat(")") {
                    loop {
                        if ((args.len() == 3 && name.eq_ignore_ascii_case("XIRR"))
                            || (args.len() == 2 && name.eq_ignore_ascii_case("RANKX")))
                            && self.peek() == &Token::Op(";")
                        {
                            args.push(Node::Call("BLANK".to_string(), vec![]));
                        } else {
                            args.push(self.expr(1, depth + 1)?);
                        }
                        if self.eat(")") {
                            break;
                        }
                        if !self.eat(";") {
                            return Err(invalid());
                        }
                        if args.len() == 2
                            && (name.eq_ignore_ascii_case("RANKX")
                                || name.eq_ignore_ascii_case("CONCATENATEX"))
                        {
                            self.vars.truncate(mark);
                        }
                        if args.len() == 3
                            && (name.eq_ignore_ascii_case("XIRR")
                                || name.eq_ignore_ascii_case("XNPV"))
                        {
                            self.vars.truncate(mark);
                        }
                        let source_arg = match name.to_ascii_uppercase().as_str() {
                            "XIRR" | "XNPV" | "COUNTAX" | "GEOMEANX" => 1,
                            "TOPN" => 2,
                            "SUMX" | "PRODUCTX" | "COUNTX" | "MAXX" | "MINX" | "AVERAGEX"
                            | "MEDIANX" | "PERCENTILEX.INC" | "PERCENTILEX.EXC" | "STDEVX.P"
                            | "STDEVX.S" | "VARX.P" | "VARX.S" | "FILTER" | "ADDCOLUMNS"
                            | "SELECTCOLUMNS" | "RANKX" | "CONCATENATEX" => 1,
                            _ => 0,
                        };
                        if args.len() == source_arg
                            || (args.len() == 3 && name.eq_ignore_ascii_case("CONCATENATEX"))
                        {
                            if let Some(shape) =
                                args.get(source_arg.saturating_sub(1)).and_then(Node::shape)
                            {
                                for key in shape.names {
                                    self.vars.push(Symbol {
                                        name: key,
                                        alias: true,
                                        shape: None,
                                    });
                                }
                            }
                        }
                    }
                }
                self.vars.truncate(mark);
                let op = match name.to_ascii_uppercase().as_str() {
                    "AVG" | "MITTELWERT" => "AVERAGE".into(),
                    "COUNTAX" => "COUNTX".into(),
                    "SUMME" => "SUM".into(),
                    "WENN" => "IF".into(),
                    "STDEV.S" => "STDEV".into(),
                    "VAR.S" => "VAR".into(),
                    s => s.to_owned(),
                };
                Node::Call(op, args)
            }
            Token::Name(name) | Token::Quoted(name) => {
                if let Some(i) = self
                    .vars
                    .iter()
                    .rposition(|v| !v.alias && same(&v.name, &name))
                {
                    if let Some(shape) = &self.vars[i].shape {
                        Node::TableVar(i, shape.clone())
                    } else {
                        Node::Var(i)
                    }
                } else if let Some(tab) = self
                    .context
                    .book
                    .tables
                    .iter()
                    .position(|t| same(&name, &t.name))
                {
                    if self
                        .context
                        .book
                        .tables
                        .iter()
                        .skip(tab + 1)
                        .any(|t| same(&name, &t.name))
                    {
                        return Err(
                            tr("Tabellenname nicht eindeutig.", "Ambiguous table name.").into()
                        );
                    }
                    if let Token::Field(field) = self.peek().clone() {
                        self.input.next();
                        self.context.field(tab, &field, depth)?
                    } else {
                        Node::Table(tab)
                    }
                } else if matches!(
                    name.to_ascii_uppercase().as_str(),
                    "YEAR"
                        | "QUARTER"
                        | "MONTH"
                        | "DAY"
                        | "WEEK"
                        | "DENSE"
                        | "SKIP"
                        | "ASC"
                        | "DESC"
                        | "BOTH"
                        | "ONEWAY"
                        | "NONE"
                ) {
                    Node::Text(name.to_ascii_uppercase())
                } else {
                    return Err(format!(
                        "{} · {name}",
                        tr("Unbekannter Name", "Unknown name")
                    ));
                }
            }
            _ => return Err(invalid()),
        };
        while let Token::Op(op) = *self.peek() {
            let prec = match op {
                "||" => 1,
                "&&" => 2,
                "=" | "==" | "<>" | "<" | ">" | "<=" | ">=" | "IN" => 3,
                "&" => 4,
                "+" | "-" => 5,
                "*" | "/" => 6,
                "^" => 7,
                _ => break,
            };
            if prec < minimum {
                break;
            }
            self.input.next();
            if op == "IN" {
                if self.eat("{") {
                    let mut members = vec![node];
                    loop {
                        members.push(self.expr(1, depth + 1)?);
                        if self.eat("}") {
                            break;
                        }
                        if !self.eat(";") {
                            return Err(invalid());
                        }
                    }
                    node = Node::Call("IN".into(), members);
                } else {
                    node = Node::Call(
                        "CONTAINSROW".into(),
                        vec![self.expr(prec + 1, depth + 1)?, node],
                    );
                }
                continue;
            }
            let right = self.expr(prec + usize::from(op != "^"), depth + 1)?;
            node = Node::Call(op.to_owned(), vec![node, right]);
        }
        Ok(node)
    }
}
fn compile(book: &Book, table: usize, expr: &str) -> Res<Node> {
    let mut ctx = Compiler {
        book,
        table,
        stack: vec![],
        fuel: 1536,
    };
    let root = ctx.parse(expr, 0)?;
    root.check(false, 0)?;
    root.bind(book, table)?;
    Ok(root)
}
pub(super) fn check(book: &Book, table: usize, expr: &str) -> Res<()> {
    compile(book, table, expr).map(|_| ())
}
