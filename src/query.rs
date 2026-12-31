//! Declarative transformations over local report tables. Persist the recipe, never a hidden copy
//! of the original data. The optional in-memory source supports live step editing.
use crate::locale::tr;
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
#[path = "query_cross.rs"]
mod cross;
#[path = "query_etl.rs"]
mod etl;
use cross::Scope;
pub use cross::{can_delete, refresh_many};
pub(super) use cross::{cascade, derived, rename_table};
#[path = "query_m.rs"]
mod m;
#[path = "query_m_ui.rs"]
mod script;

type Res<T> = Result<T, String>;
const MAX_STEPS: usize = 256;
const MAX_EXTRA: usize = 128 * 1024 * 1024;
fn reload_message() -> &'static str {
    tr("Zum Bearbeiten früherer Schritte die Quelle erneut aktualisieren. Dabei gehen manuelle Zeilenänderungen verloren.","To edit earlier steps, refresh the source. Refreshing replaces manual row edits.")
}
type Formulas = Vec<(String, String)>;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Query {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    input: Option<String>,
    #[serde(default)]
    project: bool,
    columns: Vec<String>,
    steps: Vec<Step>,
    // Optional source text is inert, even if a report came from someone else.
    // Refresh always evaluates the validated native steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    script: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    generated: Option<Generated>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    draft: Option<String>,
    #[serde(skip)]
    source: Option<Arc<Table>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) enum Generated {
    Calendar { field: String, first_month: i32 },
    Dax { formula: String },
}
impl Generated {
    pub(crate) fn evaluate(&self, source: &Arc<Table>, name: &str) -> Res<Table> {
        // Keep a calculated table's dependency set exact. Shared source
        // buffers, no second physical copy and no accidental page filters.
        let model = Book {
            tables: vec![source.clone()],
            ..Default::default()
        };
        match self {
            Self::Dax { formula } => model.dax_table(0, name, formula),
            Self::Calendar { field, first_month } => {
                model.calendar_table(0, index(source, field)?, *first_month)
            }
        }
    }
    pub(crate) fn attach(self, book: &mut Book, parent: usize, child: usize) {
        let q = Query {
            input: Some(book.tables[parent].name.clone()),
            columns: book.tables[child].columns.clone(),
            generated: Some(self),
            ..Default::default()
        };
        save_query(book, child, q);
    }
}
impl Query {
    pub(crate) fn transforms_source(&self) -> bool {
        self.project || !self.steps.is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Step {
    Transform(etl::Transform),
    Sort {
        field: String,
        ascending: bool,
    },
    Trim {
        field: String,
    },
    Case {
        field: String,
        upper: bool,
    },
    Replace {
        field: String,
        from: String,
        to: String,
    },
    Keep {
        field: String,
        op: usize,
        term: String,
    },
    Unique,
    Add {
        name: String,
        value: String,
    },
    Calculate {
        name: String,
        expr: String,
    },
    Rename {
        field: String,
        name: String,
    },
    Drop {
        field: String,
    },
}

fn index(t: &Table, field: &str) -> Res<usize> {
    t.columns
        .iter()
        .position(|name| name == field)
        .ok_or_else(|| {
            if crate::locale::english() {
                format!("Column “{field}” is missing.")
            } else {
                format!("Die Spalte „{field}“ fehlt.")
            }
        })
}

fn is_calculated(calc: &Formulas, field: &str) -> bool {
    calc.iter().any(|(name, _)| name == field)
}

fn recompute(data: &mut Table, formulas: &Formulas) -> Res<()> {
    for (name, expr) in formulas {
        let i = index(data, name)?;
        let values = formula::calculate(data, expr).map_err(|e| {
            if crate::locale::english() {
                format!("“{name}” · {e}")
            } else {
                format!("„{name}“: {e}")
            }
        })?;
        for (row, value) in data.rows.iter_mut().zip(values) {
            row[i] = value;
        }
    }
    Ok(())
}

fn validate_new_column(data: &Table, name: &str) -> Res<()> {
    if name.trim().is_empty() || name.len() > 4096 || data.unique(name) != name {
        return Err(tr(
            "Bitte einen neuen, eindeutigen Spaltennamen angeben.",
            "Enter a unique name for the new column.",
        )
        .into());
    }
    Ok(())
}

fn transformation_size(t: &Table, extra: usize) -> Res<()> {
    if extra > MAX_EXTRA
        || (extra > 0
            && t.rows
                .iter()
                .flatten()
                .map(String::len)
                .sum::<usize>()
                .saturating_add(extra)
                > MAX_EXTRA)
    {
        return Err(tr(
            "Das Ergebnis dieser Transformation wäre zu groß.",
            "The result of this transformation would be too large.",
        )
        .into());
    }
    Ok(())
}

impl Step {
    fn title(&self) -> String {
        match self {
            Self::Transform(op) => op.title(),
            Self::Sort { field, ascending } => {
                if crate::locale::english() {
                    format!(
                        "{field} · Sort {}",
                        if *ascending {
                            tr("aufsteigend", "ascending")
                        } else {
                            tr("absteigend", "descending")
                        }
                    )
                } else {
                    format!(
                        "{field} · {} sortieren",
                        if *ascending {
                            tr("aufsteigend", "ascending")
                        } else {
                            tr("absteigend", "descending")
                        }
                    )
                }
            }
            Self::Trim { field } => {
                if crate::locale::english() {
                    format!("{field} · Trim whitespace")
                } else {
                    format!("{field} · Leerzeichen entfernen")
                }
            }
            Self::Case { field, upper } => format!(
                "{field} · {}",
                if *upper {
                    tr("Großbuchstaben", "Uppercase")
                } else {
                    tr("Kleinbuchstaben", "Lowercase")
                }
            ),
            Self::Replace { field, from, to } => {
                if crate::locale::english() {
                    format!("{field} · Replace “{from}” with “{to}”")
                } else {
                    format!("{field} · „{from}“ durch „{to}“ ersetzen")
                }
            }
            Self::Keep { field, op, term } => {
                format!(
                    "{field} {} {term}",
                    crate::locale::ops().get(*op).unwrap_or(&"?")
                )
            }
            Self::Unique => tr("Duplikate entfernen", "Remove duplicates").into(),
            Self::Add { name, .. } => {
                if crate::locale::english() {
                    format!("{name} · New column")
                } else {
                    format!("{name} · neue Spalte")
                }
            }
            Self::Calculate { name, expr } => format!("{name} = {expr}"),
            Self::Rename { field, name } => format!("{field} → {name}"),
            Self::Drop { field } => {
                if crate::locale::english() {
                    format!("{field} · Remove column")
                } else {
                    format!("{field} · Spalte entfernen")
                }
            }
        }
    }

    fn structural(&self) -> bool {
        if let Self::Transform(op) = self {
            return op.structural();
        }
        matches!(
            self,
            Self::Add { .. } | Self::Rename { .. } | Self::Drop { .. } | Self::Calculate { .. }
        )
    }

    fn apply(&self, t: &mut Table, formulas: &mut Formulas, scope: Scope<'_>) -> Res<()> {
        match self {
            Self::Transform(op) => op.apply(t, formulas, scope)?,
            Self::Sort { field, ascending } => {
                let col = index(t, field)?;
                let order = dataview::permutation(t, col, *ascending);
                let mut old = std::mem::take(&mut t.rows);
                t.rows = order
                    .into_iter()
                    .map(|i| std::mem::take(&mut old[i]))
                    .collect();
            }
            Self::Unique => {
                let mut flags = dataview::unique_rows(t).into_iter();
                t.rows.retain(|_| flags.next().unwrap_or(true));
            }
            Self::Keep { field, op, term } => {
                let col = index(t, field)?;
                if *op >= OPS.len()
                    || (*op == 13 && crate::relative::span(term).is_none())
                    || (matches!(*op, 2 | 3 | 11 | 12) && number(term).is_none())
                {
                    return Err(tr(
                        "Bitte einen passenden Filterwert angeben.",
                        "Enter a valid filter value.",
                    )
                    .into());
                }
                if (7..=10).contains(op) {
                    let date = match op {
                        7 => format!("{term}-01-01"),
                        8 => {
                            let (year, quarter) = term.split_once(" Q").ok_or(tr(
                                "Bitte ein Quartal im Format JJJJ Q1 angeben.",
                                "Enter a quarter as YYYY Q1.",
                            ))?;
                            let month = match quarter {
                                "1" => 1,
                                "2" => 4,
                                "3" => 7,
                                "4" => 10,
                                _ => {
                                    return Err(tr(
                                        "Quartal muss Q1 bis Q4 sein.",
                                        "Quarter must be Q1 to Q4.",
                                    )
                                    .into())
                                }
                            };
                            format!("{year}-{month:02}-01")
                        }
                        9 => format!("{term}-01"),
                        _ => term.clone(),
                    };
                    if date_label(&date, *op - 6).as_deref() != Some(term.as_str()) {
                        return Err(tr(
                            "Bitte den Zeitraum im angegebenen Format eingeben.",
                            "Enter the period in the specified format.",
                        )
                        .into());
                    }
                }
                let filter = Filter {
                    col,
                    op: *op,
                    term: term.clone(),
                    ..Default::default()
                };
                if *op == 13 {
                    let today = crate::relative::today();
                    let n = crate::relative::span(term).unwrap_or_default();
                    t.rows
                        .retain(|r| crate::relative::last_days(&r[col], n, today));
                } else {
                    t.rows.retain(|r| filter.matches(&r[col]));
                }
            }
            Self::Trim { field } | Self::Case { field, .. } | Self::Replace { field, .. } => {
                if is_calculated(formulas, field) {
                    return Err(tr("Berechnete Werte werden automatisch aktualisiert. Bitte die Formel in den Abfrageschritten bearbeiten.","Calculated values update automatically. Edit the formula under Query steps.").into());
                }
                let col = index(t, field)?;
                if let Self::Replace { from, to, .. } = self {
                    if from.is_empty() || from == to {
                        return Err(tr(
                            "Bitte einen Suchtext und einen abweichenden Ersatz angeben.",
                            "Enter a search term and a different replacement.",
                        )
                        .into());
                    }
                    let n = t
                        .rows
                        .iter()
                        .map(|r| r[col].matches(from).count())
                        .sum::<usize>();
                    transformation_size(t, n.saturating_mul(to.len().saturating_sub(from.len())))?;
                }
                for row in &mut t.rows {
                    row[col] = match self {
                        Self::Trim { .. } => row[col].trim().to_owned(),
                        Self::Case { upper: true, .. } => row[col].to_uppercase(),
                        Self::Case { upper: false, .. } => row[col].to_lowercase(),
                        Self::Replace { from, to, .. } => row[col].replace(from, to),
                        _ => unreachable!(),
                    };
                }
                recompute(t, formulas)?;
            }
            Self::Add { name, value } | Self::Calculate { name, expr: value } => {
                validate_new_column(t, name)?;
                if t.columns.len() >= 1024
                    || t.rows.len().saturating_mul(t.columns.len() + 1) > 4_000_000
                {
                    return Err(tr("Die bearbeitete Tabelle überschreitet 1.024 Spalten oder vier Millionen Zellen.","The transformed table exceeds 1,024 columns or four million cells.").into());
                }
                let values = if matches!(self, Self::Calculate { .. }) {
                    let values = formula::calculate(t, value)?;
                    transformation_size(t, values.iter().map(String::len).sum())?;
                    formulas.push((name.clone(), value.clone()));
                    values
                } else {
                    transformation_size(t, t.rows.len().saturating_mul(value.len()))?;
                    vec![value.clone(); t.rows.len()]
                };
                t.columns.push(name.clone());
                for (row, value) in t.rows.iter_mut().zip(values) {
                    row.push(value);
                }
            }
            Self::Rename { field, name } => {
                let i = index(t, field)?;
                if name.trim().is_empty()
                    || name.trim() != name
                    || name.len() > 4096
                    || t.columns
                        .iter()
                        .enumerate()
                        .any(|(j, n)| j != i && n.to_lowercase() == name.to_lowercase())
                {
                    return Err(tr(
                        "Bitte einen eindeutigen Spaltennamen eingeben.",
                        "Enter a unique column name.",
                    )
                    .into());
                }
                t.columns[i] = name.clone();
                for (n, expression) in formulas.iter_mut() {
                    if n == field {
                        *n = name.clone();
                    }
                    *expression = formula::renamed(expression, field, name);
                }
                // Validate escaped, expanded references before committing the rename.
                let schema = Table {
                    columns: t.columns.clone(),
                    ..Default::default()
                };
                for (_, expr) in formulas.iter() {
                    formula::calculate(&schema, expr)?;
                }
            }
            Self::Drop { field } => {
                if t.columns.len() < 2 {
                    return Err(tr(
                        "Eine Tabelle braucht mindestens eine Spalte.",
                        "A table must have at least one column.",
                    )
                    .into());
                }
                let i = index(t, field)?;
                let mut schema = Table {
                    columns: t.columns.clone(),
                    ..Default::default()
                };
                schema.columns.remove(i);
                formulas.retain(|(n, _)| n != field);
                for (n, expr) in formulas.iter() {
                    if formula::calculate(&schema, expr).is_err() {
                        return Err(if crate::locale::english() {
                            format!(
                                "“{n}” needs “{field}”. Change or remove the calculation first."
                            )
                        } else {
                            format!("„{field}“ wird für „{n}“ benötigt. Ändern oder entfernen Sie zuerst diese Berechnung.")
                        });
                    }
                }
                t.columns.remove(i);
                for row in &mut t.rows {
                    row.remove(i);
                }
            }
        }
        Ok(())
    }
}

fn operation_count(steps: &[Step]) -> usize {
    steps
        .iter()
        .map(|s| {
            if let Step::Transform(etl::Transform::Let(p)) = s {
                p.count()
            } else {
                1
            }
        })
        .sum()
}
impl Query {
    fn run(&self, t: &mut Table, scope: Scope<'_>) -> Res<Formulas> {
        if operation_count(&self.steps) > MAX_STEPS {
            return Err(if crate::locale::english() {
                format!("Each table supports up to {MAX_STEPS} query steps.")
            } else {
                format!("Pro Tabelle sind höchstens {MAX_STEPS} Abfrageschritte möglich.")
            });
        }
        let mut formulas = Vec::new();
        for (i, step) in self.steps.iter().enumerate() {
            step.apply(t, &mut formulas, scope).map_err(|e| {
                if crate::locale::english() {
                    format!("Step {} · {e}", i + 1)
                } else {
                    format!("Schritt {}: {e}", i + 1)
                }
            })?;
        }
        Ok(formulas)
    }

    fn formulas(&self, t: &Table, tables: &[Arc<Table>]) -> Res<Formulas> {
        if self.steps.is_empty() {
            return Ok(Vec::new());
        }
        let mut schema = Table {
            columns: self.columns.clone(),
            ..Default::default()
        };
        let formulas = self.run(
            &mut schema,
            Scope {
                tables,
                locals: None,
                schema: true,
            },
        )?;
        if schema.columns != t.columns {
            return Err(if crate::locale::english() {
                format!(
                    "The query does not match the columns in table “{}”.",
                    t.name
                )
            } else {
                format!(
                    "Abfrage und Spalten der Tabelle „{}“ stimmen nicht überein.",
                    t.name
                )
            });
        }
        Ok(formulas)
    }
}

pub fn validate(book: &Book) -> Res<()> {
    if book.queries.len() > book.tables.len() {
        return Err(tr("Abfrage ohne Tabelle.", "Query without a table.").into());
    }
    cross::validate_dependencies(book)?;
    for (q, t) in book.queries.iter().zip(&book.tables) {
        if [q.script.as_deref(), q.draft.as_deref()]
            .into_iter()
            .flatten()
            .any(|s| s.len() > m::MAX_BYTES)
        {
            return Err(tr(
                "M-Entwurf überschreitet 256 KiB.",
                "M draft exceeds 256 KiB.",
            )
            .into());
        }
        q.formulas(t, &book.tables)?;
    }
    Ok(())
}

pub fn on_delete(book: &mut Book, index: usize) {
    if index < book.queries.len() {
        book.queries.remove(index);
    }
}

fn save_query(book: &mut Book, tab: usize, query: Query) {
    if tab >= book.queries.len() {
        book.queries.resize_with(tab + 1, Query::default);
    }
    book.queries[tab] = query;
}

/// Commit an entire transformation to a temporary book, and make it one undo step.
/// Arc::make_mut incurs a copy only for the target table, never for the other tables.
pub fn append(studio: &mut Studio, step: Step) -> Res<()> {
    let tab = studio.tab;
    let t = &studio.book.tables[tab];
    let mut q = studio.book.queries.get(tab).cloned().unwrap_or_default();
    if operation_count(&q.steps) >= MAX_STEPS {
        return Err(if crate::locale::english() {
            format!("Each table supports up to {MAX_STEPS} steps.")
        } else {
            format!("Pro Tabelle sind höchstens {MAX_STEPS} Schritte möglich.")
        });
    }
    if q.steps.is_empty() {
        q.columns = t.columns.clone();
        q.source = Some(t.clone());
    }
    let scope = Scope::live(&studio.book.tables);
    let mut formulas = q.formulas(t, scope.tables)?;
    let mut book = studio.book.clone();
    if let Step::Drop { field } = &step {
        let i = index(t, field)?;
        let mut schema = Table {
            columns: t.columns.clone(),
            ..Default::default()
        };
        step.apply(
            &mut schema,
            &mut formulas,
            Scope {
                schema: true,
                ..scope
            },
        )?;
        book.remove_column(tab, i);
    } else {
        step.apply(Arc::make_mut(&mut book.tables[tab]), &mut formulas, scope)?;
        if let Step::Rename { field, name } = &step {
            book.rename_measure_fields(tab, field, name);
        }
    }
    q.steps.push(step);
    save_query(&mut book, tab, q);
    cascade(&mut book, &[tab])?;
    book.validate_measures()?;
    book.validate_inline_change(&studio.book, None)?;
    studio.mark();
    studio.book = book;
    studio.row = None;
    studio.safe_indices();
    studio.status = if crate::locale::english() {
        format!("Step applied · {} rows", studio.book.tables[tab].rows.len())
    } else {
        format!(
            "Schritt übernommen · {} Zeilen",
            studio.book.tables[tab].rows.len()
        )
    };
    Ok(())
}

pub fn calculated(book: &Book, tab: usize) -> Formulas {
    book.queries
        .get(tab)
        .and_then(|q| q.formulas(&book.tables[tab], &book.tables).ok())
        .unwrap_or_default()
}

pub fn edited_row(book: &Book, tab: usize, values: &[String]) -> Res<Vec<String>> {
    let mut one = Table {
        columns: book.tables[tab].columns.clone(),
        rows: vec![values.to_owned()],
        ..Default::default()
    };
    if one.columns.len() != values.len() {
        return Err(tr("Unvollständige Zeile.", "Incomplete row.").into());
    }
    if let Some(q) = book.queries.get(tab) {
        let formulas = q.formulas(&one, &book.tables)?;
        recompute(&mut one, &formulas)?;
    }
    Ok(one.rows.remove(0))
}

pub fn manual_change(book: &mut Book, tab: usize) {
    if let Some(q) = book.queries.get_mut(tab) {
        q.source = None;
    }
}

/// A migrated layout contains a subset of a source's fields, in report order.
pub fn project_fields(book: &mut Book) {
    book.queries = book
        .tables
        .iter()
        .map(|t| Query {
            columns: t.columns.clone(),
            project: true,
            ..Default::default()
        })
        .collect();
}

fn reorder_source(t: &mut Table, columns: &[String], project: bool) -> Res<()> {
    if t.columns == columns {
        return Ok(());
    }
    if !project && t.columns.len() != columns.len() {
        let missing: Vec<_> = columns
            .iter()
            .filter(|n| !t.columns.contains(n))
            .take(8)
            .map(|name| name.chars().take(80).collect::<String>())
            .collect();
        let added: Vec<_> = t
            .columns
            .iter()
            .filter(|n| !columns.contains(n))
            .take(8)
            .map(|name| name.chars().take(80).collect::<String>())
            .collect();
        return Err(format!(
            "{} · {} [{}] · {} [{}]",
            tr("Quellstruktur geändert", "Source schema changed"),
            tr("Fehlend", "Missing"),
            missing.join(", "),
            tr("Neu", "Added"),
            added.join(", ")
        ));
    }
    if t.columns.iter().collect::<HashSet<_>>().len() != t.columns.len()
        || columns.iter().collect::<HashSet<_>>().len() != columns.len()
    {
        return Err(tr(
            "Die Anzahl oder Eindeutigkeit der Quellspalten hat sich geändert.",
            "The number or uniqueness of source columns has changed.",
        )
        .into());
    }
    let order = columns
        .iter()
        .map(|n| index(t, n))
        .collect::<Res<Vec<_>>>()?;
    for row in &mut t.rows {
        let mut values = std::mem::take(row);
        *row = order
            .iter()
            .map(|&i| std::mem::take(&mut values[i]))
            .collect();
    }
    t.columns = columns.to_owned();
    Ok(())
}

pub fn refresh(book: &mut Book, tab: usize, t: Table) -> Res<()> {
    refresh_many(book, vec![(tab, t)])
}
fn refresh_one(book: &mut Book, tab: usize, mut t: Table) -> Res<()> {
    let target = book
        .tables
        .get(tab)
        .ok_or(tr("Die Tabelle fehlt.", "Table missing."))?;
    if t.rows.iter().any(|r| r.len() != t.columns.len()) {
        return Err(tr("Unvollständige Datenzeile.", "Incomplete data row.").into());
    }
    t.name = target.name.clone();
    if let Some(q) = book
        .queries
        .get_mut(tab)
        .filter(|q| q.project || !q.steps.is_empty())
    {
        reorder_source(&mut t, &q.columns, q.project)?;
        let source = Arc::new(t);
        let mut data = (*source).clone();
        q.run(&mut data, Scope::live(&book.tables))?;
        if data.columns != target.columns {
            return Err(tr(
                "Die Ergebnisspalten der Abfrage haben sich geändert.",
                "The query returned different columns.",
            )
            .into());
        }
        q.source = Some(source);
        t = data;
    } else if t.columns != target.columns {
        reorder_source(&mut t, &target.columns, false)?;
    }
    book.tables[tab] = Arc::new(t);
    Ok(())
}

fn revise(studio: &mut Studio, steps: Vec<Step>) -> Res<()> {
    let index = studio.tab;
    let target = &studio.book.tables[index];
    let mut q = studio
        .book
        .queries
        .get(index)
        .cloned()
        .ok_or(reload_message())?;
    if q.steps == steps {
        return Ok(());
    }

    let mut next;
    if q.input.is_some() {
        q.source = Some(cross::source(&studio.book, &q)?);
    }
    if let Some(source) = &q.source {
        next = (**source).clone();
        q.steps = steps;
        q.run(&mut next, Scope::live(&studio.book.tables))?;
        if next.columns != target.columns {
            return Err(tr("Diese Änderung würde das Tabellenschema verändern. Bitte Spalten in der Tabelle bearbeiten.","This change would alter the table schema. Edit columns in table view.").into());
        }
    } else {
        // After reopening a file, formula edits remain possible if they cannot
        // change filtering, ordering or duplicate removal in subsequent steps.
        if q.steps.len() != steps.len() {
            return Err(reload_message().into());
        }
        for (i, (a, b)) in q.steps.iter().zip(&steps).enumerate() {
            if a == b {
                continue;
            }
            if !matches!((a,b), (Step::Calculate{name, ..},Step::Calculate{name: new_name,..}) if name == new_name)
                || steps[i + 1..].iter().any(|s| {
                    matches!(
                        s,
                        Step::Keep { .. } | Step::Sort { .. } | Step::Unique | Step::Transform(_)
                    )
                })
            {
                return Err(reload_message().into());
            }
        }
        next = (**target).clone();
        q.steps = steps;
        let formulas = q.formulas(&next, &studio.book.tables)?;
        recompute(&mut next, &formulas)?;
    }
    next.name.clone_from(&target.name);
    let mut book = studio.book.clone();
    book.tables[index] = Arc::new(next);
    save_query(&mut book, index, q);
    cascade(&mut book, &[index])?;
    book.validate_measures()?;
    book.validate_inline_change(&studio.book, None)?;
    studio.mark();
    studio.book = book;
    studio.row = None;
    studio.search_data.clear();
    studio.status = tr("Abfrage neu ausgeführt", "Query rerun").into();
    Ok(())
}

#[derive(Clone, Default)]
struct Editor {
    script: Option<script::Editor>,
    show_script: bool,
    target: std::sync::Weak<Table>,
    step: Option<usize>,
    kind: usize,
    column: usize,
    op: usize,
    first: String,
    second: String,
    error: String,
}

impl Editor {
    fn new(t: &Arc<Table>) -> Self {
        Self {
            target: Arc::downgrade(t),
            ..Self::default()
        }
    }

    fn select(&mut self, n: usize, step: &Step) {
        self.step = Some(n);
        self.error.clear();
        self.first.clear();
        self.second.clear();
        match step {
            Step::Calculate { expr, .. } => self.first.clone_from(expr),
            Step::Keep { op, term, .. } => {
                self.op = *op;
                self.first.clone_from(term);
            }
            Step::Replace { from, to, .. } => {
                self.first.clone_from(from);
                self.second.clone_from(to);
            }
            Step::Add { value, .. } => self.first.clone_from(value),
            _ => {}
        }
    }

    fn fields(&mut self, ui: &mut Ui, index: usize) {
        match index {
            0 => {
                combo(ui, "step_ops", &OPS, &mut self.op);
                if !matches!(self.op, 5 | 6) {
                    ui.add(
                        TextEdit::singleline(&mut self.first).hint_text(match self.op {
                            13 => tr("Anzahl Tage", "Number of days"),
                            7 => tr("JJJJ", "YYYY"),
                            8 => tr("JJJJ Q1", "YYYY Q1"),
                            9 => tr("JJJJ-MM", "YYYY-MM"),
                            10 => tr("JJJJ-MM-TT", "YYYY-MM-DD"),
                            _ => tr("Filterwert", "Filter value"),
                        }),
                    );
                }
            }
            1 => {
                ui.add(TextEdit::singleline(&mut self.first).hint_text(tr("Suchen nach", "Find")));
                ui.add(
                    TextEdit::singleline(&mut self.second)
                        .hint_text(tr("Ersetzen durch", "Replace with")),
                );
            }
            8 => {
                ui.label(tr("Formel", "Formula"));
                ui.add(
                    TextEdit::multiline(&mut self.first)
                        .code_editor()
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
            }
            9 => {
                ui.label(tr("Startwert", "Initial value"));
                ui.text_edit_singleline(&mut self.first);
            }
            _ => {}
        }
    }

    fn new_step(&mut self, ui: &mut Ui, t: &Table) -> Option<Step> {
        ui.strong(tr("Schritt hinzufügen", "Add step"));
        let choices = [
            tr("Zeilen filtern", "Filter rows"),
            tr("Werte ersetzen", "Replace values"),
            tr("Leerzeichen entfernen", "Trim whitespace"),
            tr("Großbuchstaben", "Uppercase"),
            tr("Kleinbuchstaben", "Lowercase"),
            tr("Aufsteigend sortieren", "Sort ascending"),
            tr("Absteigend sortieren", "Sort descending"),
            tr("Duplikate entfernen", "Remove duplicates"),
        ];
        if combo(ui, "transform", &choices, &mut self.kind) {
            self.first.clear();
            self.second.clear();
            self.error.clear();
        }
        if self.kind != 7 {
            ui.label(tr("Spalte", "Column"));
            combo(ui, "step_column", &t.columns, &mut self.column);
        }
        let field = t.columns[self.column].clone();
        self.fields(ui, self.kind);
        ui.add_space(5.);
        if !primary(ui, tr("Schritt hinzufügen", "Add step")) {
            return None;
        }
        Some(match self.kind {
            0 => Step::Keep {
                field,
                op: self.op,
                term: if !matches!(self.op, 5 | 6) {
                    self.first.clone()
                } else {
                    String::new()
                },
            },
            1 => Step::Replace {
                field,
                from: self.first.clone(),
                to: self.second.clone(),
            },
            2 => Step::Trim { field },
            3 | 4 => Step::Case {
                field,
                upper: self.kind == 3,
            },
            5 | 6 => Step::Sort {
                field,
                ascending: self.kind == 5,
            },
            _ => Step::Unique,
        })
    }

    fn existing(&mut self, ui: &mut Ui, q: &Query, n: usize) -> Option<Vec<Step>> {
        let s = &q.steps[n];
        ui.strong(if crate::locale::english() {
            format!("Edit step {}", n + 1)
        } else {
            format!("Schritt {} bearbeiten", n + 1)
        });
        ui.add(Label::new(s.title()).wrap());
        ui.add_space(5.);
        let loaded = q.source.is_some() || q.input.is_some();
        let kind = match s {
            Step::Calculate { .. } => Some(8),
            Step::Add { .. } => Some(9),
            Step::Replace { .. } => Some(1),
            Step::Keep { .. } => Some(0),
            _ => None,
        };
        let mut next = None;
        if let Some(kind) = kind {
            self.fields(ui, kind);
            if ui
                .add_enabled(
                    loaded || kind == 8,
                    Button::new(tr("Änderung übernehmen", "Apply change")),
                )
                .clicked()
            {
                let mut steps = q.steps.clone();
                match &mut steps[n] {
                    Step::Calculate { expr, .. } => *expr = self.first.trim().to_owned(),
                    Step::Keep { op, term, .. } => {
                        *op = self.op;
                        *term = if !matches!(self.op, 5 | 6) {
                            self.first.clone()
                        } else {
                            String::new()
                        };
                    }
                    Step::Replace { from, to, .. } => {
                        from.clone_from(&self.first);
                        to.clone_from(&self.second);
                    }
                    Step::Add { value, .. } => value.clone_from(&self.first),
                    _ => {}
                }
                next = Some(steps);
            }
        }
        if s.structural() {
            ui.small(tr(
                "Spalten lassen sich in der Tabellenansicht umbenennen oder entfernen.",
                "Rename or remove columns in table view.",
            ));
        } else {
            ui.add_space(5.);
            ui.horizontal_wrapped(|ui| {
                for (other, text) in [
                    (n.checked_sub(1), tr("Nach oben", "Move up")),
                    (Some(n + 1), tr("Nach unten", "Move down")),
                ] {
                    if ui
                        .add_enabled(
                            loaded && other.is_some_and(|j| j < q.steps.len()),
                            Button::new(text),
                        )
                        .clicked()
                    {
                        let mut steps = q.steps.clone();
                        steps.swap(n, other.unwrap());
                        next = Some(steps);
                    }
                }
                if ui
                    .add_enabled(loaded, Button::new(tr("Schritt entfernen", "Remove step")))
                    .clicked()
                {
                    let mut steps = q.steps.clone();
                    steps.remove(n);
                    next = Some(steps);
                }
            });
        }
        if !loaded {
            ui.small(reload_message());
        }
        if ui
            .link(tr("Zurück zu neuen Schritten", "Back to new steps"))
            .clicked()
        {
            self.step = None;
            self.error.clear();
            self.first.clear();
            self.second.clear();
        }
        next
    }
}

impl Studio {
    pub fn query_editor(&mut self, ui: &mut Ui, r: Rect) {
        self.surface(ui,r,tr("Abfrageschritte","Query steps"),|this,ui| {
            let names: Vec<_> = this.book.tables.iter().map(|t|t.name.as_str()).collect();
            let changed = combo(ui, "query_tab", &names, &mut this.tab);
            if changed { this.col=0; this.row=None; this.search_data.clear(); }
            let t = this.book.tables[this.tab].clone();
            let q = this.book.queries.get(this.tab).cloned().unwrap_or_default();
            let mut reset = false;
            let id = ui.id().with("query_edit");
            let mut editor = ui.data(|d|d.get_temp::<Editor>(id))
                .filter(|s| !changed && s.target.ptr_eq(&Arc::downgrade(&t)))
                .unwrap_or_else(||Editor::new(&t));
            ui.horizontal_wrapped(|ui|{
                if ui.button(tr("Zur Tabelle","View table")).clicked() { this.show(5); }
                if ui.button(tr("Spalte berechnen","Calculate column")).clicked() { this.show(6); }
                if let Some(name)=&q.input{
                    ui.label(format!("{} · {name}",tr("Lokale Quelle","Local source")));
                    if ui.button(tr("Zur Quelle","Go to source")).clicked(){
                        if let Ok(i)=Scope::live(&this.book.tables).locate(name){this.tab=i;this.row=None;this.col=0;this.search_data.clear();this.show(5);reset=true; }
                    }
                    if ui.button(tr("Abfrage lösen","Detach query")).on_hover_text(tr("Ergebnis als normale Tabelle behalten. Die Abfrageschritte werden entfernt.","Keep the result as an ordinary table and remove the query steps.")).clicked(){
                        this.mark();
                        this.book.queries[this.tab]=Query::default();
                        this.status=tr("Abfrage gelöst. Tabelle kann bearbeitet werden.","Query detached. You can edit the table.").into();
                        reset=true;
                    }
                } else if ui.button(tr("Quelle aktualisieren","Refresh source")).clicked() { this.act(36); }
                if ui.selectable_label(editor.show_script,tr("M-Editor","M editor")).clicked() {
                    editor.show_script = !editor.show_script;
                }
                ui.label(if crate::locale::english() { format!("{} rows   ·   {} columns   ·   {} steps",t.rows.len(),t.columns.len(),operation_count(&q.steps)) } else { format!("{} Zeilen   ·   {} Spalten   ·   {} Schritte",t.rows.len(),t.columns.len(),operation_count(&q.steps)) });
            });
            if reset{ui.data_mut(|d| d.remove::<Editor>(id));ui.ctx().request_repaint();return;}
            if let Some(generator)=&q.generated{
                match generator {
                    Generated::Calendar{field,first_month}=>{ui.label(format!("{} · {field} · {} {first_month}",tr("Kalender","Calendar"),tr("GJ-Startmonat","FY start month")));},
                    Generated::Dax{formula}=>{ui.monospace(format!("DAX · {formula}"));}
                }
            }
            ui.collapsing(tr("Abfrageabhängigkeiten","Query dependencies"), |ui|{
                cross::dependencies(ui,&this.book,this.tab);
            });
            if editor.show_script {
                let script = editor.script.get_or_insert_with(|| script::Editor::new(&q));
                if script.show(ui,this,&q,&t) {
                    ui.data_mut(|d| d.remove::<Editor>(id));
                    ui.ctx().request_repaint();
                }else{ui.data_mut(|d| d.insert_temp(id,editor));}
                return;
            }
            ui.small(tr("Die Reihenfolge gilt bei jeder Aktualisierung. Änderungen wirken auf alle Zeilen der Tabelle und lassen sich rückgängig machen.","Steps run in order on every refresh. Changes affect all rows in the table. You can undo them."));
            ui.add_space(7.);
            let mut add = None;
            let mut revision = None;
            ui.columns(2,|cols|{
                Frame::new().fill(paper()).stroke((1.,edge_color())).corner_radius(5).inner_margin(12).show(&mut cols[0],|ui|{
                    ui.set_min_width(ui.available_width());
                    ui.strong(tr("Angewendete Schritte","Applied steps"));
                    ui.separator();
                    ScrollArea::vertical().id_salt("steps").max_height(240.).auto_shrink([false,true]).show(ui,|ui|{
                        ui.label(RichText::new(tr("Quelle","Source")).color(accent()));
                        if q.steps.is_empty() { ui.small(tr("Hier erscheinen Transformationen und Formeln.","Transformations and formulas appear here.")); }
                        for (i,s) in q.steps.iter().enumerate() {
                            let name = format!("{}. {}",i+1,s.title());
                            let resp = ui.add_sized([ui.available_width(),24.],Button::new(&name).selected(editor.step==Some(i)).truncate()).on_hover_text(&name);
                            if resp.clicked() { editor.select(i,s); }
                        }
                    });
                    if ui.link(tr("+  Neuer Schritt","+  New step")).clicked() {
                        editor=Editor{script:editor.script.take(),..Editor::new(&t)};
                    }
                });
                Frame::new().fill(paper()).stroke((1.,edge_color())).corner_radius(5).inner_margin(12).show(&mut cols[1],|ui|{
                    ui.set_min_width(ui.available_width());
                    if let Some(i)=editor.step.filter(|&n|n<q.steps.len()) {
                        revision=editor.existing(ui,&q,i);
                    } else { add=editor.new_step(ui,&t); }
                });
            });
            if let Some(result)=add.map(|s|append(this,s)).or_else(||revision.map(|v|revise(this,v))) {
                match result {
                    Ok(()) => { ui.data_mut(|d|d.remove::<Editor>(id));ui.ctx().request_repaint();return; }
                    Err(e) => editor.error=e,
                }
            }
            if !editor.error.is_empty() { ui.colored_label(crate::ui::error_text(),&editor.error); }
            ui.data_mut(|d|d.insert_temp(id,editor));
            ui.add_space(10.);
            ui.strong(tr("Ergebnis · erste 20 Zeilen ohne Seitenfilter","Result · First 20 rows without page filters"));
            Frame::new().fill(paper()).stroke((1.,edge_color())).corner_radius(5).inner_margin(10).show(ui,|ui|{
                ScrollArea::both().id_salt("query_result").max_height(260.).auto_shrink([false,true]).show(ui,|ui|{
                    Grid::new("result").striped(true).min_col_width(105.).max_col_width(185.).show(ui,|ui|{
                        for col in &t.columns { ui.add(Label::new(RichText::new(col).strong().color(accent())).truncate()); }
                        ui.end_row();
                        for row in t.rows.iter().take(20) {
                            for cell in row { ui.add(Label::new(cell.chars().take(200).collect::<String>()).truncate()); }
                            ui.end_row();
                        }
                    });
                });
            });
        });
    }
}

#[test]
fn generated_date_and_summary_tables_refresh_together_and_roll_back_on_error() {
    let mut b = Book::default();
    b.add(import::parse("Orders", "Day;Qty\n2024-01-02;5").unwrap());
    let day = Generated::Calendar {
        field: "Day".into(),
        first_month: 4,
    };
    let calc = Generated::Dax {
        formula: r#"SUMMARIZE(Orders,[Day],"Sales",SUM([Qty]))"#.into(),
    };
    b.add(day.evaluate(&b.tables[0], "Calendar").unwrap());
    day.attach(&mut b, 0, 1);
    b.add(calc.evaluate(&b.tables[0], "Daily").unwrap());
    calc.attach(&mut b, 0, 2);
    b.validate().unwrap();
    let mut loaded: Book = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
    rename_table(&mut loaded, "Orders", "Orders USA");
    Arc::make_mut(&mut loaded.tables[0]).name = "Orders USA".into();
    let updated =
        import::parse("Input", "Day;Qty\n2024-01-02;2\n2024-01-02;3\n2025-01-03;9").unwrap();
    refresh(&mut loaded, 0, updated).unwrap();
    assert_eq!(loaded.tables[1].rows.len(), 731);
    assert_eq!(
        loaded.tables[2].rows,
        [["2024-01-02", "5"], ["2025-01-03", "9"]]
    );
    let saved = serde_json::to_vec(&loaded).unwrap();
    assert!(refresh(
        &mut loaded,
        0,
        import::parse("Input", "Day;Qty\nnot-a-date;2").unwrap()
    )
    .is_err());
    assert_eq!(serde_json::to_vec(&loaded).unwrap(), saved);
}
#[test]
fn raw_file_schema_reorders_by_name_and_rejects_replaced_fields() {
    let mut b = Book::default();
    b.add(import::parse("Input", "A;B\nfoo;1").unwrap());
    refresh(&mut b, 0, import::parse("New", "B;A\n2;bar").unwrap()).unwrap();
    assert_eq!(b.tables[0].rows, [["bar", "2"]]);
    let e = refresh(&mut b, 0, import::parse("New", "X;B;Y\nabc;3;foo").unwrap()).unwrap_err();
    assert!(e.contains('A') && e.contains('X') && e.contains('Y'));
    assert_eq!(b.tables[0].rows, [["bar", "2"]]);
}
#[cfg(test)]
mod tests {
    use super::*;
    fn source() -> Studio {
        let mut s = Studio::new(None);
        s.book.add(
            import::parse(
                "Absatz",
                "Ort;Preis;Anzahl\n Bonn ;10;2\n Bonn ;10;2\nKöln;2,5;3",
            )
            .unwrap(),
        );
        s
    }
    fn calc(name: &str, expr: &str) -> Step {
        Step::Calculate {
            name: name.into(),
            expr: expr.into(),
        }
    }

    #[test]
    fn replay_by_source_names_after_reopen_includes_cleanup_and_formulas() {
        let mut s = source();
        for step in [
            Step::Trim {
                field: "Ort".into(),
            },
            Step::Unique,
            Step::Rename {
                field: "Ort".into(),
                name: "Stadt".into(),
            },
            calc("Netto", "[Preis]*[Anzahl]"),
            calc("Brutto", "RUNDEN([Netto]*(1+19%);2)"),
            Step::Keep {
                field: "Netto".into(),
                op: 2,
                term: "8".into(),
            },
            Step::Sort {
                field: "Netto".into(),
                ascending: false,
            },
        ] {
            append(&mut s, step).unwrap();
        }
        assert_eq!(
            s.book.tables[0].rows,
            vec![["Bonn", "10", "2", "20", "23,8"]]
        );
        let raw = serde_json::to_string(&s.book).unwrap();
        assert!(!raw.contains("Köln") && !raw.contains(" Bonn "));
        let mut loaded: Book = serde_json::from_str(&raw).unwrap();
        assert!(loaded.queries[0].source.is_none());
        loaded.validate().unwrap();
        let other = import::parse(
            "Neue Datei",
            "Anzahl;Preis;Ort\n3;6; Hamburg \n3;6; Hamburg \n9;2,5;Dresden\n1;1;Nürnberg",
        )
        .unwrap();
        refresh(&mut loaded, 0, other).unwrap();
        assert_eq!(loaded.tables[0].name, "Absatz");
        assert_eq!(
            loaded.tables[0].columns,
            ["Stadt", "Preis", "Anzahl", "Netto", "Brutto"]
        );
        assert_eq!(
            loaded.tables[0].rows,
            vec![
                ["Dresden", "2,5", "9", "22,5", "26,78"],
                ["Hamburg", "6", "3", "18", "21,42"]
            ]
        );
        loaded.validate().unwrap();
    }

    #[test]
    fn dependent_computations_follow_renames_and_ignore_stale_values() {
        let mut s = source();
        append(&mut s, calc("Netto", "[preis]*[Anzahl]")).unwrap();
        append(&mut s, calc("Kopie", "[netto]*2")).unwrap();
        append(
            &mut s,
            Step::Rename {
                field: "Preis".into(),
                name: "€]".into(),
            },
        )
        .unwrap();
        append(
            &mut s,
            Step::Rename {
                field: "Netto".into(),
                name: "Gesamt".into(),
            },
        )
        .unwrap();
        let values = ["West", "8", "3", "12", "24"].map(str::to_string);
        assert_eq!(
            edited_row(&s.book, 0, &values).unwrap(),
            ["West", "8", "3", "24", "48"]
        );
        let previous = serde_json::to_vec(&s.book).unwrap();
        let n = s.history.len();
        assert!(append(
            &mut s,
            Step::Drop {
                field: "€]".into()
            }
        )
        .is_err());
        assert!(append(
            &mut s,
            Step::Trim {
                field: "Gesamt".into()
            }
        )
        .is_err());
        assert_eq!(s.history.len(), n);
        assert_eq!(serde_json::to_vec(&s.book).unwrap(), previous);
        let fresh = import::parse("Lieferung", "Ort;Preis;Anzahl\nWest;5;4").unwrap();
        refresh(&mut s.book, 0, fresh).unwrap();
        assert_eq!(s.book.tables[0].rows[0], ["West", "5", "4", "20", "40"]);
    }

    #[test]
    fn failing_refresh_and_formula_revision_are_atomic() {
        let mut s = source();
        append(&mut s, calc("Quotient", "[Anzahl]/[Preis]")).unwrap();
        let before = serde_json::to_string(&s.book).unwrap();
        for candidate in ["Ort;Preis;Anzahl\nB;0;2", "Ort;Preis;Stück\nB;1;3"] {
            let other = import::parse("x", candidate).unwrap();
            assert!(refresh(&mut s.book, 0, other).is_err());
            assert_eq!(before, serde_json::to_string(&s.book).unwrap());
        }
        let count = s.history.len();
        assert!(revise(&mut s, vec![calc("Quotient", "[Quotient]")]).is_err());
        assert_eq!(s.history.len(), count);
        assert_eq!(before, serde_json::to_string(&s.book).unwrap());
        revise(&mut s, vec![calc("Quotient", "[Preis] / [Anzahl]")]).unwrap();
        assert_eq!(s.book.tables[0].rows[0][3], "5");
        s.undo(false);
        assert_eq!(before, serde_json::to_string(&s.book).unwrap());
    }

    #[test]
    fn removing_or_editing_steps_replays_original_rows_and_undo() {
        let mut s = source();
        append(
            &mut s,
            Step::Trim {
                field: "Ort".into(),
            },
        )
        .unwrap();
        append(
            &mut s,
            Step::Replace {
                field: "Ort".into(),
                from: "Bonn".into(),
                to: "Köln".into(),
            },
        )
        .unwrap();
        append(&mut s, Step::Unique).unwrap();
        assert_eq!(s.book.tables[0].rows.len(), 2);
        let mut steps = s.book.queries[0].steps.clone();
        steps.pop();
        steps[1] = Step::Case {
            field: "Ort".into(),
            upper: true,
        };
        revise(&mut s, steps).unwrap();
        assert_eq!(s.book.tables[0].rows.len(), 3);
        assert_eq!(s.book.tables[0].rows[0][0], "BONN");
        s.undo(false);
        assert_eq!(s.book.tables[0].rows.len(), 2);
        assert_eq!(s.book.tables[0].rows[0][0], "Köln");
    }

    #[test]
    fn formula_only_revision_after_reopen_preserves_manual_work() {
        let mut s = source();
        append(&mut s, calc("Betrag", "[Preis]*[Anzahl]")).unwrap();
        manual_change(&mut s.book, 0);
        Arc::make_mut(&mut s.book.tables[0]).rows[0][0] = "Altstadt".into();
        revise(&mut s, vec![calc("Betrag", "[Preis]*[Anzahl]*2")]).unwrap();
        assert_eq!(s.book.tables[0].rows[0], ["Altstadt", "10", "2", "40"]);
        assert!(revise(&mut s, vec![]).is_err());
    }

    #[test]
    fn numeric_and_calendar_rules_reject_mistyped_filters() {
        let mut s = Studio::new(None);
        s.book.add(
            import::parse(
                "Absatz",
                "Tag;Umsatz\n12.04.2025;10,0\n2025-03-31;10\n2025-04-04;20",
            )
            .unwrap(),
        );
        let filter = |op, term: &str| Step::Keep {
            field: if op < 11 {
                "Tag".into()
            } else {
                "Umsatz".into()
            },
            op,
            term: term.into(),
        };
        assert!(append(&mut s, filter(9, "2025-4")).is_err());
        assert!(append(&mut s, filter(10, "2025-02-29")).is_err());
        assert!(append(&mut s, filter(11, "Fehler")).is_err());
        append(&mut s, filter(8, "2025 Q2")).unwrap();
        append(&mut s, filter(11, "10")).unwrap();
        assert_eq!(s.book.tables[0].rows, vec![["12.04.2025", "10,0"]]);
    }

    #[test]
    fn deleting_first_table_moves_its_successors_query_and_preserves_legacy_files() {
        let mut s = source();
        s.book.add(import::parse("Zwei", "Wert\n5").unwrap());
        s.tab = 1;
        append(&mut s, calc("Summe", "[Wert]+1")).unwrap();
        s.book.delete_table(0);
        s.book.validate().unwrap();
        refresh(&mut s.book, 0, import::parse("Andere", "Wert\n7").unwrap()).unwrap();
        assert_eq!(s.book.tables[0].rows[0][1], "8");
        let mut json = serde_json::to_value(&s.book).unwrap();
        json.as_object_mut().unwrap().remove("queries");
        let old: Book = serde_json::from_value(json).unwrap();
        old.validate().unwrap();
        assert!(old.queries.is_empty());
    }

    #[test]
    fn query_view_renders_at_small_and_regular_sizes() {
        let mut s = source();
        append(&mut s, calc("Netto", "[Anzahl]*[Preis]")).unwrap();
        let ctx = Context::default();
        style(&ctx);
        for size in [vec2(690., 430.), vec2(1440., 860.)] {
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| s.query_editor(ui, ui.max_rect()));
                },
            );
            assert!(!output.shapes.is_empty());
        }
        s.book.validate().unwrap();
    }
}
