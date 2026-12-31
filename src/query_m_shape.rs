//! Data-dependent schemas are bound once in the editor's live pass. Validation
//! on an empty table reuses only column labels. Refresh verifies the binding
//! without changing any saved recipe or storing a copy of the input rows.
use super::*;
use std::sync::OnceLock;

#[derive(Clone, Debug, Default, PartialEq)]
struct Headers(OnceLock<Vec<String>>);
impl Serialize for Headers {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0
            .get()
            .ok_or_else(|| serde::ser::Error::custom("Unbound query headers"))?
            .serialize(s)
    }
}
impl<'de> Deserialize<'de> for Headers {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let cols = Vec::<String>::deserialize(d)?;
        width(&cols, 0).map_err(serde::de::Error::custom)?;
        Ok(Self(OnceLock::from(cols)))
    }
}
fn mismatch() -> String {
    tr(
        "Die Ergebnisspalten haben sich geändert. M-Entwurf prüfen und neu laden.",
        "Output columns changed. Review the M draft and reload it.",
    )
    .into()
}
impl Headers {
    fn bound(&self) -> Res<&[String]> {
        self.0.get().map(Vec::as_slice).ok_or_else(mismatch)
    }
    fn bind(&self, columns: Vec<String>) -> Res<()> {
        width(&columns, 0)?;
        if let Some(previous) = self.0.get() {
            if previous != &columns {
                return Err(mismatch());
            }
        } else {
            self.0.set(columns).map_err(|_| mismatch())?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
enum Operation {
    Promote {
        all: bool,
    },
    Demote,
    Transpose,
    Pivot {
        attribute: String,
        value: String,
        method: Option<Method>,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Shape {
    op: Operation,
    headers: Headers,
}
fn numbered(count: usize) -> Res<Vec<String>> {
    if !(1..=1024).contains(&count) {
        return Err(tr(
            "Das Ergebnis braucht 1 bis 1.024 Spalten.",
            "The result needs 1 to 1,024 columns.",
        )
        .into());
    }
    Ok((1..=count).map(|i| format!("Column{i}")).collect())
}
impl Shape {
    fn new(op: Operation) -> Self {
        Self {
            op,
            headers: Headers::default(),
        }
    }
    pub(in super::super) fn pivot(
        attribute: String,
        value: String,
        method: Option<Method>,
    ) -> Self {
        Self::new(Operation::Pivot {
            attribute,
            value,
            method,
        })
    }
    pub(in super::super) fn title(&self) -> &'static str {
        match self.op {
            Operation::Promote { .. } => {
                tr("Erste Zeile als Überschriften", "Use first row as headers")
            }
            Operation::Demote => tr("Überschriften als erste Zeile", "Use headers as first row"),
            Operation::Transpose => tr("Transponieren", "Transpose"),
            Operation::Pivot { .. } => tr("Pivot aus Spaltenwerten", "Pivot from column values"),
        }
    }
    pub(in super::super) fn apply(&self, t: &mut Table, schema: bool) -> Res<()> {
        let headers = &self.headers;
        match &self.op {
            Operation::Promote { .. } => {
                if !schema {
                    let mut first = t.rows.first().cloned().ok_or_else(mismatch)?;
                    for (i, column) in first.iter_mut().enumerate() {
                        if column.is_empty() {
                            *column = format!("Column{}", i + 1)
                        }
                    }
                    headers.bind(first)?;
                    t.rows.remove(0);
                }
                if headers.bound()?.len() != t.columns.len() {
                    return Err(mismatch());
                }
                t.columns = headers.bound()?.to_vec();
            }
            Operation::Demote => {
                let columns = numbered(t.columns.len())?;
                if !schema {
                    if t.rows.len() >= 250_000 {
                        return Err(limit().into());
                    }
                    width(&columns, t.rows.len() + 1)?;
                    transformation_size(t, t.columns.iter().map(String::len).sum())?;
                    headers.bind(columns.clone())?;
                    t.rows.insert(0, std::mem::take(&mut t.columns));
                }
                if columns != headers.bound()? {
                    return Err(mismatch());
                }
                t.columns = columns;
            }
            Operation::Transpose => {
                if !schema {
                    let columns = numbered(t.rows.len())?;
                    width(&columns, t.columns.len())?;
                    headers.bind(columns)?;
                    let mut rows = vec![Vec::new(); t.columns.len()];
                    for row in std::mem::take(&mut t.rows) {
                        if row.len() != rows.len() {
                            return Err(mismatch());
                        }
                        for (dst, cell) in rows.iter_mut().zip(row) {
                            dst.push(cell)
                        }
                    }
                    t.rows = rows;
                }
                let columns = headers.bound()?;
                if columns != numbered(columns.len())? {
                    return Err(mismatch());
                }
                t.columns = columns.to_vec();
            }
            Operation::Pivot {
                attribute,
                value,
                method,
            } => {
                if !schema && headers.0.get().is_none() {
                    let col = index(t, attribute)?;
                    let mut seen = HashSet::new();
                    let columns = t
                        .rows
                        .iter()
                        .map(|r| &r[col])
                        .filter(|v| seen.insert(*v))
                        .take(1025)
                        .cloned()
                        .collect();
                    headers.bind(columns)?;
                }
                // First-seen order is pinned. Missing categories remain blank.
                // New categories fail atomically rather than shifting references.
                cross::pivot_into(t, headers.bound()?, attribute, value, *method)?;
            }
        }
        Ok(())
    }
    pub(super) fn render(&self, p: &str) -> String {
        match &self.op {
            Operation::Promote { all } => {
                format!("Table.PromoteHeaders({p}, [PromoteAllScalars = {all}])")
            }
            Operation::Demote => format!("Table.DemoteHeaders({p})"),
            Operation::Transpose => format!("Table.Transpose({p})"),
            Operation::Pivot {
                attribute,
                value,
                method,
            } => {
                let suffix = method
                    .map(|m| format!(", {}", m.function()))
                    .unwrap_or_default();
                format!(
                    "Table.Pivot({p}, List.Distinct({p}{}), {}, {}{suffix})",
                    field_ref(attribute),
                    quote(attribute),
                    quote(value)
                )
            }
        }
    }
}
impl Parser {
    pub(super) fn reshape(&mut self, f: &str) -> Res<()> {
        let op = match f {
            "Table.PromoteHeaders" => {
                let mut all = false;
                if self.take(",") && !self.take("null") {
                    self.expect("[")?;
                    self.expect("PromoteAllScalars")?;
                    self.expect("=")?;
                    all = self.take("true");
                    if !all {
                        self.expect("false")?;
                    }
                    self.expect("]")?;
                }
                Operation::Promote { all }
            }
            "Table.DemoteHeaders" => Operation::Demote,
            "Table.Transpose" => Operation::Transpose,
            _ => return Err(self.err(limit())),
        };
        self.extra(Transform::Shape(Shape::new(op)))
    }
}
