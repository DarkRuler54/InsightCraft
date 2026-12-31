//! Bounded Boolean expressions in postfix order. The same predicates power
//! both row selection and conditional columns. No recursion during evaluation.
use super::*;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Logic(Vec<Term>);
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
enum Term {
    Simple(Check),
    And,
    Or,
    Not,
    OneOf {
        field: String,
        items: Vec<Item>,
        ignore_case: bool,
    },
    Text {
        field: String,
        op: String,
        value: String,
        ignore_case: bool,
    },
    Date {
        field: String,
        op: String,
        value: String,
    },
    Length {
        field: String,
        op: String,
        value: usize,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
enum Item {
    Blank,
    Text(String),
    Number(String),
}

fn compare<T: Ord>(x: T, op: &str, y: T) -> bool {
    match op {
        "=" => x == y,
        "<>" => x != y,
        "<" => x < y,
        ">" => x > y,
        "<=" => x <= y,
        ">=" => x >= y,
        _ => false,
    }
}
fn valid_op(op: &str) -> bool {
    matches!(op, "=" | "<>" | "<" | ">" | "<=" | ">=")
}
fn folded(s: &str, lower: bool) -> std::borrow::Cow<'_, str> {
    if lower {
        std::borrow::Cow::Owned(s.to_lowercase())
    } else {
        std::borrow::Cow::Borrowed(s)
    }
}
fn comparer(lower: bool) -> &'static str {
    if lower {
        ", Comparer.OrdinalIgnoreCase"
    } else {
        ""
    }
}

impl Term {
    fn bind(&self, t: &Table) -> Res<usize> {
        let field = match self {
            Self::Simple(c) => return c.bind(t),
            Self::OneOf { field, items, .. } if items.len() <= 256 => field,
            Self::Text { field, op, .. }
                if matches!(
                    op.as_str(),
                    "Text.Contains" | "Text.StartsWith" | "Text.EndsWith"
                ) =>
            {
                field
            }
            Self::Length { field, op, .. } if valid_op(op) => field,
            Self::Date { field, op, value }
                if valid_op(op) && date_label(value, 4).as_deref() == Some(value.as_str()) =>
            {
                field
            }
            _ => return Err(limit().into()),
        };
        index(t, field)
    }
    fn matches(&self, v: &str) -> bool {
        match self {
            Self::Simple(c) => c.matches(v),
            Self::OneOf {
                items, ignore_case, ..
            } => {
                let text = folded(v, *ignore_case);
                items.iter().any(|item| match item {
                    Item::Blank => v.is_empty(),
                    Item::Text(s) => text == folded(s, *ignore_case),
                    Item::Number(n) => ordered_number(v)
                        .zip(ordered_number(n))
                        .is_some_and(|(x, y)| x == y),
                })
            }
            Self::Text {
                op,
                value,
                ignore_case,
                ..
            } => {
                let text = folded(v, *ignore_case);
                let pattern = folded(value, *ignore_case);
                match op.as_str() {
                    "Text.Contains" => text.contains(pattern.as_ref()),
                    "Text.StartsWith" => text.starts_with(pattern.as_ref()),
                    _ => text.ends_with(pattern.as_ref()),
                }
            }
            Self::Date { op, value, .. } => {
                date_label(v, 4).is_some_and(|date| compare(&date, op, value))
            }
            Self::Length { op, value, .. } => compare(v.chars().count(), op, *value),
            _ => false,
        }
    }
    fn render(&self) -> String {
        match self {
            Self::Simple(c) => c.render(),
            Self::OneOf {
                field,
                items,
                ignore_case,
            } => {
                let list = items
                    .iter()
                    .map(|x| match x {
                        Item::Blank => "null".into(),
                        Item::Text(v) => quote(v),
                        Item::Number(n) => n.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "List.Contains({{{list}}}, {}{})",
                    field_ref(field),
                    comparer(*ignore_case)
                )
            }
            Self::Text {
                field,
                op,
                value,
                ignore_case,
            } => format!(
                "{op}({}, {}{})",
                field_ref(field),
                quote(value),
                comparer(*ignore_case)
            ),
            Self::Length { field, op, value } => {
                format!("Text.Length({}) {op} {value}", field_ref(field))
            }
            Self::Date { field, op, value } => format!(
                "{} {op} #date({})",
                field_ref(field),
                value.replace('-', ", ")
            ),
            _ => String::new(),
        }
    }
}
impl Logic {
    /// Keep a simple predicate editable in the original graphical step editor.
    pub(in super::super) fn into_step(self) -> Step {
        match self.0.as_slice() {
            [Term::Simple(Check::Compare { field, op, term })] => Step::Keep {
                field: field.clone(),
                op: *op,
                term: term.clone(),
            },
            [Term::Simple(Check::Predicate {
                field,
                condition,
                value,
            })] => Step::Transform(Transform::Test {
                field: field.clone(),
                condition: condition.clone(),
                value: value.clone(),
            }),
            _ => Step::Transform(Transform::Where(self)),
        }
    }
    pub(in super::super::super) fn mask(&self, t: &Table) -> Res<Vec<bool>> {
        if self.0.len() > 128 {
            return Err(limit().into());
        }
        let mut depth = 0usize;
        let mut ids = Vec::new();
        for token in &self.0 {
            match token {
                Term::And | Term::Or if depth >= 2 => {
                    depth -= 1;
                    ids.push(0);
                }
                Term::Not if depth >= 1 => ids.push(0),
                other => {
                    ids.push(other.bind(t)?);
                    depth += 1;
                }
            }
        }
        if depth != 1 {
            return Err(limit().into());
        }
        let mut stack = [false; 128];
        Ok(t.rows
            .iter()
            .map(|row| {
                let mut j = 0;
                for (term, &i) in self.0.iter().zip(&ids) {
                    match term {
                        Term::And => {
                            j -= 1;
                            stack[j - 1] &= stack[j];
                        }
                        Term::Or => {
                            j -= 1;
                            stack[j - 1] |= stack[j];
                        }
                        Term::Not => stack[j - 1] = !stack[j - 1],
                        x => {
                            stack[j] = x.matches(&row[i]);
                            j += 1;
                        }
                    }
                }
                stack[0]
            })
            .collect())
    }
    pub(in super::super) fn render(&self) -> String {
        let mut stack = vec![];
        for term in &self.0 {
            let s = match term {
                Term::And | Term::Or => {
                    let b = stack.pop().unwrap_or_default();
                    let a = stack.pop().unwrap_or_default();
                    let op = if matches!(term, Term::And) {
                        "and"
                    } else {
                        "or"
                    };
                    format!("({a} {op} {b})")
                }
                Term::Not => format!("not ({})", stack.pop().unwrap_or_default()),
                t => t.render(),
            };
            stack.push(s);
        }
        stack.pop().unwrap_or_default()
    }
}

impl Parser {
    fn read_comparer(&mut self) -> Res<bool> {
        if self.take(",") && !self.take("Comparer.Ordinal") {
            self.expect("Comparer.OrdinalIgnoreCase")?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    fn comparison(&mut self) -> Res<String> {
        if !valid_op(self.peek()) {
            return Err(self.err(tr("Vergleich erwartet.", "Expected a comparison.")));
        }
        self.read()
    }
    fn logic_atom(&mut self) -> Res<Term> {
        if self.take("List.Contains") {
            self.expect("(")?;
            self.expect("{")?;
            let mut items = vec![];
            if !self.take("}") {
                loop {
                    let item = if self.take("null") {
                        Item::Blank
                    } else if self.kind() == Some(TokenKind::Text) {
                        Item::Text(self.text()?)
                    } else {
                        Item::Number(self.number()?)
                    };
                    items.push(item);
                    if items.len() > 256 {
                        return Err(self.err(limit()));
                    }
                    if self.take("}") {
                        break;
                    }
                    self.expect(",")?;
                }
            }
            self.expect(",")?;
            let field = self.field()?;
            let ignore_case = self.read_comparer()?;
            self.expect(")")?;
            return Ok(Term::OneOf {
                field,
                items,
                ignore_case,
            });
        }
        if self.take("Text.Length") {
            self.expect("(")?;
            let field = self.field()?;
            self.expect(")")?;
            let op = self.comparison()?;
            let value = usize::try_from(self.int()?).map_err(|_| self.err(limit()))?;
            return Ok(Term::Length { field, op, value });
        }
        if matches!(
            self.peek(),
            "Text.StartsWith" | "Text.EndsWith" | "Text.Contains"
        ) {
            let op = self.read()?;
            self.expect("(")?;
            let field = self.field()?;
            self.expect(",")?;
            let value = self.text()?;
            let ignore_case = self.read_comparer()?;
            self.expect(")")?;
            return Ok(Term::Text {
                field,
                op,
                value,
                ignore_case,
            });
        }
        let start = self.pos;
        let field = self.field()?;
        let op = self.comparison()?;
        if self.take("#date") {
            self.expect("(")?;
            let y = self.int()?;
            self.expect(",")?;
            let m = self.int()?;
            self.expect(",")?;
            let d = self.int()?;
            self.expect(")")?;
            let value = format!("{y:04}-{m:02}-{d:02}");
            if date_label(&value, 4).is_none() {
                return Err(self.err(tr("Ungültiges Datum.", "Invalid date.")));
            }
            return Ok(Term::Date { field, op, value });
        }
        self.pos = start;
        self.simple_condition()?;
        Ok(Term::Simple(match self.steps.pop() {
            Some(Step::Keep { field, op, term }) => Check::Compare { field, op, term },
            Some(Step::Transform(Transform::Test {
                field,
                condition,
                value,
            })) => Check::Predicate {
                field,
                condition,
                value,
            },
            _ => return Err(self.err(limit())),
        }))
    }
    fn logical(&mut self, out: &mut Vec<Term>, depth: usize, min: u8) -> Res<()> {
        if depth > 64 || out.len() > 128 {
            return Err(self.err(limit()));
        }
        if self.take("(") {
            self.logical(out, depth + 1, 1)?;
            self.expect(")")?;
        } else if self.take("not") {
            self.logical(out, depth + 1, 3)?;
            out.push(Term::Not);
        } else {
            out.push(self.logic_atom()?);
        }
        loop {
            let priority = match self.peek() {
                "and" => 2,
                "or" => 1,
                _ => 0,
            };
            if priority < min {
                break;
            }
            self.pos += 1;
            self.logical(out, depth + 1, priority + 1)?;
            out.push(if priority == 2 { Term::And } else { Term::Or });
        }
        Ok(())
    }
    pub(in super::super) fn logic(&mut self) -> Res<Logic> {
        let mut out = vec![];
        self.logical(&mut out, 0, 1)?;
        if out.len() > 128 {
            return Err(self.err(limit()));
        }
        Ok(Logic(out))
    }
}
