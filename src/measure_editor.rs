//! Model measure editor. Draft changes stay outside the report until Save.
use crate::locale::tr;
use crate::*;
use std::sync::Weak;
#[derive(Clone, Default)]
struct Draft {
    source: Weak<Table>,
    page: usize,
    visual: usize,
    table: usize,
    original: String,
    name: String,
    formula: String,
    folder: String,
    field: usize,
    date: usize,
    fiscal_month: usize,
    discount: f64,
    category: usize,
    top: usize,
    linked_table: usize,
    linked_field: usize,
    preview: String,
    error: String,
    delete: bool,
}
fn id() -> Id {
    Id::new("model_measure_editor")
}
fn field(s: &str) -> String {
    format!("[{}]", s.replace(']', "]]"))
}
impl Draft {
    fn date_presets(&mut self, ui: &mut Ui, table: &Table) {
        ui.collapsing(tr("Zeitverlauf und Zahlungen","Time and cash flows"),|ui|{
            ui.columns(2, |cols| {
                cols[0].label(tr("Datumsfeld","Date column"));
                combo(&mut cols[0], "dax_date", &table.columns, &mut self.date);
                cols[1].label(tr("Wert oder Zahlung","Amount or cash flow"));
                combo(&mut cols[1],"dax_value",&table.columns,&mut self.field);
            });
            ui.horizontal_wrapped(|ui|{
                ui.label(tr("Letzter Monat des Geschäftsjahres","Fiscal year ends in month"));
                ui.add(DragValue::new(&mut self.fiscal_month).range(1..=12));
                ui.label(tr("Diskontsatz","Discount rate"));
                ui.add(DragValue::new(&mut self.discount).speed(0.1).range(-99.99..=10000.).suffix(" %"));
            });
            let source=format!("'{}'",table.name.replace('\'', "''"));
            let date=field(&table.columns[self.date]);
            let amount=field(&table.columns[self.field]);
            let month=self.fiscal_month;
            let day=match month{2=>29,4|6|9|11=>30,_=>31};
            let rate=self.discount/100.;
            let templates=[
                (tr("Geschäftsjahr bis heute","Fiscal YTD"),format!(r#"TOTALYTD(SUM({amount}), {date}, "{month}/{day}")"#)),
                (tr("Gleitender Mittelwert · 7 Tage","Moving average · 7 days"),format!("CALCULATE(AVERAGE({amount}), DATESINPERIOD({date}, MAX({date}), -7, DAY))")),
                (tr("Letzte 12 Monate","Trailing 12 months"),format!("CALCULATE(SUM({amount}), DATESINPERIOD({date}, MAX({date}), -12, MONTH))")),
                (tr("Letzter Wert","Last nonblank"),format!("LASTNONBLANKVALUE({date}, SUM({amount}))")),
                (tr("Kalendertage","Calendar days"),format!("COUNTROWS(CALENDAR(MIN({date}), MAX({date})))")),
                (tr("Interner Zinsfuß","Internal rate of return"),format!("XIRR({source}, {amount}, {date})")),
                (tr("Kapitalwert","Net present value"),format!("XNPV({source}, {amount}, {date}, {rate:.8})")),
            ];
            ui.horizontal_wrapped(|ui|{
                ui.small(tr("Einfügen","Insert"));
                for (title,formula) in templates{
                    if ui.button(title).on_hover_text(&formula).clicked(){ self.formula.push_str(&formula); }
                }
            });
            ui.small(tr("XIRR und XNPV benötigen positive und negative Zahlungen. XIRR liefert den Zinssatz als Dezimalzahl.","XIRR and XNPV require both positive and negative cash flows. XIRR returns a decimal rate."));
        });
    }
    fn virtual_presets(&mut self, ui: &mut Ui, table: &Table) {
        ui.collapsing(tr("Virtuelle Tabellen", "Virtual tables"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Gruppieren nach", "Group by"));
                combo(ui, "dax_group", &table.columns, &mut self.category);
                ui.label("Top N");
                ui.add(DragValue::new(&mut self.top).range(1..=100_000));
            });
            let source = format!("'{}'", table.name.replace('\'', "''"));
            let metric = field(&table.columns[self.field]);
            let key = field(&table.columns[self.category]);
            let grouped = format!("SUMMARIZE({source}, {key}, \"@Amount\", SUM({metric}))");
            let templates = [
                (
                    tr("Top-N-Summe", "Top N sum"),
                    format!(
                        "SUMX(TOPN({}, {grouped}, [@Amount], DESC), [@Amount])",
                        self.top
                    ),
                ),
                (
                    tr("Mittelwert je Gruppe", "Average group total"),
                    format!("AVERAGEX({grouped}, [@Amount])"),
                ),
                (
                    tr("Rang je Gruppe", "Rank by group"),
                    format!("RANKX(ALLSELECTED({key}), SUM({metric}), , DESC, DENSE)"),
                ),
                (
                    tr("Gruppen zählen", "Count groups"),
                    format!("COUNTROWS(SUMMARIZE({source}, {key}))"),
                ),
            ];
            ui.horizontal_wrapped(|ui| {
                ui.small(tr("Einfügen", "Insert"));
                for (title, formula) in templates {
                    if ui.button(title).on_hover_text(&formula).clicked() {
                        self.formula.push_str(&formula);
                    }
                }
            });
            ui.small(format!(
                "{} · {metric}  ·  {}",
                tr("Wert", "Value"),
                tr(
                    "Bei Gleichstand zählt TOPN alle betroffenen Gruppen.",
                    "TOPN includes all groups tied at the cutoff."
                )
            ));
        });
    }
    fn select(&mut self, model: Option<&ModelMeasure>) {
        self.original = model.map_or_else(String::new, |m| m.name.clone());
        self.name = self.original.clone();
        self.formula = model.map_or_else(String::new, |m| m.expression.clone());
        self.folder = model.map_or_else(String::new, |m| m.folder.clone());
        self.error.clear();
        self.preview.clear();
        self.delete = false;
    }
    fn staged(&self, book: &Book) -> Result<Book, String> {
        let mut next = book.clone();
        let name = self.name.trim();
        if self.original.is_empty()
            && book
                .measures
                .iter()
                .any(|m| m.table == self.table && m.name.to_lowercase() == name.to_lowercase())
        {
            return Err(tr(
                "Name bereits vergeben. Bestehende Kennzahl auswählen.",
                "Name already used. Select the existing measure.",
            )
            .into());
        }
        if !self.original.is_empty() && name != self.original {
            next.rename_measure(self.table, &self.original, name)?;
        }
        next.set_measure(self.table, name, &self.formula)?;
        if let Some(item) = next
            .measures
            .iter_mut()
            .find(|m| m.table == self.table && m.name == name)
        {
            item.folder = self.folder.trim().into();
        }
        next.validate_measures()?;
        Ok(next)
    }
    fn display(&mut self, app: &mut Studio, ui: &mut Ui) -> bool {
        let last_name = self.name.clone();
        let last_formula = self.formula.clone();
        let t = &app.book.tables[self.table];
        let mut measures: Vec<_> = app
            .book
            .measures
            .iter()
            .filter(|m| m.table == self.table)
            .collect();
        ui.heading(tr("Modellkennzahlen", "Model measures"));
        ui.label(format!(
            "{} · {}",
            t.name,
            tr(
                "Für alle Visuals dieser Tabelle verfügbar.",
                "Available to all visuals using this table."
            )
        ));
        measures.sort_by_key(|m| (&m.folder, &m.name));
        let mut index = measures
            .iter()
            .position(|m| m.name == self.original)
            .map_or(0, |i| i + 1);
        let mut names = vec![tr("+ Neue Kennzahl", "+ New measure").to_owned()];
        names.extend(measures.iter().map(|m| {
            if m.folder.is_empty() {
                m.name.clone()
            } else {
                format!("{} / {}", m.folder, m.name)
            }
        }));
        ui.columns(2, |cols| {
            cols[0].label(tr("Auswahl", "Selection"));
            if combo(&mut cols[0], "model_selector", &names, &mut index) {
                self.select(index.checked_sub(1).map(|i| measures[i]));
            }
            cols[1].label("Name");
            cols[1].add(
                TextEdit::singleline(&mut self.name)
                    .char_limit(128)
                    .desired_width(f32::INFINITY)
                    .hint_text(tr("z. B. Deckungsbeitrag", "e.g. Gross profit")),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Ordner", "Folder"));
            ui.add(
                TextEdit::singleline(&mut self.folder)
                    .desired_width(190.)
                    .char_limit(128)
                    .hint_text(tr("optional", "optional")),
            );
            if !self.original.is_empty() {
                ui.collapsing(tr("Verwendungen", "Used by"), |ui| {
                    let uses = app.book.formula_references(self.table, &self.original);
                    if uses.is_empty() {
                        ui.small(tr("Keine direkten Verweise", "No direct references"));
                    }
                    for item in uses {
                        ui.label(item);
                    }
                });
            }
        });
        ui.separator();
        ui.label(tr(
            "Formel · Dezimalpunkt und Komma oder Semikolon als Argumenttrenner",
            "Formula · Use a decimal point and commas or semicolons between arguments",
        ));
        ui.add(
            TextEdit::multiline(&mut self.formula)
                .desired_rows(4)
                .char_limit(4096)
                .desired_width(f32::INFINITY)
                .code_editor()
                .hint_text("SUMX([Qty] * [Price])"),
        );
        ui.columns(2, |cols| {
            combo(&mut cols[0], "measure_field", &t.columns, &mut self.field);
            let col = field(&t.columns[self.field]);
            cols[1].horizontal_wrapped(|ui| {
                if ui.button(tr("Feld einfügen", "Insert field")).clicked() {
                    self.formula.push_str(&col);
                }
                if ui.button("SUM").clicked() {
                    self.formula.push_str(&format!("SUM({col})"));
                }
                if ui.button("COUNTROWS").clicked() {
                    self.formula.push_str("COUNTROWS()");
                }
            });
        });
        if !measures.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.small(tr("Kennzahl einfügen", "Insert measure"));
                for m in &measures {
                    if m.name != self.original && ui.small_button(field(&m.name)).clicked() {
                        self.formula.push_str(&field(&m.name));
                    }
                }
            });
        }
        if !app.book.links.is_empty() {
            ui.collapsing(tr("Verknüpfte Tabellen", "Related tables"), |ui| {
                let related: Vec<_> = app
                    .book
                    .tables
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| {
                        *i != self.table
                            && (app.book.can_group(*i, self.table)
                                || app.book.can_group(self.table, *i))
                    })
                    .collect();
                if related.is_empty() {
                    ui.small(tr(
                        "Keine eindeutige Beziehung für diese Tabelle.",
                        "No unambiguous relationship for this table.",
                    ));
                    return;
                }
                let names: Vec<_> = related.iter().map(|(_, t)| t.name.as_str()).collect();
                self.linked_table = self.linked_table.min(names.len() - 1);
                ui.columns(2, |cols| {
                    if combo(&mut cols[0], "linked_table", &names, &mut self.linked_table) {
                        self.linked_field = 0;
                    }
                    let (i, t) = related[self.linked_table];
                    self.linked_field = self.linked_field.min(t.columns.len() - 1);
                    combo(
                        &mut cols[1],
                        "linked_field",
                        &t.columns,
                        &mut self.linked_field,
                    );
                    let source = format!("'{}'", t.name.replace('\'', "''"));
                    let col = format!("{source}{}", field(&t.columns[self.linked_field]));
                    cols[0].horizontal_wrapped(|ui| {
                        if ui.button(tr("Feld einfügen", "Insert field")).clicked() {
                            self.formula.push_str(&col);
                        }
                        if ui.button("SUM").clicked() {
                            self.formula.push_str(&format!("SUM({col})"));
                        }
                    });
                    if app.book.can_group(i, self.table) {
                        if cols[1]
                            .button("RELATED")
                            .on_hover_text(tr(
                                "In SUMX oder FILTER verwenden",
                                "Use within SUMX or FILTER",
                            ))
                            .clicked()
                        {
                            self.formula.push_str(&format!("RELATED({col})"));
                        }
                    } else if cols[1].button("COUNTROWS").clicked() {
                        self.formula.push_str(&format!("COUNTROWS({source})"));
                    }
                    cols[1].horizontal_wrapped(|ui| {
                        for m in app.book.measures.iter().filter(|m| m.table == i) {
                            if ui
                                .small_button(field(&m.name))
                                .on_hover_text(&m.expression)
                                .clicked()
                            {
                                self.formula
                                    .push_str(&format!("{source}{}", field(&m.name)));
                            }
                        }
                    });
                });
            });
        }
        self.virtual_presets(ui, t);
        self.date_presets(ui, t);
        if self.name != last_name || self.formula != last_formula {
            self.preview.clear();
            self.error.clear();
            self.delete = false;
        }
        ui.collapsing(tr("Formelbeispiele und Grenzen","Examples and limits"),|ui|{
            ui.small(tr("Virtuelle Tabellen leben nur während der Berechnung. Bis 250.000 Zeilen und 32 berechnete Spalten. Große Zwischenresultate können eine frühere Filterung erfordern.","Virtual tables exist only during evaluation. Up to 250,000 rows and 32 computed columns. Large intermediate results may require earlier filtering."));
            for sample in [
                "VAR rows = ADDCOLUMNS(Sales, \"Gross\", [Qty] * [Price]) RETURN SUMX(FILTER(rows, [Gross] > 100), [Gross])",
                "SUMX(CALCULATETABLE(Sales, [Region] = \"West\"), [Qty])",
                "SUMX(Sales, [Qty] * LOOKUPVALUE(Rates[Rate], Rates[Key], [Key], 0))",
                "CALCULATE([Revenue], TREATAS(VALUES(Selector[Region]), Sales[Region]))",
                "CALCULATE([Revenue], Sales[Region] IN {\"North\", \"West\"})",
                "COUNTROWS(EXCEPT(ALL([Region]), VALUES([Region])))",
                "CALCULATE(SUM([Amount]), USERELATIONSHIP(Orders[Shipped], Days[Date]))",
                "CALCULATE(SUM([Amount]), CROSSFILTER(Orders[Key], Products[Key], None))",
                "NETWORKDAYS(FIRSTDATE([Date]), LASTDATE([Date]))",
                "CALCULATE([Revenue], PARALLELPERIOD([Date], -1, MONTH))",
                "IF(ISINSCOPE([Region]), [Revenue], 0)"
            ] {ui.monospace(sample);}
            ui.label(tr("Feldnamen an die aktuelle Tabelle anpassen. Beispielausdrücke","Replace field names with your own columns. Sample expressions"));
            for sample in ["SUMX([Qty] * [Price])","VAR x = SUM([Sales]) RETURN IF(x > 0, DIVIDE(SUM([Cost]), x), 0)","CALCULATE(SUM([Sales]), [Region] = \"West\")","DIVIDE([Revenue], CALCULATE([Revenue], ALLSELECTED()))","TOTALYTD([Revenue], [Date])","CALCULATE([Revenue], SAMEPERIODLASTYEAR([Date]))"]{ui.monospace(sample);}
            for sample in ["SUMX(Sales, [Qty] * RELATED(Products[Price]))","CALCULATE([Revenue], Products[Category] = \"Books\")","RANKX(ALLSELECTED(Products[Category]), [Revenue], , DESC, DENSE)","TOTALYTD([Revenue], Calendar[Date])","DATEDIFF(\"2024-01-01\", \"2024-02-01\", DAY)"] {ui.monospace(sample);}
            ui.small(tr("Lokale DAX-Teilmenge. Tabellen mit eindeutigem Beziehungspfad über 'Tabelle'[Feld] referenzieren. RELATED benötigt einen Zeilenkontext und eindeutige Schlüssel. Zeitfunktionen benötigen Datumswerte. ALL() ignoriert Seitenfilter. ALLSELECTED() behält sie bei.","Local DAX subset. Use 'Table'[Field] for tables with a unique relationship path. RELATED requires row context and unique lookup keys. Time functions need date values. ALL() ignores page filters. ALLSELECTED() retains them."));
        });
        ui.separator();
        let mut save = false;
        let mut use_here = false;
        let mut test = false;
        let mut close = false;
        let mut remove = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Prüfen", "Check")).clicked() {
                test = true;
            }
            if primary(ui, tr("Speichern und verwenden", "Save and use")) {
                save = true;
                use_here = true;
            }
            if ui.button(tr("Nur speichern", "Save only")).clicked() {
                save = true;
            }
            if index > 0 && ui.button(tr("Löschen", "Delete")).clicked() {
                self.delete = true;
            }
            if ui.button(tr("Schließen", "Close")).clicked() {
                close = true;
            }
        });
        if self.delete {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "{} · {}",
                    self.original,
                    tr("Wirklich löschen?", "Delete this measure?")
                ));
                if ui.button(tr("Ja, löschen", "Yes, delete")).clicked() {
                    remove = true;
                }
                if ui.button(tr("Abbrechen", "Cancel")).clicked() {
                    self.delete = false;
                }
            });
        }
        if remove || save || test {
            let result = if remove {
                let mut next = app.book.clone();
                next.remove_measure(self.table, &self.original)
                    .map(|_| next)
            } else {
                self.staged(&app.book)
            };
            self.error.clear();
            self.preview.clear();
            match result {
                Err(msg) => self.error = msg,
                Ok(next) if test => {
                    let mut c =
                        Chart::new(Kind::Card, self.table, Some(&next.tables[self.table]), 0);
                    c.options.measure = field(self.name.trim());
                    let (s, a) = next.analyse_page(&c, &next.masks(self.page), Some(self.page));
                    if let Some(error) = a.error {
                        self.error = error;
                    } else if let Some((_, v)) = s.first() {
                        self.preview = format!("{} · {v}", tr("Seitenwert", "Page value"));
                    } else {
                        self.preview =
                            tr("Kein Wert für diese Filter.", "No value for these filters.").into();
                    }
                }
                Ok(mut next) => {
                    if use_here {
                        next.pages[self.page].charts[self.visual].options.measure =
                            field(self.name.trim());
                    }
                    app.mark();
                    app.book = next;
                    app.status =
                        tr("Modellkennzahlen aktualisiert", "Model measures updated").into();
                    close = true;
                }
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(Color32::from_rgb(201, 86, 48), &self.error);
        }
        if !self.preview.is_empty() {
            ui.strong(&self.preview);
        }
        close
    }
}
impl Studio {
    pub(super) fn model_measures_button(&self, ui: &mut Ui, c: &Chart) {
        if ui
            .button(tr("Modellkennzahlen", "Model measures"))
            .on_hover_text(tr(
                "Kennzahlen erstellen, bearbeiten und wiederverwenden",
                "Create, edit and reuse measures",
            ))
            .clicked()
        {
            let mut draft = Draft {
                source: Arc::downgrade(&self.book.tables[c.table]),
                table: c.table,
                page: self.page,
                visual: self.selected.unwrap_or_default(),
                field: c.y.unwrap_or_default(),
                category: c
                    .x
                    .filter(|_| c.axis_table() == c.table)
                    .unwrap_or_default(),
                date: self.book.tables[c.table]
                    .rows
                    .iter()
                    .take(32)
                    .find_map(|row| {
                        row.iter()
                            .position(|v| crate::model::date_label(v, 4).is_some())
                    })
                    .unwrap_or_default(),
                fiscal_month: 12,
                discount: 5.,
                top: 1,
                ..Default::default()
            };
            if let Some(m) = self
                .book
                .measures
                .iter()
                .find(|m| m.table == c.table && field(&m.name) == c.options.measure)
            {
                draft.select(Some(m));
            } else {
                draft.formula = c.options.measure.clone();
            }
            ui.data_mut(|d| d.insert_temp(id(), draft));
        }
    }
    pub(super) fn model_measures_modal(&mut self, ctx: &Context) {
        let Some(mut draft) = ctx.data_mut(|d| d.remove_temp::<Draft>(id())) else {
            return;
        };
        if self.page != draft.page
            || self.selected != Some(draft.visual)
            || self.dialog != Dialog::None
            || self
                .book
                .tables
                .get(draft.table)
                .is_none_or(|t| !draft.source.ptr_eq(&Arc::downgrade(t)))
            || self.book.pages[self.page]
                .charts
                .get(draft.visual)
                .is_none_or(|c| c.table != draft.table)
        {
            return;
        }
        let size = ctx.screen_rect().size();
        let modal = Modal::new(id().with("body")).show(ctx, |ui| {
            ui.set_width((size.x - 60.).clamp(240., 665.));
            let height = (size.y - 72.).clamp(150., 630.);
            ui.set_height(height);
            ScrollArea::vertical()
                .max_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| draft.display(self, ui))
                .inner
        });
        if !modal.inner && !modal.should_close() {
            ctx.data_mut(|d| d.insert_temp(id(), draft));
        }
    }
}
