//! Optional modelling helpers. Every operation is an explicit undoable action.
use super::*;
use std::collections::HashSet;

#[derive(Clone, Default)]
struct Tools {
    table: usize,
    col: usize,
    month: i32,
    name: String,
    text: String,
    note: String,
    snapshot: bool,
}

/// Look for a common key in the selected pair. Only suggest unambiguous
/// populated keys where every foreign value has a match. Bound the work.
fn suggest(book: &Book, from: usize, to: usize) -> Result<model::Link, String> {
    if from == to || from >= book.tables.len() || to >= book.tables.len() {
        return Err(tr(
            "Zwei verschiedene Tabellen wählen.",
            "Choose two different tables.",
        )
        .into());
    }
    let a = &book.tables[from];
    let b = &book.tables[to];
    let mut budget = 8_000_000usize;
    for (key, col) in a.columns.iter().enumerate() {
        let normalized = col.trim().to_lowercase();
        let short = if normalized == "id" {
            Some(format!("{}id", a.name.to_lowercase()))
        } else {
            None
        };
        let Some(foreign) = b.columns.iter().position(|name| {
            let other = name.trim().to_lowercase();
            other == normalized
                || short
                    .as_ref()
                    .is_some_and(|s| other.replace([' ', '_'], "") == *s)
        }) else {
            continue;
        };
        let link = model::Link {
            from,
            key,
            to,
            foreign,
            ..Default::default()
        };
        if book.links.iter().any(|l| l.same_columns(&link)) {
            continue;
        }
        budget = budget.checked_sub(a.rows.len() + b.rows.len()).ok_or(tr(
            "Zu viele Kandidaten. Schlüssel manuell wählen.",
            "Too many candidates. Select keys manually.",
        ))?;
        let values: HashSet<_> = a.rows.iter().map(|r| r[key].as_str()).collect();
        if !values.is_empty()
            && !b.rows.is_empty()
            && values.len() == a.rows.len()
            && values.iter().all(|v| !v.trim().is_empty())
            && b.rows.iter().all(|r| values.contains(r[foreign].as_str()))
        {
            return Ok(link);
        }
    }
    Err(tr("Kein eindeutiger gemeinsamer Schlüssel gefunden. Spalten manuell wählen oder Richtung tauschen.","No matching unique key found. Select fields manually or switch direction.").into())
}

impl Studio {
    pub(super) fn commit_link(&mut self) -> Result<(), String> {
        if !self.book.valid_link(&self.link) {
            return Err(tr(
                "Bitte verschiedene Tabellen auswählen.",
                "Select two different tables.",
            )
            .into());
        }
        let mut next = self.book.clone();
        if let Some(known) = next.links.iter_mut().find(|l| l.same_columns(&self.link)) {
            if *known == self.link {
                return Err(tr(
                    "Diese Beziehung ist bereits vorhanden.",
                    "This relationship already exists.",
                )
                .into());
            }
            known.clone_from(&self.link);
        } else {
            next.links.push(self.link.clone());
        }
        next.validate_routes()?;
        next.validate()?;
        next.validate_inline_change(&self.book, None)?;
        self.mark();
        self.book = next;
        Ok(())
    }
    fn create_local_table(
        &mut self,
        data: Table,
        calendar: Option<(usize, usize)>,
        formula: Option<(usize, query::Generated)>,
    ) -> Result<(), String> {
        let mut next = self.book.clone();
        let index = next.tables.len();
        next.add(data);
        if let Some((parent, formula)) = formula {
            formula.attach(&mut next, parent, index);
        }
        if let Some((to, foreign)) = calendar {
            next.links.push(model::Link {
                from: index,
                key: 0,
                to,
                foreign,
                ..Default::default()
            });
            next.validate_routes()?;
        }
        next.validate()?;
        self.mark();
        self.book = next;
        self.tab = index;
        self.col = 0;
        self.row = None;
        self.search_data.clear();
        self.status = format!(
            "{} · {}",
            tr("Neue Tabelle", "New table"),
            self.book.tables[index].name
        );
        Ok(())
    }
    pub(super) fn model_tools(&mut self, ui: &mut Ui) {
        let id = ui
            .id()
            .with(("model_tools", Arc::as_ptr(&self.book.tables[0]) as usize));
        ui.collapsing(tr("Kalender und berechnete Tabellen","Calendar and calculated tables"),|ui| {
            let names:Vec<_>=self.book.tables.iter().map(|t|t.name.as_str()).collect();
            let mut s=ui.data(|d|d.get_temp::<Tools>(id)).unwrap_or_else(||Tools{
                table:self.tab, month:1,name:tr("Berechnung","Calculation").into(),
                text:"GENERATESERIES(1, 12, 1)".into(),..Default::default()
            });
            s.table=s.table.min(names.len()-1);
            ui.horizontal_wrapped(|ui|{
                ui.label(tr("Ausgangstabelle","Source table"));
                if combo(ui,"tools_tab",&names,&mut s.table){s.col=0;s.note.clear();}
            });
            let chosen=self.book.tables[s.table].clone();
            let fields=&chosen.columns;
            s.col=s.col.min(fields.len()-1);
            ui.horizontal_wrapped(|ui|{
                ui.label(tr("Datumsspalte","Date field"));
                combo(ui,"tools_date",fields,&mut s.col);
                ui.label(tr("GJ-Startmonat","FY start month"));
                ui.add(DragValue::new(&mut s.month).range(1..=12));
                if ui.button(tr("Kalender verknüpfen","Link calendar")).clicked(){
                    let generator=query::Generated::Calendar{field:fields[s.col].clone(),first_month:s.month};
                    let result=generator.evaluate(&chosen,"").and_then(|t|self.create_local_table(t,Some((s.table,s.col)),Some((s.table,generator))));
                    s.note=result.err().unwrap_or_else(||self.status.clone());
                }
            });
            ui.small(tr("Volle Kalenderjahre mit ISO-Wochen. Das Geschäftsjahr trägt das Jahr seines Endes.","Full calendar years with ISO weeks. Fiscal years are named after the closing year."));
            ui.separator();
            ui.horizontal_wrapped(|ui|{
                ui.strong(tr("DAX-Tabelle","DAX table"));
                ui.add(TextEdit::singleline(&mut s.name).desired_width(168.));
                if ui.button(tr("Beispiel · Gruppen","Example · Groups")).clicked(){
                    let t=&self.book.tables[s.table];
                    s.text=format!("SUMMARIZE('{}', [{}], \"{}\", COUNTROWS())",t.name.replace("'","''"),t.columns[s.col].replace(']',"]]"),tr("Anzahl","Count"));
                }
            });
            ui.add(TextEdit::multiline(&mut s.text).code_editor().desired_rows(3).desired_width(f32::INFINITY));
            ui.checkbox(&mut s.snapshot,tr("Als feste Kopie ohne Aktualisierung","Fixed snapshot without refresh"));
            ui.small(tr("Die Formel wird mit der Ausgangstabelle aktualisiert. Für Bezüge auf mehrere Tabellen oder Modellkennzahlen eine feste Kopie wählen. Seitenfilter gelten hier nicht.","The formula updates with its source. Use a fixed snapshot for references to other tables or model measures. Page filters do not apply."));
            if ui.button(tr("DAX-Tabelle erstellen","Create DAX table")).clicked(){
                let result=if s.snapshot {
                    self.book.dax_table(s.table,&s.name,&s.text).and_then(|t|self.create_local_table(t,None,None))
                }else {
                    let generator=query::Generated::Dax{formula:s.text.clone()};
                    generator.evaluate(&chosen,&s.name).and_then(|t|self.create_local_table(t,None,Some((s.table,generator))))
                };
                s.note=result.err().unwrap_or_else(||self.status.clone());
            }
            if !s.note.is_empty(){ui.label(&s.note);}
            ui.data_mut(|d|d.insert_temp(id,s));
        });
    }
    pub(super) fn suggest_link(&mut self) {
        match suggest(&self.book, self.link.from, self.link.to) {
            Ok(l) => {
                self.link = l;
                self.status = tr(
                    "Vorschlag ausgewählt. Vor dem Erstellen prüfen.",
                    "Suggestion selected. Review before creating.",
                )
                .into();
            }
            Err(e) => self.message(&e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suggest_and_modify_are_undoable() {
        let mut app = Studio::new(None);
        app.book
            .add(import::parse("Region", "Key;Name\n1;A\n2;B").unwrap());
        app.book
            .add(import::parse("Fact", "Name;Key\nX;1\nY;2").unwrap());
        app.link = suggest(&app.book, 0, 1).unwrap();
        assert_eq!((app.link.key, app.link.foreign), (0, 1));
        app.commit_link().unwrap();
        app.link.both = true;
        app.commit_link().unwrap();
        assert!(app.book.links[0].both);
        app.undo(false);
        assert!(!app.book.links[0].both);
        app.undo(false);
        assert!(app.book.links.is_empty());
    }
}
