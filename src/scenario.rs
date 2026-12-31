//! What-if scenarios use an ordinary, disconnected table, a slicer and a
//! model measure. All three are editable, saved and undone in one operation.
use crate::locale::tr;
use crate::*;

pub struct Scenario {
    name: String,
    min: i32,
    max: i32,
    step: i32,
}
impl Default for Scenario {
    fn default() -> Self {
        Self {
            name: "Szenario".into(),
            min: -20,
            max: 20,
            step: 5,
        }
    }
}

fn baseline(c: &Chart, t: &Table) -> Option<String> {
    if c.kind == Kind::Text || c.options.mode != 0 || c.options.raw_points {
        return None;
    }
    if !c.options.measure.trim().is_empty() {
        return Some(c.options.measure.clone());
    }
    if c.options.needs_value {
        return None;
    }
    if c.agg == 2 {
        return Some("COUNTROWS()".into());
    }
    let op = [
        "SUM",
        "AVERAGE",
        "",
        "MIN",
        "MAX",
        "COUNTA",
        "MEDIAN",
        "STDEV.S",
        "VAR.S",
        "DISTINCTCOUNT",
    ]
    .get(c.agg)?;
    let name = t.columns.get(c.y?)?.replace(']', "]]");
    Some(format!("{op}([{name}])"))
}
impl Studio {
    pub fn scenario_ui(&mut self, ui: &mut Ui, i: usize) {
        let Some(c) = self.book.pages[self.page].charts.get(i) else {
            return;
        };
        let Some(t) = self.book.tables.get(c.table) else {
            return;
        };
        if baseline(c, t).is_none() {
            return;
        }
        ui.collapsing(tr("Was wäre, wenn …","What if…"),|ui|{
            let p=&mut self.designer.scenario;
            ui.small(tr("Eine Prozentänderung simulieren. Dies erstellt eine eigene Tabelle, einen Datenschnitt und eine Modellkennzahl für das aktive Visual.","Simulate a percentage change. This adds a table, slicer and model measure for the active visual."));
            ui.label(tr("Name der Tabelle","Table name"));
            ui.text_edit_singleline(&mut p.name);
            ui.horizontal_wrapped(|ui|{
                ui.add(DragValue::new(&mut p.min).range(-10000..=10000).prefix("Min ").suffix(" %"));
                ui.add(DragValue::new(&mut p.max).range(-10000..=10000).prefix("Max ").suffix(" %"));
                ui.add(DragValue::new(&mut p.step).range(1..=10000).prefix(tr("Schritt ","Step ")));
            });
            if ui.button(tr("Szenario anlegen","Create scenario")).clicked(){
                if let Err(e)=self.add_scenario(i){self.message(&e);}
            }
        });
    }
    pub fn add_scenario(&mut self, i: usize) -> Result<(), String> {
        let parameters = self.designer.scenario.name.clone();
        let p = &self.designer.scenario;
        let name = parameters.trim();
        if name.is_empty()
            || name.len() > 96
            || name.chars().any(char::is_control)
            || self
                .book
                .tables
                .iter()
                .any(|t| t.name.to_lowercase() == name.to_lowercase())
        {
            return Err(tr(
                "Einen freien Tabellennamen bis 96 Byte wählen.",
                "Choose a new table name up to 96 bytes.",
            )
            .into());
        }
        let (start, end, step) = (i64::from(p.min), i64::from(p.max), i64::from(p.step));
        if step <= 0
            || end - start < step
            || (end - start) / step >= 101
            || (end - start) % step != 0
        {
            return Err(tr(
                "2 bis 101 Werte wählen. Der Schritt muss genau bis zum Maximum führen.",
                "Choose 2 to 101 values. The step must lead exactly to the maximum.",
            )
            .into());
        }
        let mut next = self.book.clone();
        let c = &next.pages[self.page].charts[i];
        let table = c.table;
        let Some(base) = next.tables.get(table).and_then(|t| baseline(c, t)) else {
            return Err(tr(
                "Ein Visual mit Kennzahl wählen.",
                "Select a chart with a measure.",
            )
            .into());
        };
        let value = tr("Prozent", "Percent");
        let index = next.tables.len();
        next.add(Table {
            name: name.into(),
            columns: vec![value.into()],
            rows: (start..=end)
                .step_by(step as usize)
                .map(|v| vec![v.to_string()])
                .collect(),
        });
        let metric = format!("{name} · Simulation");
        if next
            .measures
            .iter()
            .any(|m| m.table == table && m.name.to_lowercase() == metric.to_lowercase())
        {
            return Err(tr(
                "Diese Kennzahl existiert schon.",
                "This measure name is already in use.",
            )
            .into());
        }
        let expr = format!(
            "({base}) * (1 + SELECTEDVALUE('{}'[{value}], 0) / 100)",
            name.replace('\'', "''")
        );
        next.set_measure(table, &metric, &expr)?;
        let c = &mut next.pages[self.page].charts[i];
        c.options.measure = format!("[{}]", metric.replace(']', "]]"));
        let mut slider = Chart::new(Kind::Table, index, Some(&next.tables[index]), 0);
        slider.options.mode = SLICER;
        slider.x = Some(0);
        slider.y = None;
        slider.agg = 2;
        slider.title = format!("{name} · %");
        let page = &mut next.pages[self.page];
        slider.place(&page.charts);
        page.charts.push(slider);
        next.validate()?;
        let (_, analysis) = next.analyse_page(
            &next.pages[self.page].charts[i],
            &next.masks(self.page),
            Some(self.page),
        );
        if let Some(e) = analysis.error {
            return Err(e);
        }
        self.mark();
        self.book = next;
        self.designer.scenario.name =
            unique(name, self.book.tables.iter().map(|t| t.name.as_str()));
        Ok(())
    }

    pub fn pick_view_metric(&self, ui: &mut Ui, i: usize, frame: Rect) -> Option<String> {
        let c = &self.book.pages[self.page].charts[i];
        if !c.design.switch_metric
            || c.kind == Kind::Text
            || frame.width() < 96.
            || frame.height() < 68.
        {
            return None;
        }
        let measures: Vec<_> = self
            .book
            .measures
            .iter()
            .filter(|m| m.table == c.table)
            .collect();
        if measures.is_empty() {
            return None;
        }
        let mut choice = None;
        let r = Rect::from_min_size(frame.right_top() + vec2(-41., 3.), vec2(38., 22.));
        let mut b = ui.new_child(
            UiBuilder::new()
                .id_salt(("metric_view", i))
                .max_rect(r)
                .layout(Layout::left_to_right(Align::Center)),
        );
        b.painter().rect_filled(r, 2, paper());
        b.menu_button("Σ", |ui| {
            ui.set_max_width(360.);
            for m in measures {
                let expression = format!("[{}]", m.name.replace(']', "]]"));
                if ui
                    .selectable_label(expression == c.options.measure, &m.name)
                    .clicked()
                {
                    choice = Some(expression);
                    ui.close_menu();
                }
            }
        });
        choice
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn register() -> Studio {
        let mut s = Studio::new(None);
        s.book
            .add(import::parse("T", "Kategorie;Wert\nA;20\nB;30").unwrap());
        s.add_chart(Kind::Card, false);
        s
    }
    #[test]
    fn scenario_uses_disconnected_filter_without_modifying_input() {
        let mut s = register();
        let before = s.book.tables[0].clone();
        s.add_scenario(0).unwrap();
        let value = |b: &Book| {
            b.analyse_page(&b.pages[0].charts[0], &b.masks(0), Some(0))
                .0[0]
                .1
        };
        assert_eq!(s.book.tables.len(), 2);
        assert_eq!(s.book.pages[0].charts.len(), 2);
        assert_eq!(value(&s.book), 50.);
        let f = s.book.pages[0].charts[1].axis_filter("20".into()).unwrap();
        s.book.pages[0].filters.push(f);
        assert_eq!(value(&s.book), 60.);
        s.book.pages[0].filters[0].term = "-10".into();
        assert_eq!(value(&s.book), 45.);
        assert_eq!(before, s.book.tables[0]);
        let saved = serde_json::to_string(&s.book).unwrap();
        let restored: Book = serde_json::from_str(&saved).unwrap();
        restored.validate().unwrap();
        assert_eq!(value(&restored), 45.);
        s.undo(false);
        assert_eq!(s.book.tables.len(), 1);
        assert!(s.book.measures.is_empty());
    }
    #[test]
    fn invalid_ranges_or_existing_names_leave_report_untouched() {
        let mut s = register();
        let old = serde_json::to_string(&s.book).unwrap();
        s.designer.scenario.step = 3;
        assert!(s.add_scenario(0).is_err());
        s.designer.scenario.step = 1;
        s.designer.scenario.max = 900;
        assert!(s.add_scenario(0).is_err());
        s.designer.scenario.max = 20;
        s.designer.scenario.name = "T".into();
        assert!(s.add_scenario(0).is_err());
        assert_eq!(old, serde_json::to_string(&s.book).unwrap());
    }
}
