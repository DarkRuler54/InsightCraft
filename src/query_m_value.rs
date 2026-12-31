//! Small row-expression grammar used only by Table.AddColumn. All field
//! references bind to column indexes before we visit the first source row.
use super::*;
#[path = "query_m_logic.rs"]
pub(in super::super) mod logic;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Computed {
    pub name: String,
    tests: Vec<Check>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    logic: Option<logic::Logic>,
    yes: Vec<Part>,
    no: Vec<Part>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
enum Check {
    Compare {
        field: String,
        op: usize,
        term: String,
    },
    Predicate {
        field: String,
        condition: Condition,
        value: String,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
enum Part {
    Formula(String),
    Literal(String),
    Field(String, TextOp),
    Null,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
enum TextOp {
    Raw,
    From,
    Upper,
    Lower,
    Trim,
    Start(usize),
    End(usize),
}

impl Parser {
    pub(super) fn is_text_expression(&self) -> bool {
        if self.kind() == Some(TokenKind::Text)
            || matches!(self.peek(), "if" | "null")
            || self.peek().starts_with("Text.")
        {
            return true;
        }
        if self.peek() == "[" {
            let mut end = self
                .tokens
                .iter()
                .skip(self.pos)
                .skip_while(|t| t.kind != TokenKind::Punctuation || t.value != "]");
            end.next();
            if let Some(t) = end.next() {
                return t.value == "&"
                    || t.value == ","
                        && end
                            .take(3)
                            .any(|s| matches!(s.value.as_str(), "text" | "Text.Type"));
            }
        }
        false
    }
    fn text_parts(&mut self) -> Res<Vec<Part>> {
        let mut parts = Vec::new();
        loop {
            if parts.len() >= 64 {
                return Err(self.err(limit()));
            }
            let part = if self.kind() == Some(TokenKind::Text) {
                Part::Literal(self.text()?)
            } else if self.take("null") {
                Part::Null
            } else if self.peek() == "[" {
                Part::Field(self.field()?, TextOp::Raw)
            } else {
                let function = self.name()?;
                self.expect("(")?;
                let field = self.field()?;
                let op = match function.as_str() {
                    "Text.From" => TextOp::From,
                    "Text.Upper" => TextOp::Upper,
                    "Text.Lower" => TextOp::Lower,
                    "Text.Trim" => TextOp::Trim,
                    "Text.Start" | "Text.End" => {
                        self.expect(",")?;
                        let n = usize::try_from(self.int()?).map_err(|_| {
                            self.err(tr(
                                "Länge darf nicht negativ sein.",
                                "Length cannot be negative.",
                            ))
                        })?;
                        if function == "Text.Start" {
                            TextOp::Start(n)
                        } else {
                            TextOp::End(n)
                        }
                    }
                    _ => {
                        return Err(self.err(tr(
                            "Textfunktion nicht unterstützt.",
                            "Unsupported text function.",
                        )))
                    }
                };
                self.expect(")")?;
                Part::Field(field, op)
            };
            parts.push(part);
            if !self.take("&") {
                break;
            }
        }
        Ok(parts)
    }
    fn branch(&mut self) -> Res<Vec<Part>> {
        let math_field = self.peek() == "["
            && self
                .tokens
                .iter()
                .skip(self.pos)
                .skip_while(|t| t.kind != TokenKind::Punctuation || t.value != "]")
                .nth(1)
                .is_some_and(|t| matches!(t.value.as_str(), "*" | "/" | "+" | "-"));
        if math_field
            || self.kind() == Some(TokenKind::Number)
            || matches!(self.peek(), "(" | "-" | "+")
            || self.peek().starts_with("Number.")
            || self.peek().starts_with("Date.")
        {
            Ok(vec![Part::Formula(self.calculation()?)])
        } else {
            self.text_parts()
        }
    }
    pub(super) fn text_expression(&mut self, name: String) -> Res<ColumnType> {
        let conditional = self.take("if");
        let logic = if conditional {
            let result = self.logic()?;
            self.expect("then")?;
            Some(result)
        } else {
            None
        };
        let mut yes = self.branch()?;
        let mut no = if conditional {
            self.expect("else")?;
            self.branch()?
        } else {
            vec![]
        };
        if let [Part::Literal(value)] = yes.as_slice() {
            if !conditional {
                self.emit(Step::Add {
                    name,
                    value: value.clone(),
                })?;
                return Ok(ColumnType::Text);
            }
        }
        let numeric = yes.iter().chain(&no).any(|p| matches!(p, Part::Formula(_)));
        if numeric {
            for arm in [&mut yes, &mut no] {
                match arm.as_slice() {
                    [Part::Formula(_) | Part::Null] => (),
                    [Part::Field(name, TextOp::Raw)] => {
                        arm[0] = Part::Formula(format!("[{}]", name.replace(']', "]]")));
                    }
                    _ => {
                        return Err(self.err(tr(
                            "Beide Zweige müssen Zahlen oder null liefern.",
                            "Both branches must return a number or null.",
                        )))
                    }
                }
            }
        }
        self.extra(Transform::Compose(Computed {
            name,
            tests: vec![],
            logic,
            yes,
            no,
        }))?;
        Ok(if numeric {
            ColumnType::Number
        } else {
            ColumnType::Text
        })
    }
}

impl Check {
    fn bind(&self, t: &Table) -> Res<usize> {
        let field = match self {
            Self::Compare { field, op, term } => {
                if !matches!(op, 0 | 2 | 3 | 4 | 11 | 12)
                    || (!matches!(op, 0 | 4) && number(term).is_none())
                {
                    return Err(limit().into());
                }
                field
            }
            Self::Predicate {
                field,
                condition,
                value,
            } => {
                if matches!(condition, Condition::AtMost | Condition::AtLeast)
                    && number(value).is_none()
                {
                    return Err(limit().into());
                }
                field
            }
        };
        index(t, field)
    }
    fn matches(&self, v: &str) -> bool {
        match self {
            Self::Compare { op, term, .. } => match op {
                0 => v == term,
                4 => v != term,
                _ => ordered_number(v)
                    .zip(ordered_number(term))
                    .is_some_and(|(x, y)| match op {
                        2 => x > y,
                        3 => x < y,
                        11 => x == y,
                        12 => x != y,
                        _ => false,
                    }),
            },
            Self::Predicate {
                condition, value, ..
            } => match condition {
                Condition::Blank => v.is_empty(),
                Condition::Present => !v.is_empty(),
                Condition::Starts => v.starts_with(value),
                Condition::Ends => v.ends_with(value),
                Condition::Contains => v.contains(value),
                Condition::AtLeast => ordered_number(v)
                    .zip(ordered_number(value))
                    .is_some_and(|(x, y)| x >= y),
                Condition::AtMost => ordered_number(v)
                    .zip(ordered_number(value))
                    .is_some_and(|(x, y)| x <= y),
            },
        }
    }
    fn render(&self) -> String {
        let step = match self {
            Self::Compare { field, op, term } => Step::Keep {
                field: field.clone(),
                op: *op,
                term: term.clone(),
            },
            Self::Predicate {
                field,
                condition,
                value,
            } => Step::Transform(Transform::Test {
                field: field.clone(),
                condition: condition.clone(),
                value: value.clone(),
            }),
        };
        let code = super::render(&step, "Input");
        code.strip_prefix("Table.SelectRows(Input, each ")
            .and_then(|v| v.strip_suffix(')'))
            .unwrap_or("false")
            .to_owned()
    }
}
fn bind(t: &Table, parts: &[Part]) -> Res<Vec<usize>> {
    parts
        .iter()
        .map(|p| {
            if let Part::Field(n, _) = p {
                index(t, n)
            } else {
                Ok(0)
            }
        })
        .collect()
}
fn eval(row: &[String], parts: &[Part], ids: &[usize]) -> Res<String> {
    let mut result = String::new();
    for (part, &i) in parts.iter().zip(ids) {
        match part {
            Part::Formula(_) => return Err(limit().into()),
            Part::Null => return Ok(String::new()),
            Part::Literal(v) => result.push_str(v),
            Part::Field(_, op) => {
                let v = &row[i];
                if v.is_empty() {
                    return Ok(String::new());
                }
                match op {
                    TextOp::Raw | TextOp::From => result.push_str(v),
                    TextOp::Upper => result.push_str(&v.to_uppercase()),
                    TextOp::Lower => result.push_str(&v.to_lowercase()),
                    TextOp::Trim => result.push_str(v.trim()),
                    TextOp::Start(n) => result.extend(v.chars().take(*n)),
                    TextOp::End(n) => {
                        result.extend(v.chars().skip(v.chars().count().saturating_sub(*n)))
                    }
                }
            }
        }
        if result.len() > 1024 * 1024 {
            return Err(tr("Textwert über 1 MiB.", "Text value exceeds 1 MiB.").into());
        }
    }
    Ok(result)
}
impl Computed {
    pub(in super::super) fn apply(&self, t: &mut Table) -> Res<()> {
        validate_new_column(t, &self.name)?;
        if self.yes.is_empty()
            || self.no.is_empty() != (self.tests.is_empty() && self.logic.is_none())
            || self.logic.is_some() && !self.tests.is_empty()
            || self.yes.len() > 64
            || self.no.len() > 64
            || self.tests.len() > MAX_STEPS
        {
            return Err(limit().into());
        }
        let yes = bind(t, &self.yes)?;
        let no = bind(t, &self.no)?;
        let ids = self
            .tests
            .iter()
            .map(|test| test.bind(t))
            .collect::<Res<Vec<_>>>()?;
        let selected: Vec<_> = if let Some(logic) = &self.logic {
            logic.mask(t)?
        } else {
            t.rows
                .iter()
                .map(|row| {
                    self.tests
                        .iter()
                        .zip(&ids)
                        .all(|(test, &i)| test.matches(&row[i]))
                })
                .collect()
        };
        let calculate = |parts: &[Part], flag: bool| -> Res<Option<Vec<String>>> {
            if let [Part::Formula(expr)] = parts {
                return formula::calculate_where(t, expr, |i| selected[i] == flag).map(Some);
            }
            if parts.iter().any(|p| matches!(p, Part::Formula(_))) {
                return Err(limit().into());
            }
            Ok(None)
        };
        let mut then_values = calculate(&self.yes, true)?;
        let mut else_values = calculate(&self.no, false)?;
        t.columns.push(self.name.clone());
        etl::width(&t.columns, t.rows.len())?;
        let mut size = t.rows.iter().flatten().map(String::len).sum::<usize>();
        for (i, row) in t.rows.iter_mut().enumerate() {
            let (values, parts, columns) = if selected[i] {
                (&mut then_values, &self.yes, &yes)
            } else {
                (&mut else_values, &self.no, &no)
            };
            let value = if let Some(v) = values {
                std::mem::take(&mut v[i])
            } else {
                eval(row, parts, columns)?
            };
            size = size.saturating_add(value.len());
            if size > MAX_EXTRA {
                return Err(tr("Ergebnis über 128 MiB.", "Result exceeds 128 MiB.").into());
            }
            row.push(value);
        }
        Ok(())
    }
    pub(super) fn render(&self, p: &str) -> String {
        let parts = |list: &[Part]| {
            list.iter()
                .map(|part| match part {
                    Part::Formula(expr) => {
                        formula::as_m(expr, field_ref).unwrap_or_else(|| expr.clone())
                    }
                    Part::Null => "null".into(),
                    Part::Literal(value) => quote(value),
                    Part::Field(name, op) => {
                        let v = field_ref(name);
                        match op {
                            TextOp::Raw => v,
                            TextOp::From => format!("Text.From({v})"),
                            TextOp::Upper => format!("Text.Upper({v})"),
                            TextOp::Lower => format!("Text.Lower({v})"),
                            TextOp::Trim => format!("Text.Trim({v})"),
                            TextOp::Start(n) => format!("Text.Start({v}, {n})"),
                            TextOp::End(n) => format!("Text.End({v}, {n})"),
                        }
                    }
                })
                .collect::<Vec<_>>()
                .join(" & ")
        };
        let mut expr = parts(&self.yes);
        if let Some(logic) = &self.logic {
            expr = format!("if {} then {expr} else {}", logic.render(), parts(&self.no));
        } else if !self.tests.is_empty() {
            let condition = self
                .tests
                .iter()
                .map(Check::render)
                .collect::<Vec<_>>()
                .join(" and ");
            expr = format!("if {condition} then {expr} else {}", parts(&self.no));
        }
        let kind = if self
            .yes
            .iter()
            .chain(&self.no)
            .any(|p| matches!(p, Part::Formula(_)))
        {
            "number"
        } else {
            "text"
        };
        format!(
            "Table.AddColumn({p}, {}, each {expr}, type {kind})",
            quote(&self.name)
        )
    }
}
