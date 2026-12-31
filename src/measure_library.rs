//! Persistent, table-scoped measures. No source connections or scripts.
use super::*;
use crate::locale::tr;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelMeasure {
    pub table: usize,
    pub name: String,
    pub expression: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
}
pub(super) fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}
pub(super) fn bracket(name: &str) -> String {
    format!("[{}]", name.replace(']', "]]"))
}
fn comment_length(s: &str) -> Option<usize> {
    if s.starts_with("--") || s.starts_with("//") {
        Some(s.find(['\n', '\r']).unwrap_or(s.len()))
    } else {
        s.strip_prefix("/*")
            .map(|rest| rest.find("*/").map_or(s.len(), |i| i + 4))
    }
}
fn qualified(mut s: &str) -> bool {
    loop {
        s = s.trim_start();
        if let Some(len) = comment_length(s) {
            s = &s[len..];
        } else {
            return s.starts_with('[');
        }
    }
}
/// Rewrite only whole identifiers, preserving escaped quotes, text constants,
/// whitespace, and case in everything outside the replacement.
fn rewrite(
    expr: &str,
    old: &str,
    new: &str,
    table: bool,
    owner: &str,
    local: bool,
) -> (String, bool) {
    let mut rest = expr;
    let mut out = String::new();
    let mut found = false;
    let mut qualifier = None;
    while let Some(c) = rest.chars().next() {
        if let Some(len) = comment_length(rest) {
            out.push_str(&rest[..len]);
            rest = &rest[len..];
            continue;
        }
        if c == '[' || c == '"' || c == '\'' {
            let end = if c == '[' { ']' } else { c };
            let mut s = &rest[c.len_utf8()..];
            let mut word = String::new();
            loop {
                let Some((head, tail)) = s.split_once(end) else {
                    out.push_str(rest);
                    return (out, found);
                };
                word.push_str(head);
                if let Some(after) = tail.strip_prefix(end) {
                    word.push(end);
                    s = after;
                } else {
                    s = tail;
                    break;
                }
            }
            let scoped = qualifier.take().unwrap_or(local);
            if c == '\'' && qualified(s) {
                qualifier = Some(same(&word, owner));
            }
            if ((c == '[' && !table && scoped) || (c == '\'' && table)) && same(&word, old) {
                found = true;
                if table {
                    out.push_str(&format!("'{}'", new.replace('\'', "''")));
                } else {
                    out.push_str(&bracket(new));
                }
            } else {
                out.push_str(&rest[..rest.len() - s.len()]);
            }
            rest = s;
        } else if c.is_alphabetic() || c == '_' {
            let len = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_' && c != '.')
                .unwrap_or(rest.len());
            let (word, tail) = rest.split_at(len);
            qualifier = qualified(tail).then(|| same(word, owner));
            if table && same(word, old) && !tail.trim_start().starts_with('(') {
                out.push_str(&format!("'{}'", new.replace('\'', "''")));
                found = true;
            } else {
                out.push_str(word);
            }
            rest = tail;
        } else {
            if !c.is_whitespace() {
                qualifier = None;
            }
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    (out, found)
}
impl Book {
    /// Validate surviving inline expressions without preventing edits when
    /// an unrelated visual already had an unfinished draft. Model changes
    /// preserve page and chart order except Book::delete_table.
    pub fn validate_inline_change(
        &self,
        previous: &Book,
        removed: Option<usize>,
    ) -> Result<(), String> {
        let check = |book: &Book, c: &Chart| -> Result<(), String> {
            let t = book
                .tables
                .get(c.table)
                .ok_or(tr("Tabelle fehlt.", "Table missing."))?;
            if c.options.measure.trim().is_empty() {
                return Err(tr("Formel fehlt.", "Missing formula.").into());
            }
            if measure::Measure::compile(c, t).is_ok() {
                return Ok(());
            }
            dax::check(book, c.table, &c.options.measure)
        };
        for (page, old) in self.pages.iter().zip(&previous.pages) {
            let surviving = old
                .charts
                .iter()
                .filter(|c| removed != Some(c.table) || c.kind == Kind::Text);
            for (i, (now, before)) in page.charts.iter().zip(surviving).enumerate() {
                if before.kind == Kind::Text || before.options.measure.trim().is_empty() {
                    continue;
                }
                if let Err(error) = check(self, now) {
                    if check(previous, before).is_ok() {
                        return Err(format!(
                            "{} · {} {} · {error}",
                            page.name,
                            tr("Visualisierung", "Visual"),
                            i + 1
                        ));
                    }
                }
            }
        }
        Ok(())
    }
    fn check_measure_name(&self, table: usize, name: &str) -> Result<(), String> {
        let t = self
            .tables
            .get(table)
            .ok_or(tr("Tabelle fehlt.", "Table missing."))?;
        if name.trim() != name
            || name.is_empty()
            || name.len() > 128
            || name.chars().any(char::is_control)
            || t.columns.iter().any(|col| same(name, col))
        {
            return Err(tr(
                "Einen eindeutigen Namen bis 128 Byte wählen. Spaltennamen sind reserviert.",
                "Use a unique name up to 128 bytes. Column names are reserved.",
            )
            .into());
        }
        Ok(())
    }
    pub fn validate_measures(&self) -> Result<(), String> {
        if self.measures.len() > 256 {
            return Err(tr(
                "Höchstens 256 Modellkennzahlen.",
                "At most 256 model measures.",
            )
            .into());
        }
        let mut keys = HashSet::new();
        for m in &self.measures {
            self.check_measure_name(m.table, &m.name)?;
            if m.folder.len() > 128 || m.folder.chars().any(char::is_control) {
                return Err(tr(
                    "Ordnername bis 128 Byte ohne Steuerzeichen wählen.",
                    "Choose a folder name up to 128 bytes without control characters.",
                )
                .into());
            }
            if !keys.insert((m.table, m.name.to_lowercase())) {
                return Err(tr("Doppelte Modellkennzahl.", "Duplicate model measure.").into());
            }
            dax::check(self, m.table, &m.expression)
                .map_err(|e| format!("{} · {e}", bracket(&m.name)))?;
        }
        Ok(())
    }
    pub fn set_measure(&mut self, table: usize, name: &str, expr: &str) -> Result<(), String> {
        self.check_measure_name(table, name)?;
        let backup = self.measures.clone();
        let expression = expr.trim().to_owned();
        if let Some(m) = self
            .measures
            .iter_mut()
            .find(|m| m.table == table && same(&m.name, name))
        {
            m.expression = expression;
        } else {
            self.measures.push(ModelMeasure {
                table,
                name: name.to_string(),
                expression,
                folder: String::new(),
            });
        }
        if let Err(e) = self.validate_measures() {
            self.measures = backup;
            return Err(e);
        }
        Ok(())
    }
    fn rewrite_identifiers(&mut self, table: usize, old: &str, new: &str, is_table: bool) {
        let Some(owner) = self.tables.get(table).map(|t| t.name.as_str()) else {
            return;
        };
        for (src, expr) in self
            .measures
            .iter_mut()
            .map(|m| (m.table, &mut m.expression))
            .chain(
                self.pages
                    .iter_mut()
                    .flat_map(|p| &mut p.charts)
                    .map(|c| (c.table, &mut c.options.measure)),
            )
        {
            let (next, found) = rewrite(expr, old, new, is_table, owner, src == table);
            if found {
                *expr = next;
            }
        }
    }
    pub(crate) fn rename_calculated_source(formula: &mut String, old: &str, new: &str) {
        *formula = rewrite(formula, old, new, true, old, true).0;
    }
    pub fn rename_measure_fields(&mut self, table: usize, old: &str, new: &str) {
        self.rewrite_identifiers(table, old, new, false);
    }
    pub fn rename_measure_table(&mut self, table: usize, old: &str, new: &str) {
        self.rewrite_identifiers(table, old, new, true);
    }
    pub fn rename_measure(&mut self, table: usize, old: &str, name: &str) -> Result<(), String> {
        self.check_measure_name(table, name)?;
        let mut copy = self.clone();
        let m = copy
            .measures
            .iter_mut()
            .find(|m| m.table == table && same(&m.name, old))
            .ok_or(tr("Kennzahl fehlt.", "Measure missing."))?;
        m.name = name.to_owned();
        copy.rename_measure_fields(table, old, name);
        copy.validate_measures()?;
        if copy
            .pages
            .iter()
            .flat_map(|p| &p.charts)
            .any(|c| c.options.measure.len() > 4096)
        {
            return Err(tr(
                "Umbenennung würde eine Formel zu lang machen.",
                "Renaming would make a formula too long.",
            )
            .into());
        }
        *self = copy;
        Ok(())
    }
    pub fn formula_references(&self, table: usize, name: &str) -> Vec<String> {
        let owner = &self.tables[table].name;
        let mut results = vec![];
        for m in &self.measures {
            if rewrite(&m.expression, name, name, false, owner, m.table == table).1 {
                results.push(format!("{} · [{}]", self.tables[m.table].name, m.name));
            }
        }
        for page in &self.pages {
            for (i, c) in page.charts.iter().enumerate() {
                if rewrite(
                    &c.options.measure,
                    name,
                    name,
                    false,
                    owner,
                    c.table == table,
                )
                .1
                {
                    results.push(format!("{} · #{} {}", page.name, i + 1, c.heading(self)));
                }
            }
        }
        results
    }
    pub fn remove_measure(&mut self, table: usize, name: &str) -> Result<(), String> {
        let i = self
            .measures
            .iter()
            .position(|m| m.table == table && same(&m.name, name))
            .ok_or(tr("Kennzahl fehlt.", "Measure missing."))?;
        let owner = &self.tables[table].name;
        if self
            .measures
            .iter()
            .any(|m| rewrite(&m.expression, name, name, false, owner, m.table == table).1)
            || self.pages.iter().flat_map(|p| &p.charts).any(|c| {
                rewrite(
                    &c.options.measure,
                    name,
                    name,
                    false,
                    owner,
                    c.table == table,
                )
                .1
            })
        {
            return Err(tr(
                "Kennzahl wird noch verwendet. Zuerst die Verweise entfernen.",
                "Measure in use. Remove references first.",
            )
            .into());
        }
        self.measures.remove(i);
        Ok(())
    }
}
