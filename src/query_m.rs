//! Restricted M parser. The lexer produces data tokens. A closed list of table
//! operations is translated directly into native query steps. No runtime, dynamic
//! evaluation, file location, credential or connector is part of this grammar.
use super::{etl::*, *};
#[path = "query_m_analytics.rs"]
pub(super) mod analytics;
#[path = "query_m_branches.rs"]
pub(super) mod branches;
#[path = "query_m_convert.rs"]
pub(super) mod convert;
#[path = "query_m_extract.rs"]
pub(super) mod extract;
#[path = "query_m_local.rs"]
mod local;
#[path = "query_m_parameters.rs"]
mod parameters;
pub(super) fn slots(source: &str) -> Vec<(String, std::ops::Range<usize>)> {
    lex(source)
        .map(|tokens| parameters::slots(&tokens))
        .unwrap_or_default()
}
#[path = "query_m_shape.rs"]
pub(super) mod shape;
#[path = "query_m_value.rs"]
pub(super) mod value;

pub(super) const MAX_BYTES: usize = 256 * 1024;
#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Word,
    Name,
    Text,
    Punctuation,
    Number,
}
#[derive(Clone)]
struct Token {
    kind: TokenKind,
    value: String,
    line: usize,
    span: std::ops::Range<usize>,
}
fn error_at(line: usize, detail: impl std::fmt::Display) -> String {
    format!("{} {line} · {detail}", tr("Zeile", "Line"))
}
fn limit() -> &'static str {
    tr(
        "Das M-Skript ist zu lang oder zu komplex.",
        "M script is too long or complex.",
    )
}
fn lex(src: &str) -> Res<Vec<Token>> {
    if src.len() > MAX_BYTES {
        return Err(limit().into());
    }
    let mut tokens = Vec::new();
    let mut rest = src.trim_start_matches('\u{feff}');
    let mut line = 1;
    while let Some(c) = rest.chars().next() {
        if c.is_whitespace() {
            line += usize::from(c == '\n');
            rest = &rest[c.len_utf8()..];
            continue;
        }
        if rest.starts_with("//") {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("/*") {
            let (body, next) = after.split_once("*/").ok_or_else(|| {
                error_at(
                    line,
                    tr("Kommentar nicht abgeschlossen.", "Unclosed comment."),
                )
            })?;
            line += body.matches('\n').count();
            rest = next;
            continue;
        }
        let start = line;
        let offset = src.len() - rest.len();
        let (kind, value) = if c == '"' || rest.starts_with("#\"") {
            let kind = if c == '#' {
                TokenKind::Name
            } else {
                TokenKind::Text
            };
            rest = &rest[if c == '#' { 2 } else { 1 }..];
            let mut s = String::new();
            loop {
                let Some(ch) = rest.chars().next() else {
                    return Err(error_at(
                        line,
                        tr(
                            "Anführungszeichen nicht geschlossen.",
                            "Unclosed quotation mark.",
                        ),
                    ));
                };
                rest = &rest[ch.len_utf8()..];
                if ch == '"' {
                    if let Some(n) = rest.strip_prefix('"') {
                        rest = n;
                        s.push('"');
                        continue;
                    }
                    break;
                }
                if ch == '#' && rest.starts_with('(') {
                    let (codes, next) = rest[1..].split_once(')').ok_or_else(|| {
                        error_at(
                            line,
                            tr("Ungültige Escape-Sequenz.", "Invalid escape sequence."),
                        )
                    })?;
                    for code in codes.split(',') {
                        s.push(match code {
                            "lf" => '\n',
                            "cr" => '\r',
                            "tab" => '\t',
                            "#" => '#',
                            value if value.len() == 4 || value.len() == 8 => {
                                u32::from_str_radix(value, 16)
                                    .ok()
                                    .and_then(char::from_u32)
                                    .ok_or_else(|| {
                                        error_at(
                                            line,
                                            tr("Ungültiges Zeichen.", "Invalid character."),
                                        )
                                    })?
                            }
                            _ => {
                                return Err(error_at(
                                    line,
                                    tr("Unbekannte Escape-Sequenz.", "Unknown escape sequence."),
                                ))
                            }
                        });
                    }
                    rest = next;
                } else {
                    line += usize::from(ch == '\n');
                    s.push(ch);
                }
            }
            (kind, s)
        } else if rest.starts_with("#date(") {
            rest = &rest[5..];
            (TokenKind::Word, "#date".into())
        } else if c.is_alphabetic() || c == '_' {
            let end = rest
                .find(|x: char| !(x.is_alphanumeric() || x == '_' || x == '.'))
                .unwrap_or(rest.len());
            let v = rest[..end].to_owned();
            rest = &rest[end..];
            (TokenKind::Word, v)
        } else if c.is_ascii_digit() || c == '.' {
            let end = rest
                .find(|x: char| !x.is_ascii_digit() && x != '.')
                .unwrap_or(rest.len());
            let mut n = end;
            if rest[n..].starts_with(['e', 'E']) {
                n += 1;
                if rest[n..].starts_with(['+', '-']) {
                    n += 1;
                }
                n += rest[n..].bytes().take_while(u8::is_ascii_digit).count();
            }
            let v = &rest[..n];
            if !v.parse::<f64>().is_ok_and(f64::is_finite) {
                return Err(error_at(line, tr("Ungültige Zahl.", "Invalid number.")));
            }
            rest = &rest[n..];
            (TokenKind::Number, v.to_owned())
        } else if "()[],{}=+-*/<>&".contains(c) {
            let n = if rest.starts_with(">=") || rest.starts_with("<=") || rest.starts_with("<>") {
                2
            } else {
                1
            };
            let v = rest[..n].to_owned();
            rest = &rest[n..];
            (TokenKind::Punctuation, v)
        } else {
            return Err(error_at(
                line,
                format!(
                    "{} {c}",
                    tr("Nicht unterstütztes Zeichen", "Unsupported character")
                ),
            ));
        };
        tokens.push(Token {
            kind,
            value,
            line: start,
            span: offset..(src.len() - rest.len()),
        });
        if tokens.len() > 32_768 {
            return Err(limit().into());
        }
    }
    Ok(tokens)
}

struct Parser {
    base: String,
    block_start: usize,
    fused: HashSet<String>,
    tokens: Vec<Token>,
    pos: usize,
    steps: Vec<Step>,
}
impl Parser {
    fn line(&self) -> usize {
        self.tokens
            .get(self.pos)
            .or_else(|| self.tokens.last())
            .map_or(1, |t| t.line)
    }
    fn err(&self, s: &str) -> String {
        error_at(self.line(), s)
    }
    fn peek(&self) -> &str {
        self.tokens
            .get(self.pos)
            .filter(|t| matches!(t.kind, TokenKind::Punctuation | TokenKind::Word))
            .map_or("", |t| &t.value)
    }
    fn kind(&self) -> Option<TokenKind> {
        self.tokens.get(self.pos).map(|t| t.kind)
    }
    fn take(&mut self, s: &str) -> bool {
        if self.peek() == s {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> Res<()> {
        if self.take(s) {
            Ok(())
        } else {
            Err(self.err(&format!("{} „{s}“", tr("Erwartet", "Expected"))))
        }
    }
    fn read(&mut self) -> Res<String> {
        let value = self
            .tokens
            .get(self.pos)
            .ok_or_else(|| self.err(tr("Unerwartetes Skriptende.", "Unexpected end of script.")))?
            .value
            .clone();
        self.pos += 1;
        Ok(value)
    }
    fn name(&mut self) -> Res<String> {
        if matches!(self.kind(), Some(TokenKind::Word | TokenKind::Name)) {
            self.read()
        } else {
            Err(self.err(tr("Name erwartet.", "Expected a name.")))
        }
    }
    fn text(&mut self) -> Res<String> {
        if self.kind() == Some(TokenKind::Text) {
            self.read()
        } else {
            Err(self.err(tr(
                "Text in Anführungszeichen erwartet.",
                "Expected quoted text.",
            )))
        }
    }
    fn field(&mut self) -> Res<String> {
        self.expect("[")?;
        let mut name = self.name()?;
        while self.kind() == Some(TokenKind::Word) {
            name.push(' ');
            name.push_str(&self.name()?);
        }
        self.expect("]")?;
        Ok(name)
    }
    fn number(&mut self) -> Res<String> {
        let neg = self.take("-");
        if self.kind() != Some(TokenKind::Number) {
            return Err(self.err(tr("Zahl erwartet.", "Expected a number.")));
        }
        let n = self.read()?;
        Ok(if neg { format!("-{n}") } else { n })
    }
    fn int(&mut self) -> Res<i64> {
        self.number()?
            .parse()
            .map_err(|_| self.err(tr("Ganzzahl erwartet.", "Expected an integer.")))
    }
    fn names(&mut self) -> Res<Vec<String>> {
        if !self.take("{") {
            return Ok(vec![self.text()?]);
        }
        let mut names = vec![];
        if !self.take("}") {
            loop {
                names.push(self.text()?);
                if self.take("}") {
                    break;
                }
                self.expect(",")?;
            }
        }
        Ok(names)
    }
    fn emit(&mut self, s: Step) -> Res<()> {
        if self.steps.len() >= MAX_STEPS {
            return Err(self.err(limit()));
        }
        self.steps.push(s);
        Ok(())
    }
    fn extra(&mut self, op: Transform) -> Res<()> {
        self.emit(Step::Transform(op))
    }
    fn data_type(&mut self) -> Res<ColumnType> {
        self.take("type");
        self.take("nullable");
        let s = self.name()?;
        match s.as_str() {
            "text" | "Text.Type" => Ok(ColumnType::Text),
            "number" | "Number.Type" => Ok(ColumnType::Number),
            "Int64.Type" => Ok(ColumnType::Integer),
            "logical" | "Logical.Type" => Ok(ColumnType::Logical),
            "date" | "Date.Type" => Ok(ColumnType::Date),
            _ => Err(self.err(&format!(
                "{} {s}",
                tr("Nicht unterstützter Datentyp", "Unsupported data type")
            ))),
        }
    }
    fn simple_condition(&mut self) -> Res<()> {
        {
            let field = self.field()?;
            if !matches!(self.peek(), "=" | "<>" | "<" | ">" | ">=" | "<=") {
                return Err(self.err(tr(
                    "Vergleichsoperator erwartet.",
                    "Expected a comparison operator.",
                )));
            }
            let cmp = self.read()?;
            if self.take("null") {
                let condition = match cmp.as_str() {
                    "=" => Condition::Blank,
                    "<>" => Condition::Present,
                    _ => {
                        return Err(self.err(tr(
                            "Für null nur = oder <> verwenden.",
                            "Use = or <> with null.",
                        )))
                    }
                };
                self.extra(Transform::Test {
                    field,
                    condition,
                    value: String::new(),
                })?;
            } else if self.kind() == Some(TokenKind::Text) {
                let term = self.text()?;
                let op = match cmp.as_str() {
                    "=" => 0,
                    "<>" => 4,
                    _ => {
                        return Err(self.err(tr(
                            "Für Text nur = oder <> verwenden.",
                            "Use = or <> with text.",
                        )))
                    }
                };
                self.emit(Step::Keep { field, term, op })?;
            } else {
                let term = self.number()?;
                if matches!(cmp.as_str(), ">=" | "<=") {
                    let condition = if cmp == ">=" {
                        Condition::AtLeast
                    } else {
                        Condition::AtMost
                    };
                    self.extra(Transform::Test {
                        field,
                        condition,
                        value: term,
                    })?;
                } else {
                    let op = match cmp.as_str() {
                        ">" => 2,
                        "<" => 3,
                        "=" => 11,
                        "<>" => 12,
                        _ => {
                            return Err(self.err(tr(
                                "Vergleich nicht unterstützt.",
                                "Unsupported comparison.",
                            )))
                        }
                    };
                    self.emit(Step::Keep { field, term, op })?;
                }
            }
        }
        Ok(())
    }
    fn calculation(&mut self) -> Res<String> {
        let mut expr = String::new();
        let mut depth = 0;
        while self.pos < self.tokens.len() {
            if depth == 0 && matches!(self.peek(), "," | ")" | "else") {
                break;
            }
            if self.peek() == "[" {
                let name = self.field()?;
                expr.push_str(&format!("[{}]", name.replace(']', "]]")));
            } else {
                let kind = self.kind();
                let token = self.read()?;
                if matches!(kind, Some(TokenKind::Text | TokenKind::Name)) {
                    return Err(self.err(tr(
                        "Numerischer Ausdruck erwartet.",
                        "Expected a numeric expression.",
                    )));
                }
                let s = match token.as_str() {
                    "(" => {
                        depth += 1;
                        "("
                    }
                    ")" => {
                        depth -= 1;
                        ")"
                    }
                    "," => ";",
                    "+" | "-" | "*" | "/" => &token,
                    "Number.Round" => "ROUND",
                    "Number.Abs" => "ABS",
                    "Date.Year" => "YEAR",
                    "Date.Month" => "MONTH",
                    "Date.Day" => "DAY",
                    "Date.QuarterOfYear" => "QUARTER",
                    _ if kind == Some(TokenKind::Number) => &token,
                    _ => {
                        return Err(self.err(&format!(
                            "{} {token}",
                            tr("Nicht unterstützter Ausdruck", "Unsupported expression")
                        )))
                    }
                };
                expr.push_str(s);
            }
            expr.push(' ');
            if expr.len() > 2048 {
                return Err(self.err(limit()));
            }
        }
        if depth != 0 || expr.trim().is_empty() {
            return Err(self.err(tr("Unvollständiger Ausdruck.", "Incomplete expression.")));
        }
        Ok(expr.trim().into())
    }
    fn sort_keys(&mut self) -> Res<Vec<(String, bool)>> {
        let mut entries = vec![];
        if self.kind() == Some(TokenKind::Text) {
            entries.push((self.text()?, true));
        } else {
            self.expect("{")?;
            let multiple = self.peek() == "{";
            loop {
                if multiple {
                    self.expect("{")?;
                }
                let f = self.text()?;
                let ascending = if self.take(",") {
                    if self.take("Order.Ascending") {
                        true
                    } else {
                        self.expect("Order.Descending")?;
                        false
                    }
                } else {
                    true
                };
                self.expect("}")?;
                entries.push((f, ascending));
                if !multiple || !self.take(",") {
                    break;
                }
            }
            if multiple {
                self.expect("}")?;
            }
        }
        Ok(entries)
    }
    fn sort(&mut self) -> Res<()> {
        let entries = self.sort_keys()?;
        // Native sort is stable. Build the least significant key first.
        for (field, ascending) in entries.into_iter().rev() {
            self.emit(Step::Sort { field, ascending })?;
        }
        Ok(())
    }
    fn column_list(&mut self, f: &str) -> Res<()> {
        self.expect("{")?;
        let multiple = self.peek() == "{";
        loop {
            if multiple {
                self.expect("{")?;
            }
            let field = self.text()?;
            self.expect(",")?;
            match f {
                "Table.RenameColumns" => {
                    let name = self.text()?;
                    self.emit(Step::Rename { field, name })?;
                }
                _ => {
                    let each = self.take("each");
                    if self.extract_start() {
                        self.extraction(Some(field), None, each)?;
                    } else if self.scalar_start() {
                        let kind = self.scalar(Some(field), None, each)?;
                        if self.take(",") {
                            let requested = self.data_type()?;
                            if requested != kind
                                && !(requested == ColumnType::Number && kind == ColumnType::Integer)
                            {
                                return Err(self.err(tr(
                                    "Datentyp passt nicht zur Funktion.",
                                    "Function result type mismatch.",
                                )));
                            }
                        }
                    } else {
                        if each {
                            return Err(self.err(tr(
                                "Ausdruck nicht unterstützt.",
                                "Unsupported expression.",
                            )));
                        }
                        let transform = self.name()?;
                        match transform.as_str() {
                            "Text.Trim" => self.emit(Step::Trim { field })?,
                            "Text.Upper" | "Text.Lower" => self.emit(Step::Case {
                                field,
                                upper: transform == "Text.Upper",
                            })?,
                            _ => {
                                return Err(self.err(&format!(
                                    "{} {transform}",
                                    tr(
                                        "Nicht unterstützte Textfunktion",
                                        "Unsupported text function"
                                    )
                                )))
                            }
                        }
                        if self.take(",") && self.data_type()? != ColumnType::Text {
                            return Err(self.err(tr("Texttyp erwartet.", "Expected type text.")));
                        }
                    }
                }
            }
            self.expect("}")?;
            if !multiple || !self.take(",") {
                break;
            }
        }
        if multiple {
            self.expect("}")?;
        }
        Ok(())
    }
    fn aggregate_method(&mut self) -> Res<Method> {
        let fun = self.name()?;
        match fun.as_str() {
            "List.Count" => Ok(Method::Count),
            "List.NonNullCount" => Ok(Method::NonNull),
            "List.Median" => Ok(Method::Median),
            "List.Mode" => Ok(Method::Mode),
            "List.Product" => Ok(Method::Product),
            "List.First" => Ok(Method::First),
            "List.Last" => Ok(Method::Last),
            "List.StandardDeviation" => Ok(Method::StdDev),
            "Table.RowCount" => Ok(Method::Rows),
            "List.Sum" => Ok(Method::Sum),
            "List.Average" => Ok(Method::Average),
            "List.Min" => Ok(Method::Min),
            "List.Max" => Ok(Method::Max),
            _ => Err(self.err(&format!(
                "{} {fun}",
                tr("Aggregation nicht unterstützt", "Unsupported aggregation")
            ))),
        }
    }

    fn group(&mut self) -> Res<()> {
        let keys = self.names()?;
        self.expect(",")?;
        self.expect("{")?;
        let mut aggregates = Vec::new();
        loop {
            self.expect("{")?;
            let name = self.text()?;
            self.expect(",")?;
            self.expect("each")?;
            let percentile = self.take("List.Percentile");
            let mut method = if percentile {
                Method::Percentile {
                    p: 0.,
                    interpolation: Interpolation::ExcelInc,
                }
            } else {
                self.aggregate_method()?
            };
            self.expect("(")?;
            let field = if method == Method::Count && self.take("List.Distinct") {
                method = Method::DistinctCount;
                self.expect("(")?;
                let n = self.field()?;
                self.expect(")")?;
                Some(n)
            } else if method == Method::Rows {
                self.expect("_")?;
                None
            } else {
                Some(self.field()?)
            };
            if percentile {
                self.expect(",")?;
                let p = self
                    .number()?
                    .parse::<f64>()
                    .map_err(|_| self.err(limit()))?;
                if !(0. ..=1.).contains(&p) {
                    return Err(self.err(tr(
                        "Das Perzentil muss zwischen 0 und 1 liegen.",
                        "Percentile must be between 0 and 1.",
                    )));
                }
                let interpolation = if self.take(",") {
                    self.expect("[")?;
                    self.expect("PercentileMode")?;
                    self.expect("=")?;
                    let mode = match self.name()?.as_str() {
                        "PercentileMode.ExcelInc" => Interpolation::ExcelInc,
                        "PercentileMode.ExcelExc" => Interpolation::ExcelExc,
                        "PercentileMode.SqlCont" => Interpolation::SqlCont,
                        "PercentileMode.SqlDisc" => Interpolation::SqlDisc,
                        _ => {
                            return Err(
                                self.err(tr("Ungültige Interpolation.", "Invalid interpolation."))
                            )
                        }
                    };
                    self.expect("]")?;
                    mode
                } else {
                    Interpolation::ExcelInc
                };
                method = Method::Percentile { p, interpolation };
            }
            self.expect(")")?;
            if self.take(",")
                && !matches!(self.data_type()?, ColumnType::Number | ColumnType::Integer)
                && !matches!(method, Method::First | Method::Last | Method::Mode)
            {
                return Err(self.err(tr("Zahlentyp erwartet.", "Numeric type expected.")));
            }
            self.expect("}")?;
            aggregates.push(Aggregate {
                name,
                method,
                field,
            });
            if !self.take(",") {
                break;
            }
        }
        self.expect("}")?;
        let local = if self.take(",") && !self.take("GroupKind.Global") {
            self.expect("GroupKind.Local")?;
            true
        } else {
            false
        };
        self.extra(Transform::Group {
            keys,
            aggregates,
            local,
        })
    }

    fn operation(&mut self, f: &str) -> Res<()> {
        match f {
            "Table.ReverseRows" => return self.extra(Transform::Reverse),
            "Table.Transpose" | "Table.PromoteHeaders" | "Table.DemoteHeaders" => {
                return self.reshape(f)
            }
            "Table.DuplicateColumn" => {
                self.expect(",")?;
                let field = self.text()?;
                self.expect(",")?;
                let name = self.text()?;
                return self.extra(Transform::CopyField { field, name });
            }
            "Table.ReorderColumns" => {
                self.expect(",")?;
                let names = self.names()?;
                return self.extra(Transform::Reorder(names));
            }
            "Table.FirstN"
            | "Table.Skip"
            | "Table.LastN"
            | "Table.RemoveLastN"
            | "Table.Range"
            | "Table.AddRankColumn"
            | "Table.MinN"
            | "Table.MaxN"
            | "Table.Profile"
            | "Table.Buffer"
            | "Table.RemoveRows"
            | "Table.AlternateRows"
            | "Table.TransformColumnNames"
            | "Table.PrefixColumns" => return self.analytics(f),
            _ => (),
        }
        if matches!(
            f,
            "Table.RemoveRowsWithErrors"
                | "Table.ReplaceErrorValues"
                | "Table.ExpandTableColumn"
                | "Table.AggregateTableColumn"
                | "Table.ExpandRecordColumn"
                | "Table.ExpandListColumn"
        ) && self.steps.len() == self.block_start
        {
            self.fused.insert(self.base.clone());
        }
        if matches!(f, "Table.RemoveRowsWithErrors" | "Table.ReplaceErrorValues") {
            return self.handle_errors(f);
        }
        if matches!(f, "Table.ExpandRecordColumn" | "Table.ExpandListColumn") {
            self.expect(",")?;
            return self.expand_values(f);
        }
        if f == "Table.TransformColumnTypes" {
            self.expect(",")?;
            return self.conversion();
        }
        if matches!(
            f,
            "Table.Join"
                | "Table.NestedJoin"
                | "Table.FuzzyNestedJoin"
                | "Table.ExpandTableColumn"
                | "Table.AggregateTableColumn"
                | "Table.Unpivot"
                | "Table.UnpivotOtherColumns"
                | "Table.Pivot"
        ) {
            self.expect(",")?;
            return self.relational(f);
        }
        if f == "Table.Distinct" {
            return if self.take(",") {
                let names = self.names()?;
                self.extra(Transform::Distinct(names))
            } else {
                self.emit(Step::Unique)
            };
        }
        let supported = matches!(
            f,
            "Table.Sort"
                | "Table.RemoveColumns"
                | "Table.SelectColumns"
                | "Table.RenameColumns"
                | "Table.TransformColumns"
                | "Table.FillUp"
                | "Table.FillDown"
                | "Table.SelectRows"
                | "Table.SplitColumn"
                | "Table.CombineColumns"
                | "Table.AddIndexColumn"
                | "Table.AddColumn"
                | "Table.Group"
                | "Table.ReplaceValue"
                | "InsightCraft.Filter"
                | "InsightCraft.CalculateColumn"
        );
        if !supported {
            return Err(self.err(&format!(
                "{} {f}",
                tr(
                    "Nicht unterstützte Tabellenfunktion",
                    "Unsupported table function"
                )
            )));
        }
        self.expect(",")?;
        match f {
            "Table.Sort" => self.sort(),
            "Table.RenameColumns" | "Table.TransformColumns" => self.column_list(f),
            "Table.RemoveColumns" => {
                for field in self.names()? {
                    self.emit(Step::Drop { field })?;
                }
                Ok(())
            }
            "Table.SelectColumns" => {
                let fields = self.names()?;
                if !self.take(",") || self.take("MissingField.Error") {
                    self.extra(Transform::Select(fields))
                } else {
                    let nulls = self.take("MissingField.UseNull");
                    if !nulls {
                        self.expect("MissingField.Ignore")?;
                    }
                    self.extra(Transform::Project { fields, nulls })
                }
            }
            "Table.FillUp" | "Table.FillDown" => {
                for field in self.names()? {
                    self.extra(Transform::Fill {
                        field,
                        down: f == "Table.FillDown",
                    })?;
                }
                Ok(())
            }
            "Table.SelectRows" => {
                self.expect("each")?;
                let logic = self.logic()?;
                self.emit(logic.into_step())
            }
            "Table.SplitColumn" | "Table.CombineColumns" => {
                let split = f == "Table.SplitColumn";
                let fields = if split {
                    vec![self.text()?]
                } else {
                    self.names()?
                };
                self.expect(",")?;
                self.expect(if split {
                    "Splitter.SplitTextByDelimiter"
                } else {
                    "Combiner.CombineTextByDelimiter"
                })?;
                self.expect("(")?;
                let delimiter = self.text()?;
                if self.take(",") {
                    self.expect("QuoteStyle.None")?;
                }
                self.expect(")")?;
                self.expect(",")?;
                if split {
                    let names = self.names()?;
                    self.extra(Transform::Split {
                        field: fields[0].clone(),
                        delimiter,
                        names,
                    })
                } else {
                    let name = self.text()?;
                    self.extra(Transform::Combine {
                        fields,
                        delimiter,
                        name,
                    })
                }
            }
            "Table.AddIndexColumn" => {
                let name = self.text()?;
                let start = if self.take(",") { self.int()? } else { 0 };
                let increment = if self.take(",") { self.int()? } else { 1 };
                if self.take(",") {
                    self.expect("Int64.Type")?;
                }
                self.extra(Transform::Index {
                    name,
                    start,
                    increment,
                })
            }
            "Table.AddColumn" => {
                let name = self.text()?;
                self.expect(",")?;
                self.expect("each")?;
                if self.extract_start() {
                    return self.extraction(None, Some(name), true);
                }
                let check = if self.scalar_start() {
                    self.scalar(None, Some(name), true)?
                } else if self.is_text_expression() {
                    self.text_expression(name)?
                } else {
                    let expr = self.calculation()?;
                    self.emit(Step::Calculate { name, expr })?;
                    ColumnType::Number
                };
                if self.take(",") {
                    let kind = self.data_type()?;
                    if kind != check
                        && !(kind == ColumnType::Number && check == ColumnType::Integer)
                        && !(kind == ColumnType::Integer && check == ColumnType::Number)
                    {
                        return Err(self.err(tr(
                            "Ausdruck und Spaltentyp passen nicht zusammen.",
                            "Expression and column type do not match.",
                        )));
                    }
                }
                Ok(())
            }
            "Table.Group" => self.group(),
            "Table.ReplaceValue" => self.replace_value(),
            "InsightCraft.Filter" => {
                let field = self.text()?;
                self.expect(",")?;
                let op = usize::try_from(self.int()?).map_err(|_| self.err(limit()))?;
                self.expect(",")?;
                let term = self.text()?;
                self.emit(Step::Keep { field, term, op })
            }
            "InsightCraft.CalculateColumn" => {
                let name = self.text()?;
                self.expect(",")?;
                let expr = self.text()?;
                self.emit(Step::Calculate { name, expr })
            }
            _ => unreachable!(),
        }
    }
    fn pipeline(&mut self, prev: &str, depth: usize) -> Res<()> {
        if depth > 16 {
            return Err(self.err(limit()));
        }
        let input = self.name()?;
        if self.take("(") {
            if input == "Table.Combine" {
                return self.combine_local(prev, depth);
            }
            if !input.starts_with("Table.")
                && !matches!(
                    input.as_str(),
                    "InsightCraft.Filter" | "InsightCraft.CalculateColumn"
                )
            {
                return Err(self.err(&format!(
                    "{} {input}. {}",
                    tr("Nicht unterstützt", "Unsupported"),
                    tr(
                        "Als Quelle ist nur CurrentTable erlaubt.",
                        "Use CurrentTable as the only source."
                    )
                )));
            }
            self.pipeline(prev, depth + 1)?;
            self.operation(&input)
                .map_err(|e| format!("{input} · {e}"))?;
            self.expect(")")
        } else {
            self.base = input;
            Ok(())
        }
    }
}
pub(super) fn compile(text: &str) -> Res<Vec<Step>> {
    Parser {
        base: String::new(),
        block_start: 0,
        fused: HashSet::new(),
        tokens: parameters::resolve(lex(text)?)?,
        pos: 0,
        steps: vec![],
    }
    .script()
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\"\""),
            '#' => out.push_str("#(#)"),
            '\n' => out.push_str("#(lf)"),
            '\r' => out.push_str("#(cr)"),
            '\t' => out.push_str("#(tab)"),
            c if c.is_control() => out.push_str(&format!("#({:04X})", c as u32)),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}
fn names(v: &[String]) -> String {
    format!(
        "{{{}}}",
        v.iter().map(|n| quote(n)).collect::<Vec<_>>().join(", ")
    )
}
pub(super) fn field_ref(field: &str) -> String {
    format!("[#{}]", quote(field))
}
fn transform(op: &Transform, p: &str) -> String {
    match op{
        Transform::Analytics(job)=>job.render(p),
        Transform::Shape(shape)=>shape.render(p),
        Transform::Extract(job)=>job.render(p),
        Transform::ReplaceLiteral(job)=>job.render(p),
        Transform::Project{fields,nulls}=>format!("Table.SelectColumns({p}, {}, MissingField.{})",names(fields),if *nulls{"UseNull"}else{"Ignore"}),
        Transform::Reverse=>format!("Table.ReverseRows({p})"),
        Transform::CopyField{field,name}=>format!("Table.DuplicateColumn({p}, {}, {})",quote(field),quote(name)),
        Transform::Range{offset,count}=>format!("Table.Range({p}, {offset}{})",count.map(|n|format!(", {n}")).unwrap_or_default()),
        Transform::Tail{count,remove}=>format!("Table.{}({p}, {count})",if *remove{"RemoveLastN"}else{"LastN"}),
        Transform::Reorder(fields)=>format!("Table.ReorderColumns({p}, {})",names(fields)),
        Transform::Convert(job)=>job.render(p),
        Transform::Scalar(job)=>job.render(p),
        Transform::Where(expr)=>format!("Table.SelectRows({p}, each {})",expr.render()),
        Transform::Let(_)=>unreachable!("let exported as named bindings"),
        Transform::Relate(op)=>local::render(op,p),
        Transform::Compose(job)=>job.render(p),
        Transform::Select(v)=>format!("Table.SelectColumns({p}, {})",names(v)),
        Transform::Fill{field,down}=>format!("Table.Fill{}({p}, {{{}}})",if *down{"Down"}else{"Up"},quote(field)),
        Transform::Distinct(v)=>format!("Table.Distinct({p}, {})",names(v)),
        Transform::Rows{skip,count}=>format!("Table.{}({p}, {count})",if *skip{"Skip"}else{"FirstN"}),
        Transform::Split{field,delimiter,names:v}=>format!("Table.SplitColumn({p}, {}, Splitter.SplitTextByDelimiter({}, QuoteStyle.None), {})",quote(field),quote(delimiter),names(v)),
        Transform::Combine{fields,delimiter,name}=>format!("Table.CombineColumns({p}, {}, Combiner.CombineTextByDelimiter({}, QuoteStyle.None), {})",names(fields),quote(delimiter),quote(name)),
        Transform::Index{name,start,increment}=>format!("Table.AddIndexColumn({p}, {}, {start}, {increment}, Int64.Type)",quote(name)),
        Transform::Cast{field,target}=>format!("Table.TransformColumnTypes({p}, {{{{{}, {}}}}})",quote(field),match target{
            ColumnType::Number=>"type number",ColumnType::Text=>"type text",ColumnType::Integer=>"Int64.Type",ColumnType::Date=>"type date",ColumnType::Logical=>"type logical"
        }),
        Transform::ReplaceExact{field,from,to}=>format!("Table.ReplaceValue({p}, {}, {}, Replacer.ReplaceValue, {{{}}})",quote(from),quote(to),quote(field)),
        Transform::Test{field,condition,value}=>{
            let r=field_ref(field);
            let predicate=match condition {
                Condition::Starts=>format!("Text.StartsWith({r}, {})",quote(value)),
                Condition::Ends=>format!("Text.EndsWith({r}, {})",quote(value)),
                Condition::Contains=>format!("Text.Contains({r}, {})",quote(value)),
                Condition::AtLeast=>format!("{r} >= {value}"),Condition::AtMost=>format!("{r} <= {value}"),
                Condition::Blank=>format!("{r} = null"),Condition::Present=>format!("{r} <> null"),
            };
            format!("Table.SelectRows({p}, each {predicate})")
        }
        Transform::Group{keys,aggregates,local}=>{
            let exprs=aggregates.iter().map(|a|{
                let arg=a.field.as_deref().map_or_else(||"_".into(),field_ref);
                let arg=if a.method==Method::DistinctCount{format!("List.Distinct({arg})")}else{arg};
                let arg=if let Method::Percentile{p,interpolation}=a.method{format!("{arg}, {p}, [PercentileMode = PercentileMode.{}]",interpolation.name())}else{arg};
                let kind=if matches!(a.method,Method::First|Method::Last|Method::Mode){""}else{", type number"};
                format!("{{{}, each {}({arg}){kind}}}",quote(&a.name),a.method.function())
            }).collect::<Vec<_>>().join(", ");
            let suffix=if *local {", GroupKind.Local"} else {""};
            format!("Table.Group({p}, {}, {{{exprs}}}{suffix})",names(keys))
        }
    }
}
fn render(s: &Step, p: &str) -> String {
    match s {
        Step::Transform(op) => transform(op, p),
        Step::Unique => format!("Table.Distinct({p})"),
        Step::Trim { field } | Step::Case { field, .. } => {
            let name = match s {
                Step::Trim { .. } => "Trim",
                Step::Case { upper: true, .. } => "Upper",
                _ => "Lower",
            };
            format!(
                "Table.TransformColumns({p}, {{{{{}, Text.{name}, type text}}}})",
                quote(field)
            )
        }
        Step::Sort { field, ascending } => format!(
            "Table.Sort({p}, {{{{{}, Order.{}}}}})",
            quote(field),
            if *ascending {
                "Ascending"
            } else {
                "Descending"
            }
        ),
        Step::Replace { field, from, to } => format!(
            "Table.ReplaceValue({p}, {}, {}, Replacer.ReplaceText, {{{}}})",
            quote(from),
            quote(to),
            quote(field)
        ),
        Step::Drop { field } => format!("Table.RemoveColumns({p}, {{{}}})", quote(field)),
        Step::Rename { field, name } => format!(
            "Table.RenameColumns({p}, {{{{{}, {}}}}})",
            quote(field),
            quote(name)
        ),
        Step::Add { name, value } => format!(
            "Table.AddColumn({p}, {}, each {}, type text)",
            quote(name),
            quote(value)
        ),
        Step::Calculate { name, expr } => {
            if let Some(m) = formula::as_m(expr, field_ref) {
                let code = format!(
                    "Table.AddColumn({p}, {}, each {m}, type number)",
                    quote(name)
                );
                // Some native formulas use more nodes or nesting than can fit
                // after translation. Preserve them in the explicit local dialect.
                if compile(&format!("let {p} = CurrentTable in {code}")).is_ok() {
                    return code;
                }
            }
            format!(
                "InsightCraft.CalculateColumn({p}, {}, {})",
                quote(name),
                quote(expr)
            )
        }
        Step::Keep { field, op, term } => {
            let cmp = match op {
                0 | 11 => "=",
                4 | 12 => "<>",
                2 => ">",
                3 => "<",
                _ => "",
            };
            if !cmp.is_empty() {
                let literal = if matches!(op, 0 | 4) {
                    Some(quote(term))
                } else {
                    term.trim()
                        .parse::<i64>()
                        .ok()
                        .map(|n| n.to_string())
                        .or_else(|| number(term).map(|v| v.to_string()))
                };
                if let Some(value) = literal {
                    return format!(
                        "Table.SelectRows({p}, each {} {cmp} {value})",
                        field_ref(field)
                    );
                }
            }
            format!(
                "InsightCraft.Filter({p}, {}, {op}, {})",
                quote(field),
                quote(term)
            )
        }
    }
}
pub(super) fn export(steps: &[Step]) -> String {
    let mut used: HashSet<String> = steps
        .iter()
        .flat_map(cross::sources)
        .map(str::to_owned)
        .collect();
    used.insert("CurrentTable".into());
    let mut prev = branches::unique_binding("Source", &mut used);
    let mut out = format!("let\n    #{} = CurrentTable", quote(&prev));
    for (i, s) in steps.iter().enumerate() {
        if let Step::Transform(Transform::Let(program)) = s {
            program.write(&mut out, &mut prev, &mut used);
        } else {
            let next = branches::unique_binding(&format!("Step{}", i + 1), &mut used);
            let expression = render(s, &format!("#{}", quote(&prev)));
            out.push_str(&format!(",\n    #{} = {expression}", quote(&next)));
            prev = next;
        }
    }
    out.push_str(&format!("\nin\n    #{}", quote(&prev)));
    out
}
pub(super) fn example(columns: &[String]) -> String {
    let Some(field) = columns.first() else {
        return export(&[]);
    };
    export(&[
        Step::Trim {
            field: field.clone(),
        },
        Step::Transform(Transform::Group {
            local: false,
            keys: vec![field.clone()],
            aggregates: vec![Aggregate {
                name: crate::model::unique(
                    tr("Anzahl", "Count"),
                    columns.iter().map(String::as_str),
                ),
                field: None,
                method: Method::Rows,
            }],
        }),
    ])
}

/// Templates use escaped references from the selected input schema. Building
/// replaces only the draft; preview and commit still use the standard pipeline.
pub(super) fn recipe(cols: &[String], index: usize, kind: usize, culture: &str) -> String {
    let Some(field) = cols.get(index) else {
        return export(&[]);
    };
    let label = |s: &str| quote(&crate::model::unique(s, cols.iter().map(String::as_str)));
    let item = field_ref(field);
    let culture = quote(culture);
    match kind{
        0=>format!("let\n    Source = CurrentTable,\n    Present = Table.SelectRows(Source, each {item} <> null),\n    Missing = Table.SelectRows(Source, each {item} = null),\n    Result = Table.Combine({{Present, Missing}})\nin\n    Result"),
        1=>format!("let\n    Source = CurrentTable,\n    Clean = Table.AddColumn(Source, {}, each try Number.FromText({item}, {culture}) otherwise null, type nullable number)\nin\n    Clean",label(tr("Zahl","Number"))),
        2=>format!("let\n    Source = CurrentTable,\n    Parsed = Table.AddColumn(Source, {}, each try Date.FromText({item}, {culture}) otherwise null, type nullable date),\n    End = Table.AddColumn(Parsed, {}, each Date.EndOfMonth({}), type date)\nin\n    End",label(tr("Datum","Date")),label(tr("Monatsende","Month end")),field_ref(&crate::model::unique(tr("Datum","Date"),cols.iter().map(String::as_str)))),
        4=>"Table.PromoteHeaders(CurrentTable, [PromoteAllScalars = true])".into(),
        5=>"Table.DemoteHeaders(CurrentTable)".into(),
        6=>"Table.Transpose(CurrentTable)".into(),
        7=>format!("let\n    Parts = Table.TransformColumns(CurrentTable, {{{{{0}, each Text.Split(_, \",\"), type list}}}}),\n    Rows = Table.ExpandListColumn(Parts, {0})\nin\n    Rows",quote(field)),
        8=>format!("let\n    Parsed = Table.TransformColumns(CurrentTable, {{{{{0}, Json.Document}}}}),\n    Rows = Table.ExpandListColumn(Parsed, {0})\nin\n    Rows",quote(field)),
        9=>format!("let\n    Parsed = Table.TransformColumns(CurrentTable, {{{{{0}, Json.Document}}}}),\n    Columns = Table.ExpandRecordColumn(Parsed, {0}, {{\"id\", \"name\"}}, {{{1}, {2}}})\nin\n    Columns",quote(field),label("JSON.id"),label("JSON.name")),
        16=>format!("Table.Group(CurrentTable, {{}}, {{\n    {{\"Q1\", each List.Percentile({item}, 0.25)}},\n    {{\"Median\", each List.Median({item})}},\n    {{\"Q3\", each List.Percentile({item}, 0.75)}},\n    {{\"P95\", each List.Percentile({item}, 0.95)}}\n}})"),
        17=>format!("Table.Group(CurrentTable, {{}}, {{{{{}, each List.Mode({item})}}}})",quote(tr("Häufigster Wert","Mode"))),
        10=>"Table.Profile(CurrentTable)".into(),
        11=>format!("Table.AddRankColumn(CurrentTable, {}, {{{}, Order.Descending}}, [RankKind = RankKind.Competition])", label(tr("Rang","Rank")),quote(field)),
        12=>format!("let\n    TopN = 10,\n    Result = Table.MaxN(CurrentTable, {}, TopN)\nin\n    Result",quote(field)),
        13=>"Table.AlternateRows(CurrentTable, 1, 1, 1)".into(),
        14=>format!("Table.Skip(CurrentTable, each {item} = null)"),
        15=>format!("Table.PrefixColumns(CurrentTable, {})",quote(tr("Quelle","Source"))),
        _=>format!("let\n    Source = CurrentTable,\n    Stats = Table.Group(Source, {{}}, {{\n        {{{}, each Table.RowCount(_), Int64.Type}},\n        {{{}, each List.NonNullCount({item}), Int64.Type}},\n        {{{}, each List.Count(List.Distinct({item})), Int64.Type}}\n    }})\nin\n    Stats",quote(tr("Zeilen","Rows")),quote(tr("Gefüllt","Nonempty")),quote(tr("Verschieden","Distinct"))),
    }
}
