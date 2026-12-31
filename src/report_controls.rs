use crate::*;

#[derive(Clone, Copy)]
pub(super) struct Field(pub usize, pub usize);
impl Chart {
    pub(super) fn has_field(&self, Field(t, col): Field) -> bool {
        if self.kind == Kind::Text {
            return false;
        }
        let axis = self.kind != Kind::Card && self.axis_table() == t && self.x == Some(col);
        let value = self.options.mode != SLICER
            && self.options.measure.is_empty()
            && self.table == t
            && self.y == Some(col);
        let detail = matches!(
            self.options.mode,
            MATRIX | COMBO | STACKED | STACKED_PERCENT
        ) && self.table == t
            && self.options.detail == Some(col);
        axis || value || detail
    }

    pub(super) fn unbind_field(&mut self, Field(t, col): Field) {
        if self.kind != Kind::Card && self.axis_table() == t && self.x == Some(col) {
            self.design.click_op = None;
            self.x = None;
            self.options.dimension = None;
            self.options.period = 0;
        }
        if self.table == t {
            if self.options.mode != SLICER && self.options.measure.is_empty() && self.y == Some(col)
            {
                self.y = None;
                self.agg = 2;
            }
            if self.options.detail == Some(col) {
                self.options.detail = None;
            }
        }
    }

    pub(super) fn bind_field(
        &mut self,
        Field(t, col): Field,
        numeric: bool,
        value: Option<bool>,
        fresh: bool,
        drag: bool,
    ) {
        // Keep the new chart's complementary default field. Never use an
        // explicitly selected value as its own auto-selected category.
        if fresh && value.unwrap_or(numeric) && self.x == Some(col) {
            self.x = None;
        }
        if fresh && !value.unwrap_or(numeric) && self.y == Some(col) {
            self.y = None;
            self.agg = 2;
        }
        let local = t == self.table;
        let needs_metric = self.y.is_none() && self.options.measure.is_empty();
        let slot = matches!(
            self.options.mode,
            MATRIX | COMBO | STACKED | STACKED_PERCENT
        ) && self.options.detail.is_none()
            && self.x.is_some()
            && local
            && value.is_none()
            && (self.options.mode != COMBO || numeric)
            && !(needs_metric && numeric)
            && self.y != Some(col)
            && !(self.axis_table() == t && self.x == Some(col));
        if slot {
            self.options.detail = Some(col);
            if self.options.mode == COMBO {
                self.options.agg2 = 0;
            }
        } else if local
            && self.options.mode != SLICER
            && (self.kind == Kind::Card
                || value.unwrap_or(numeric && (needs_metric || drag || fresh)))
        {
            self.y = Some(col);
            self.options.needs_value = false;
            self.options.measure.clear();
            self.agg = if numeric { 0 } else { 5 };
        } else {
            // A click belongs to its original category, never to a filter
            // already present on a replacement axis.
            if self.x != Some(col) || self.axis_table() != t || self.options.period != 0 {
                self.design.click_op = None;
            }
            self.x = Some(col);
            self.options.dimension = (!local).then_some(t);
            self.options.period = 0;
        }
    }
}

impl Studio {
    pub(super) fn drop_field(&mut self, field: Field, target: Option<usize>, value: Option<bool>) {
        let Field(table, col) = field;
        let Some(t) = self.book.tables.get(table) else {
            return;
        };
        if col >= t.columns.len() {
            return;
        }
        let numeric = t.numeric(col);
        let target = target.filter(|i| {
            self.book.pages[self.page]
                .charts
                .get(*i)
                .is_some_and(|c| c.kind != Kind::Text)
        });
        if let Some(i) = target {
            let c = &self.book.pages[self.page].charts[i];
            if table != c.table && (c.kind == Kind::Card || c.options.mode == GEO) {
                self.message(crate::locale::tr(
                    "Bitte zuerst die Tabelle des Visuals wechseln.",
                    "Switch the visual’s table first.",
                ));
                return;
            }
            if table != c.table && !self.book.can_group(table, c.table) {
                self.message(crate::locale::tr(
                    "Bitte zuerst eine eindeutige Beziehung zur Werttabelle erstellen.",
                    "First create a unique relationship to the value table.",
                ));
                return;
            }
            self.mark();
            self.selected = target;
            self.format = false;
        } else {
            self.tab = table;
            self.add_chart(Kind::Column, false);
        }
        let c = &mut self.book.pages[self.page].charts[self.selected.unwrap()];
        c.bind_field(field, numeric, value, target.is_none(), true);
    }
    pub(super) fn extra_visuals(&mut self, ui: &mut Ui) {
        let selected = self
            .selected
            .map(|i| self.book.pages[self.page].charts[i].options.mode);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4., 4.);
            for (mode, label, kind) in [
                (MATRIX, "Matrix", Kind::Table),
                (COMBO, crate::locale::tr("Kombi", "Combo"), Kind::Column),
                (
                    SLICER,
                    crate::locale::tr("Datenschnitt", "Slicer"),
                    Kind::Table,
                ),
                (GEO, crate::locale::tr("Karte", "Map"), Kind::Scatter),
                (
                    WATERFALL,
                    crate::locale::tr("Wasserfall", "Waterfall"),
                    Kind::Column,
                ),
                (GAUGE, crate::locale::tr("Tacho", "Gauge"), Kind::Card),
                (KPI, "KPI", Kind::Line),
                (
                    STACKED,
                    crate::locale::tr("Gestapelt", "Stacked"),
                    Kind::Column,
                ),
                (STACKED_PERCENT, "100 %", Kind::Column),
            ] {
                if ui
                    .selectable_label(selected == Some(mode), RichText::new(label).size(12.))
                    .on_hover_text(crate::locale::tr(
                        MODES[mode],
                        [
                            "Default",
                            "Matrix",
                            "Columns and line",
                            "Slicer",
                            "World map",
                            "Waterfall",
                            "Gauge with target",
                            "Stacked columns",
                            "100% stacked columns",
                            "KPI with trend",
                        ][mode],
                    ))
                    .clicked()
                {
                    let prior = self.selected.and_then(|i| {
                        let o = &self.book.pages[self.page].charts[i].options;
                        if matches!(o.mode, MATRIX | STACKED | STACKED_PERCENT) {
                            o.detail
                        } else {
                            None
                        }
                    });
                    self.add_chart(kind, true);
                    let c = &mut self.book.pages[self.page].charts[self.selected.unwrap()];
                    c.options.mode = mode;
                    if mode == KPI {
                        c.order = 0;
                    }
                    if let Some(t) = self.book.tables.get(c.table) {
                        let mut candidates = (0..t.columns.len()).filter(|&i| {
                            (c.axis_table() != c.table || Some(i) != c.x) && Some(i) != c.y
                        });
                        c.options.detail = match mode {
                            COMBO => candidates.find(|&i| t.numeric(i)),
                            MATRIX => prior.or_else(|| candidates.next()),
                            STACKED | STACKED_PERCENT => prior
                                .or_else(|| candidates.clone().find(|&i| !t.numeric(i)))
                                .or_else(|| candidates.next()),
                            _ => None,
                        };
                        if mode == GEO {
                            c.options = ChartOptions {
                                mode,
                                ..Default::default()
                            };
                            let named = |names: &[&str]| {
                                t.columns
                                    .iter()
                                    .position(|s| names.contains(&s.trim().to_lowercase().as_str()))
                            };
                            let numeric: Vec<_> =
                                (0..t.columns.len()).filter(|&i| t.numeric(i)).collect();
                            c.x = named(&["lon", "lng", "longitude", "längengrad"])
                                .or_else(|| numeric.first().copied());
                            c.y = named(&["lat", "latitude", "breitengrad"])
                                .or_else(|| numeric.iter().find(|i| Some(**i) != c.x).copied());
                        }
                    }
                }
            }
        });
    }
    pub(super) fn bindings_ui(&mut self, ui: &mut Ui, c: &mut Chart) -> bool {
        let mut changed = false;
        ui.strong(crate::locale::tr("Tabelle", "Table"));
        let tables = &self.book.tables;
        let names: Vec<_> = tables.iter().map(|t| t.name.as_str()).collect();
        if combo(ui, "table", &names, &mut c.table) {
            self.tab = c.table;
            let source = Chart::new(c.kind, c.table, Some(&tables[c.table]), 0);
            c.x = source.x;
            c.y = source.y;
            c.agg = source.agg;
            c.options = ChartOptions {
                mode: c.options.mode,
                target: c.options.target,
                ..Default::default()
            };
            changed = true;
        }
        let t = &tables[c.table];
        let mode = c.options.mode;
        let raw = mode == GEO || (mode == 0 && c.kind == Kind::Scatter && c.options.raw_points);
        if !raw && mode != SLICER {
            self.model_measures_button(ui, c);
        }
        if c.kind != Kind::Card && mode != GAUGE {
            if tables.len() > 1 && mode != GEO {
                ui.label(crate::locale::tr("Kategorietabelle", "Category table"));
                let mut from = c.axis_table();
                if combo(ui, "dimension", &names, &mut from) {
                    c.options.dimension = (from != c.table).then_some(from);
                    c.x = Some(0);
                    c.options.period = 0;
                    changed = true;
                }
                if from != c.table && !self.book.can_group(from, c.table) {
                    ui.colored_label(
                        AMBER,
                        crate::locale::tr(
                            "Eindeutige Beziehung zur Werttabelle erforderlich.",
                            "A unique relationship to the value table is required.",
                        ),
                    );
                }
            }
            let mut keys = vec![crate::locale::tr("(keine)", "(none)")];
            keys.extend(tables[c.axis_table()].columns.iter().map(String::as_str));
            ui.strong(match mode {
                GEO => crate::locale::tr("Längengrad", "Longitude"),
                MATRIX => crate::locale::tr("Zeilen", "Rows"),
                SLICER => crate::locale::tr("Filterfeld", "Filter field"),
                _ => crate::locale::tr("Kategorie / X-Achse", "Category / X axis"),
            });
            let mut x = c.x.map_or(0, |i| i + 1);
            if combo(ui, "x", &keys, &mut x) {
                c.x = x.checked_sub(1);
                c.options.period = 0;
                changed = true;
            }
            if c.x.is_some() && !raw && c.kind != Kind::Scatter {
                ui.label(crate::locale::tr("Datum gruppieren", "Date hierarchy"));
                changed |= combo(ui, "period", &PERIODS, &mut c.options.period);
                if c.options.period > 0 {
                    ui.small(crate::locale::tr(
                        "Strg + Klick zeigt die nächste Ebene.",
                        "Ctrl + click to drill down.",
                    ));
                    if c.options.period > 1 {
                        if ui
                            .small_button(crate::locale::tr("Eine Ebene höher", "Drill up"))
                            .clicked()
                        {
                            c.options.period -= 1;
                            changed = true;
                        }
                        if ui
                            .small_button(crate::locale::tr(
                                "Zur Jahresübersicht",
                                "Return to years",
                            ))
                            .clicked()
                        {
                            c.options.period = 1;
                            changed = true;
                        }
                    }
                }
            }
        }
        if mode == SLICER {
            ui.small(crate::locale::tr(
                "Klicken zum Filtern. Erneut klicken zum Zurücksetzen.",
                "Click to filter. Click again to clear.",
            ));
            return changed;
        }
        if c.kind == Kind::Scatter
            && mode == 0
            && ui
                .checkbox(
                    &mut c.options.raw_points,
                    crate::locale::tr("Ein Punkt je Zeile", "One point per row"),
                )
                .changed()
        {
            c.options.period = 0;
            changed = true;
        }
        let mut names = vec![if raw {
            crate::locale::tr("(keine)", "(none)")
        } else if c.options.needs_value {
            crate::locale::tr("Wert fehlt", "Missing value")
        } else {
            crate::locale::tr("Zeilen zählen", "Count rows")
        }];
        names.extend(t.columns.iter().map(String::as_str));
        if raw || c.options.measure.is_empty() {
            ui.strong(if c.design.style == 11 {
                crate::locale::tr("Start", "Start")
            } else if mode == GEO {
                crate::locale::tr("Breitengrad", "Latitude")
            } else {
                crate::locale::tr("Wert / Y-Achse", "Value / Y axis")
            });
            let mut y = c.y.map_or(0, |i| i + 1);
            if combo(ui, "y", &names, &mut y) {
                c.y = y.checked_sub(1);
                c.options.needs_value = false;
                c.agg = if c.y.is_some_and(|i| t.numeric(i)) {
                    0
                } else if c.y.is_none() {
                    2
                } else {
                    5
                };
                changed = true;
            }
            if c.options.needs_value
                && !raw
                && ui
                    .small_button(crate::locale::tr("Zeilen zählen", "Count rows"))
                    .clicked()
            {
                c.options.needs_value = false;
                c.agg = 2;
                changed = true;
            }
            if c.y.is_some() && !raw {
                ui.label(crate::locale::tr("Zusammenfassung", "Aggregation"));
                changed |= combo(ui, "agg", &AGGS, &mut c.agg);
            }
        }
        if raw {
            return changed;
        }
        if matches!(mode, GAUGE | KPI) {
            let mut active = c.options.target.is_some();
            if ui
                .checkbox(&mut active, crate::locale::tr("Zielwert", "Target value"))
                .changed()
            {
                c.options.target = active.then_some(100.);
                changed = true;
            }
            if let Some(target) = &mut c.options.target {
                changed |= ui
                    .add(
                        DragValue::new(target)
                            .speed(0.5)
                            .max_decimals(8)
                            .custom_parser(|s| {
                                s.trim()
                                    .replace('−', "-")
                                    .replace(',', ".")
                                    .parse::<f64>()
                                    .ok()
                                    .filter(|v| v.is_finite())
                            })
                            .range(-f64::MAX..=f64::MAX),
                    )
                    .changed();
            }
            if mode == KPI {
                ui.small(crate::locale::tr("Letzte Kategorie der Datenquelle oder Datumsgruppe. Ohne Ziel gilt der vorherige Wert als Vergleich.", "Last source category or date group. Without a target, the previous value is the reference."));
            } else {
                ui.small(crate::locale::tr(
                    "Automatische Skala für Ist- und Zielwert.",
                    "Scale adjusts to actual and target values.",
                ));
            }
        }
        if matches!(mode, MATRIX | COMBO | STACKED | STACKED_PERCENT) {
            ui.strong(match mode {
                MATRIX => crate::locale::tr("Spalten", "Columns"),
                COMBO if c.design.style == 11 => crate::locale::tr("Ende", "End"),
                COMBO => crate::locale::tr("Linie", "Line"),
                _ => crate::locale::tr("Legende", "Legend"),
            });
            names[0] = crate::locale::tr("(auswählen)", "(select)");
            let mut index = c.options.detail.map_or(0, |i| i + 1);
            if combo(ui, "detail", &names, &mut index) {
                c.options.detail = index.checked_sub(1);
                changed = true;
            }
            if matches!(mode, STACKED | STACKED_PERCENT) {
                ui.small(if mode == STACKED_PERCENT {
                    crate::locale::tr(
                        "Bis zu 12 Reihen. Nur nichtnegative Werte.",
                        "Up to 12 series. Non-negative values only.",
                    )
                } else {
                    crate::locale::tr(
                        "Bis zu 12 Reihen. Positive und negative Werte werden getrennt gestapelt.",
                        "Up to 12 series. Positive and negative values stack separately.",
                    )
                });
            }
            if mode == COMBO {
                changed |= combo(ui, "agg2", &AGGS, &mut c.options.agg2);
                ui.small(crate::locale::tr(
                    "Beide Reihen verwenden dieselbe Skala.",
                    "Both series share one scale.",
                ));
            }
        }
        if c.kind != Kind::Card && mode != KPI {
            ui.label(crate::locale::tr("Reihenfolge", "Sort order"));
            changed |= combo(
                ui,
                "order",
                &[
                    crate::locale::tr("Datenquelle", "Source order"),
                    crate::locale::tr("Absteigend", "Descending"),
                    crate::locale::tr("Aufsteigend", "Ascending"),
                ],
                &mut c.order,
            );
        }
        ui.separator();
        CollapsingHeader::new(crate::locale::tr("Dynamische Kennzahl","Dynamic measure")).default_open(!c.options.measure.is_empty()).show(ui,|ui|{
            ui.small(crate::locale::tr("Berechnung je Gruppe und Filter. Leer lassen für die Standardaggregation.","Calculated per group and filter. Leave blank for the default aggregation."));
            changed|=ui.add(TextEdit::multiline(&mut c.options.measure).desired_rows(3).desired_width(ui.available_width()).char_limit(4097).code_editor().hint_text(crate::locale::tr("SUM([Umsatz]) / COUNTROWS()","SUM([Sales]) / COUNTROWS()"))).changed();
            for m in self.book.measures.iter().filter(|m|m.table==c.table){
                if ui.small_button(&m.name).on_hover_text(&m.expression).clicked(){c.options.measure=format!("[{}]",m.name.replace(']',"]]"));changed=true;}
            }
            if self.book.measures.iter().any(|m|m.table!=c.table) && !self.book.links.is_empty(){
                ui.collapsing(crate::locale::tr("Verknüpfte Kennzahlen","Related measures"),|ui|{
                    for m in self.book.measures.iter().filter(|m|m.table!=c.table && (self.book.can_group(m.table,c.table)||self.book.can_group(c.table,m.table))){
                        let name=format!("'{}'[{}]",self.book.tables[m.table].name.replace('\'',"''"),m.name.replace(']',"]]"));
                        if ui.small_button(&name).on_hover_text(&m.expression).clicked(){c.options.measure=name;changed=true;}
                    }
                });
            }
            ui.horizontal_wrapped(|ui|{
                if ui.small_button(crate::locale::tr("Summe","Sum")).clicked(){
                    let col=c.y.unwrap_or_default();
                    c.options.measure=format!("SUM([{}])",t.columns[col].replace(']',"]]"));
                    changed=true;
                }
                if ui.small_button(crate::locale::tr("Verhältnis","Ratio")).clicked(){
                    let col=c.y.unwrap_or_default();
                    let alt=(0..t.columns.len()).find(|&i|i!=col&&t.numeric(i)).unwrap_or(col);
                    c.options.measure=format!("DIVIDE(SUM([{}]); SUM([{}]))",t.columns[col].replace(']',"]]"),t.columns[alt].replace(']',"]]"));
                    changed=true;
                }
                if ui.small_button(crate::locale::tr("Entfernen","Remove")).clicked(){c.options.measure.clear();changed=true;}
            });
            ui.small(crate::locale::tr("SUM, AVERAGE, MIN, MAX, COUNT, COUNTA, COUNTROWS(), DISTINCTCOUNT, MEDIAN, STDEV, VAR, DIVIDE. Rechenzeichen + − × / und Dezimalpunkt.","SUM, AVERAGE, MIN, MAX, COUNT, COUNTA, COUNTROWS(), DISTINCTCOUNT, MEDIAN, STDEV, VAR, DIVIDE. Use + − × / and a decimal point."));
        });
        if mode != GAUGE {
            ui.small(crate::locale::tr(
                "Umschalt + Klick zeigt die zugrunde liegenden Zeilen.",
                "Shift + click to view the underlying rows.",
            ));
        }
        changed
    }
}
