//! Parse once into a bounded postfix expression and evaluate only numeric operations.
//! No calls into an external interpreter, spreadsheet, or operating system.
use crate::locale::tr;
use crate::{number, Table};

type Res<T> = Result<T, String>;
fn syntax_message() -> &'static str {
    tr(
        "Ungültige Formel. Bitte Zahlen, [Spaltennamen] und Rechenzeichen prüfen.",
        "Invalid formula. Check numbers, [column names] and arithmetic operators.",
    )
}
fn limit_message() -> &'static str {
    tr(
        "Die Formel ist zu lang oder zu tief verschachtelt. Bitte in mehrere Spalten aufteilen.",
        "Formula too long or nested too deeply. Split it across multiple columns.",
    )
}
fn precision_message() -> &'static str {
    tr(
        "Bei RUNDEN bitte die Stellen als ganze Zahl von −12 bis 12 angeben.",
        "ROUND requires an integer from −12 to 12 for decimal places.",
    )
}

#[derive(Clone, Copy)]
enum Op {
    Constant(f64),
    Field(usize),
    Date(usize, Part),
    Add,
    Sub,
    Mul,
    Div,
    Neg,
    Percent,
    Abs,
    Round,
}
#[derive(Clone, Copy)]
enum Part {
    Year,
    Month,
    Day,
    Quarter,
}

fn date_part(raw: &str, part: Part) -> Option<f64> {
    let iso = crate::model::date_label(raw, 4)?;
    let day = iso.get(8..)?.parse::<u32>().ok()?;
    let month = iso.get(5..7)?.parse::<u32>().ok()?;
    let result = match part {
        Part::Year => iso.get(..4)?.parse::<u32>().ok()?,
        Part::Month => month,
        Part::Day => day,
        Part::Quarter => (month - 1) / 3 + 1,
    };
    Some(f64::from(result))
}

struct Parser<'a> {
    remaining: &'a str,
    table: &'a Table,
    code: Vec<Op>,
}

impl Parser<'_> {
    fn take(&mut self, symbol: char) -> bool {
        self.remaining = self.remaining.trim_start();
        if let Some(after) = self.remaining.strip_prefix(symbol) {
            self.remaining = after;
            true
        } else {
            false
        }
    }

    fn emit(&mut self, op: Op) -> Res<()> {
        if self.code.len() >= 128 {
            return Err(limit_message().into());
        }
        self.code.push(op);
        Ok(())
    }

    fn expression(&mut self, min_precedence: u8, depth: usize) -> Res<()> {
        if depth > 24 {
            return Err(limit_message().into());
        }
        if self.take('+') {
            self.expression(3, depth + 1)?;
        } else if self.take('-') || self.take('−') {
            self.expression(3, depth + 1)?;
            self.emit(Op::Neg)?;
        } else if self.take('(') {
            self.expression(1, depth + 1)?;
            self.close()?;
        } else if self.take('[') {
            self.column()?;
        } else if self
            .remaining
            .starts_with(|c: char| c.is_ascii_alphabetic())
        {
            self.function(depth)?;
        } else {
            self.literal()?;
        }
        if self.take('%') {
            self.emit(Op::Percent)?;
        }
        loop {
            self.remaining = self.remaining.trim_start();
            let Some(ch) = self.remaining.chars().next() else {
                break;
            };
            let (precedence, op) = match ch {
                '+' => (1, Op::Add),
                '-' | '−' => (1, Op::Sub),
                '*' | '×' => (2, Op::Mul),
                '/' | '÷' => (2, Op::Div),
                _ => break,
            };
            if precedence < min_precedence {
                break;
            }
            self.remaining = &self.remaining[ch.len_utf8()..];
            self.expression(precedence + 1, depth + 1)?;
            self.emit(op)?;
        }
        Ok(())
    }

    fn column(&mut self) -> Res<()> {
        let mut name = String::new();
        loop {
            let (part, rest) = self.remaining.split_once(']').ok_or(tr(
                "Bitte die Spalte mit ] abschließen.",
                "Close the column reference with ].",
            ))?;
            name.push_str(part);
            self.remaining = rest;
            // Literal closing brackets inside a name can be written twice.
            if let Some(after) = self.remaining.strip_prefix(']') {
                self.remaining = after;
                name.push(']');
            } else {
                break;
            }
        }
        let name = name.trim().to_lowercase();
        let col = self
            .table
            .columns
            .iter()
            .position(|c| c.to_lowercase() == name)
            .ok_or(tr(
                "Der Spaltenname in eckigen Klammern wurde nicht gefunden.",
                "The column name in brackets was not found.",
            ))?;
        self.emit(Op::Field(col))
    }

    fn close(&mut self) -> Res<()> {
        if self.take(')') {
            Ok(())
        } else {
            Err(tr(
                "Eine schließende Klammer fehlt.",
                "Missing closing parenthesis.",
            )
            .into())
        }
    }

    fn function(&mut self, depth: usize) -> Res<()> {
        let len = self
            .remaining
            .bytes()
            .take_while(u8::is_ascii_alphabetic)
            .count();
        let name = self.remaining[..len].to_ascii_uppercase();
        self.remaining = &self.remaining[len..];
        if !self.take('(') {
            return Err(tr(
                "Bitte Spaltennamen in eckige Klammern setzen.",
                "Enclose column names in brackets.",
            )
            .into());
        }
        match name.as_str() {
            "JAHR" | "YEAR" | "MONAT" | "MONTH" | "TAG" | "DAY" | "QUARTAL" | "QUARTER" => {
                if !self.take('[') {
                    return Err(tr("Bitte für Datumsfunktionen einen Spaltennamen in eckigen Klammern angeben.","Use a column name in brackets for date functions.").into());
                }
                self.column()?;
                self.close()?;
                let part = match name.as_str() {
                    "JAHR" | "YEAR" => Part::Year,
                    "MONAT" | "MONTH" => Part::Month,
                    "TAG" | "DAY" => Part::Day,
                    _ => Part::Quarter,
                };
                let Some(Op::Field(index)) = self.code.pop() else {
                    return Err(syntax_message().into());
                };
                self.emit(Op::Date(index, part))
            }
            "ABS" => {
                self.expression(1, depth + 1)?;
                self.close()?;
                self.emit(Op::Abs)
            }
            "ROUND" | "RUNDEN" => {
                self.expression(1, depth + 1)?;
                if !self.take(';') && !self.take(',') {
                    return Err(tr(
                        "Bitte die Anzahl der Stellen ergänzen, etwa RUNDEN([Wert]; 2).",
                        "Specify decimal places, for example ROUND([Value]; 2).",
                    )
                    .into());
                }
                self.expression(1, depth + 1)?;
                self.close()?;
                self.emit(Op::Round)
            }
            _ => Err(tr(
                "Unbekannte Funktion. Verfügbar sind ABS, RUNDEN, JAHR, MONAT, QUARTAL und TAG.",
                "Unknown function. Choose ABS, ROUND, YEAR, MONTH, QUARTER or DAY.",
            )
            .into()),
        }
    }

    fn literal(&mut self) -> Res<()> {
        let s = self.remaining.as_bytes();
        let mut i = 0;
        while s.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if matches!(s.get(i), Some(b'.' | b',')) && s.get(i + 1).is_some_and(u8::is_ascii_digit) {
            i += 1;
            while s.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
        }
        if i == 0 {
            return Err(syntax_message().into());
        }
        if matches!(s.get(i), Some(b'e' | b'E')) {
            i += 1;
            if matches!(s.get(i), Some(b'+' | b'-')) {
                i += 1;
            }
            while s.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
        }
        let value = number(&self.remaining[..i]).ok_or(tr(
            "Ungültige Zahl in der Formel.",
            "Invalid number in the formula.",
        ))?;
        self.remaining = &self.remaining[i..];
        self.emit(Op::Constant(value))
    }
}

fn evaluate(code: &[Op], row: &[String], stack: &mut Vec<f64>) -> Result<f64, &'static str> {
    stack.clear();
    for &op in code {
        let value = match op {
            Op::Constant(n) => n,
            Op::Date(i, part) => row.get(i).and_then(|v| date_part(v, part)).ok_or(tr(
                "Ungültiges Datum. Bitte JJJJ-MM-TT oder TT.MM.JJJJ verwenden.",
                "Invalid date. Use YYYY-MM-DD or DD.MM.YYYY.",
            ))?,
            Op::Field(i) => row.get(i).and_then(|s| number(s)).ok_or(tr(
                "Eine verwendete Zelle enthält keine Zahl.",
                "A referenced cell does not contain a number.",
            ))?,
            Op::Neg => -stack.pop().ok_or(syntax_message())?,
            Op::Percent => stack.pop().ok_or(syntax_message())? / 100.0,
            Op::Abs => stack.pop().ok_or(syntax_message())?.abs(),
            _ => {
                let b = stack.pop().ok_or(syntax_message())?;
                let a = stack.pop().ok_or(syntax_message())?;
                match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    Op::Div if b == 0.0 => {
                        return Err(tr(
                            "Division durch null ist nicht möglich.",
                            "Cannot divide by zero.",
                        ))
                    }
                    Op::Div => a / b,
                    Op::Round => {
                        if b.fract() != 0.0 || b.abs() > 12.0 {
                            return Err(precision_message());
                        }
                        let factor = 10_f64.powi(b as i32);
                        let scaled = a * factor;
                        round_scaled(scaled) / factor
                    }
                    _ => return Err(syntax_message()),
                }
            }
        };
        if !value.is_finite() {
            return Err(tr(
                "Ergebnis außerhalb des Zahlenbereichs.",
                "The result is out of range.",
            ));
        }
        stack.push(value);
    }
    stack.pop().ok_or(syntax_message())
}

/// Rename complete field tokens only. Escaped closing brackets stay escaped.
pub fn renamed(expr: &str, old: &str, new: &str) -> String {
    let mut out = String::new();
    let mut rest = expr;
    while let Some((before, after)) = rest.split_once('[') {
        out.push_str(before);
        out.push('[');
        let mut token = String::new();
        rest = after;
        loop {
            let Some((text, tail)) = rest.split_once(']') else {
                return expr.to_owned();
            };
            token.push_str(text);
            if let Some(tail) = tail.strip_prefix(']') {
                token.push(']');
                rest = tail;
            } else {
                rest = tail;
                break;
            }
        }
        let field = if token.trim().to_lowercase() == old.to_lowercase() {
            new
        } else {
            &token
        };
        out.push_str(&field.replace(']', "]]"));
        out.push(']');
    }
    out.push_str(rest);
    out
}

/// Render validated native operations as M. Gather field names from the original
/// expression, since later query steps may rename or remove those columns.
pub fn as_m(expr: &str, field_ref: fn(&str) -> String) -> Option<String> {
    if expr.len() > 2048 {
        return None;
    }
    let mut schema = Table::default();
    let mut rest = expr;
    while let Some((_, tail)) = rest.split_once('[') {
        rest = tail;
        let mut name = String::new();
        loop {
            let (part, tail) = rest.split_once(']')?;
            name.push_str(part);
            if let Some(after) = tail.strip_prefix(']') {
                name.push(']');
                rest = after;
            } else {
                rest = tail;
                break;
            }
        }
        schema.columns.push(name.trim().to_owned());
    }
    let mut parser = Parser {
        remaining: expr,
        table: &schema,
        code: Vec::new(),
    };
    parser.take('=');
    parser.expression(1, 0).ok()?;
    if !parser.remaining.is_empty() {
        return None;
    }
    let mut stack = Vec::<String>::new();
    for op in parser.code {
        let item = match op {
            Op::Constant(n) => n.to_string(),
            Op::Field(i) => field_ref(&schema.columns[i]),
            Op::Date(i, part) => format!(
                "Date.{}({})",
                match part {
                    Part::Year => "Year",
                    Part::Month => "Month",
                    Part::Day => "Day",
                    Part::Quarter => "QuarterOfYear",
                },
                field_ref(&schema.columns[i])
            ),
            Op::Neg => format!("(-{})", stack.pop()?),
            Op::Percent => format!("({} / 100)", stack.pop()?),
            Op::Abs => format!("Number.Abs({})", stack.pop()?),
            Op::Round => {
                let precision = stack.pop()?;
                format!("Number.Round({}, {precision})", stack.pop()?)
            }
            _ => {
                let b = stack.pop()?;
                let a = stack.pop()?;
                let sign = match op {
                    Op::Add => "+",
                    Op::Sub => "-",
                    Op::Mul => "*",
                    Op::Div => "/",
                    _ => return None,
                };
                format!("({a} {sign} {b})")
            }
        };
        stack.push(item);
    }
    stack.pop()
}

/// Return a complete new column or fail without changing the table.
pub fn calculate(t: &Table, expr: &str) -> Res<Vec<String>> {
    calculate_where(t, expr, |_| true)
}

/// Bind every field once but evaluate only rows selected by an M if-branch.
pub fn calculate_where(t: &Table, expr: &str, include: impl Fn(usize) -> bool) -> Res<Vec<String>> {
    if expr.len() > 2048 {
        return Err(limit_message().into());
    }
    let mut parser = Parser {
        remaining: expr,
        table: t,
        code: Vec::new(),
    };
    parser.take('=');
    parser.expression(1, 0)?;
    if !parser.remaining.is_empty() {
        return Err(syntax_message().into());
    }
    let mut stack = Vec::with_capacity(parser.code.len());
    t.rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            if !include(i) {
                return Ok(String::new());
            }
            let value = evaluate(&parser.code, row, &mut stack).map_err(|e| {
                if crate::locale::english() {
                    format!("Data row {}. {e}", i + 1)
                } else {
                    format!("Datenzeile {}. {e}", i + 1)
                }
            })?;
            // Use a decimal comma for display. Keep the calculated value for later analysis.
            Ok(if value == 0.0 {
                "0".into()
            } else {
                value.to_string().replace('.', ",")
            })
        })
        .collect()
}

/// Account for a single floating-point error immediately below a decimal tie.
/// Values outside that interval retain the ordinary half-away-from-zero rule.
pub(crate) fn round_scaled(scaled: f64) -> f64 {
    let epsilon = (scaled.abs() * f64::EPSILON).min(1e-7);
    if scaled.fract().abs() >= 0.5 - epsilon {
        scaled.trunc() + scaled.signum()
    } else {
        scaled.trunc()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn table() -> Table {
        Table {
            name: "Artikel".into(),
            columns: vec!["Stück".into(), "Preis €".into(), "A]B".into()],
            rows: vec![
                vec!["2".into(), "10,75".into(), "-40".into()],
                vec!["3".into(), "20.5".into(), "4".into()],
            ],
        }
    }

    #[test]
    fn calendar_parts_accept_iso_and_german_dates_in_both_languages() {
        let mut t =
            crate::import::parse("T", "Tag\n2024-02-29\n31.12.2025\n2026-04-02T18:35:00").unwrap();
        for (de, en, expected) in [
            ("JAHR", "YEAR", ["2024", "2025", "2026"]),
            ("MONAT", "MONTH", ["2", "12", "4"]),
            ("QUARTAL", "QUARTER", ["1", "4", "2"]),
            ("TAG", "DAY", ["29", "31", "2"]),
        ] {
            for name in [de, en] {
                assert_eq!(calculate(&t, &format!("{name}([Tag])")).unwrap(), expected);
            }
        }
        assert_eq!(
            calculate(&t, "100 * YEAR([Tag]) + MONAT([Tag])").unwrap(),
            ["202402", "202512", "202604"]
        );
        t.rows[0][0] = "29.02.2025".into();
        assert!(calculate(&t, "DAY([Tag])").is_err());
        assert!(calculate(&t, "YEAR(12)").is_err());
    }

    #[test]
    fn arithmetic_order_and_unary_operators() {
        let t = table();
        assert_eq!(
            calculate(&t, " = 2 * -([Stück] + 1) + 10 / 2 / 5 ").unwrap(),
            ["-5", "-7"]
        );
        assert_eq!(calculate(&t, "- - 4 − 6 ÷ 3 × 2").unwrap(), ["0", "0"]);
        assert_eq!(calculate(&t, "1,25 + .5 + 2e-2").unwrap(), ["1,77", "1,77"]);
        assert_eq!(calculate(&t, "ABS([A]]B])").unwrap(), ["40", "4"]);
    }

    #[test]
    fn localized_rounding_and_percentages() {
        let t = table();
        assert_eq!(
            calculate(&t, "RUNDEN([stück] * [Preis €] * (1 + 19%); 2)").unwrap(),
            ["25,59", "73,19"]
        );
        assert_eq!(
            calculate(&t, "ROUND([Preis €], 1)").unwrap(),
            ["10,8", "20,5"]
        );
        assert_eq!(calculate(&t, "ROUND(123.456; -1)").unwrap(), ["120", "120"]);
    }

    #[test]
    fn malformed_formulas_and_resource_bounds() {
        for s in [
            "",
            "€",
            "[]",
            "[Nichtda]",
            "[Preis €",
            "1 +",
            "1 / 0",
            "2*",
            "ABS(1;5)",
            "ABS(1",
            "x(2)",
            "2 3",
            "2e",
            "1..2",
            "0/0",
            "1e308 * 2",
            "ROUND(2; 15)",
            "ROUND(2;1,5)",
        ] {
            assert!(calculate(&table(), s).is_err(), "{s}");
        }
        assert!(calculate(&table(), &format!("{}1", "-".repeat(100))).is_err());
        assert!(calculate(&table(), &format!("{}1", "1+".repeat(200))).is_err());
        assert!(calculate(&table(), &"a".repeat(3000)).is_err());
    }

    #[test]
    fn a_bad_value_rejects_the_whole_column_and_reports_its_row() {
        let mut t = table();
        let err = calculate(&t, "10 / ([Stück] - 3)").unwrap_err();
        assert!(err.contains("Datenzeile 2") && err.contains("null"));
        t.rows[1][0].clear();
        assert!(calculate(&t, "[Stück]")
            .unwrap_err()
            .contains("Datenzeile 2"));
        assert_eq!(t.columns.len(), 3);
    }
}
