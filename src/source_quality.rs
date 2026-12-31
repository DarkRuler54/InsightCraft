//! Bounded preview diagnostics without changing any input value.
use crate::{locale::tr, Table};
use eframe::egui::{Grid, Label, RichText, Ui};
use std::collections::HashSet;

#[derive(Default)]
struct Column {
    blank: usize,
    unique: usize,
    kind: [usize; 3],
    first: [usize; 3],
}
impl Column {
    fn issue(&self) -> String {
        let types = [
            tr("Zahl", "Number"),
            tr("Datum", "Date"),
            tr("Text", "Text"),
        ];
        if self.kind.iter().all(|n| *n == 0) {
            return tr("Leer", "Empty").into();
        }
        let dominant = (0..3)
            .max_by_key(|&i| (self.kind[i], usize::MAX - self.first[i]))
            .unwrap();
        let other = (0..3)
            .filter(|&i| i != dominant && self.kind[i] != 0)
            .map(|i| self.first[i])
            .min();
        if let Some(row) = other {
            format!("{} · {} {row}", tr("Gemischt", "Mixed"), tr("Zeile", "row"))
        } else {
            types[dominant].into()
        }
    }
}
pub(crate) struct Profile {
    pub sheet: usize,
    sampled: usize,
    columns: Vec<Column>,
}
impl Profile {
    pub fn new(sheet: usize, t: &Table) -> Self {
        let mut budget = 8usize << 20;
        let sampled = t
            .rows
            .iter()
            .take(10_000.min(100_000 / t.columns.len().max(1)))
            .take_while(|row| {
                let bytes = row.iter().map(String::len).sum::<usize>();
                if bytes > budget {
                    return false;
                }
                budget -= bytes;
                true
            })
            .count();
        let columns = (0..t.columns.len())
            .map(|i| {
                let mut field = Column::default();
                let mut seen = HashSet::new();
                for (idx, row) in t.rows[..sampled].iter().enumerate() {
                    let value = &row[i];
                    if value.trim().is_empty() {
                        field.blank += 1;
                        continue;
                    }
                    seen.insert(value.as_str());
                    let kind = if crate::number(value).is_some() {
                        0
                    } else if crate::date_label(value, 4).is_some() {
                        1
                    } else {
                        2
                    };
                    if field.kind[kind] == 0 {
                        field.first[kind] = idx + 1;
                    }
                    field.kind[kind] += 1;
                }
                field.unique = seen.len();
                field
            })
            .collect();
        Self {
            sheet,
            sampled,
            columns,
        }
    }
    pub fn display(&self, ui: &mut Ui, t: &Table) {
        ui.small(if crate::locale::english(){
            format!("First {} of {} rows · Mixed flags the first row differing from the most common type.",self.sampled,t.rows.len())
        }else{
            format!("Erste {} von {} Zeilen · Gemischt zeigt die erste Abweichung vom häufigsten Datentyp.", self.sampled,t.rows.len())
        });
        if self.sampled == 0 {
            return;
        }
        Grid::new("source_quality")
            .striped(true)
            .min_col_width(60.)
            .max_col_width(187.)
            .show(ui, |ui| {
                for label in [
                    tr("Feld", "Field"),
                    tr("Leer", "Blank"),
                    tr("Verschieden", "Distinct"),
                    tr("Zahl", "Number"),
                    tr("Datum", "Date"),
                    tr("Text", "Text"),
                    tr("Typprüfung", "Type check"),
                ] {
                    ui.label(RichText::new(label).strong().color(crate::accent()));
                }
                ui.end_row();
                for (name, col) in t.columns.iter().zip(&self.columns) {
                    ui.add(Label::new(name).truncate()).on_hover_text(name);
                    for count in [col.blank, col.unique, col.kind[0], col.kind[1], col.kind[2]] {
                        ui.label(count.to_string());
                    }
                    ui.label(col.issue());
                    ui.end_row();
                }
            });
    }
}
#[cfg(test)]
#[test]
fn classification_respects_numeric_culture_blanks_and_majority() {
    let t = crate::import::parse(
        "K",
        "D;N;X\n2020-03-01;1,20;1\n03.04.2022;2;1\n2025-02-29;;Text",
    )
    .unwrap();
    let p = Profile::new(0, &t);
    assert_eq!(p.sampled, 3);
    assert_eq!(p.columns[0].kind, [0, 2, 1]);
    assert!(p.columns[0].issue().ends_with(" 3"));
    assert_eq!(p.columns[1].blank, 1);
    assert_eq!(p.columns[1].kind, [2, 0, 0]);
    assert_eq!(p.columns[2].unique, 2);
}
