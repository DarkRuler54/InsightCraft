//! Session-only pinning. Every SQL result and the exact predicate producing
//! it lives in the same undo snapshot. A saved report contains only the rows.
use super::*;
#[path = "profiles.rs"]
mod profiles;

#[derive(Clone)]
pub struct Plan {
    base: Source,
    fields: Vec<String>,
    dialect: usize,
    axes: [usize; 2],
    val: usize,
    agg: usize,
    levels: Vec<(usize, Option<String>)>,
    // None = all groups, Some(None) = SQL NULL. Empty text is distinct.
    selection: [Option<Option<String>>; 2],
    columns: [Vec<String>; 3],
}
impl Plan {
    pub(super) fn from_session(d: &Session) -> Result<Self, String> {
        let Some((first, _)) = &d.result else {
            return Err(invalid());
        };
        let [(second, _), (total, _)] = d.extra.as_slice() else {
            return Err(invalid());
        };
        Ok(Self {
            base: d.base.clone().ok_or_else(invalid)?,
            fields: d.fields.clone(),
            dialect: d.dialect,
            axes: [d.dim, d.second],
            val: d.val,
            agg: d.agg,
            levels: d.levels.clone(),
            selection: [None, None],
            columns: [
                first.columns.clone(),
                second.columns.clone(),
                total.columns.clone(),
            ],
        })
    }
    pub fn is_remote(&self) -> bool {
        matches!(self.base, Source::Odbc(..))
    }
    fn query(&self, slot: usize) -> Result<Source, String> {
        let mut d = Session {
            base: Some(self.base.clone()),
            dialect: self.dialect,
            fields: self.fields.clone(),
            dim: self.axes[0],
            val: self.val,
            agg: self.agg,
            levels: self.levels.clone(),
            ..Default::default()
        };
        for (i, key) in self.selection.iter().enumerate() {
            if let Some(key) = key {
                d.levels.push((self.axes[i], key.clone()));
            }
        }
        d.make_sql(true, self.axes.get(slot).copied())
    }
    pub fn load(&self, slot: usize) -> Result<Table, String> {
        let expected = self.columns.get(slot).ok_or_else(invalid)?;
        let t = self.query(slot)?.load()?;
        if t.rows.len() > 5000 {
            return Err(tr(
                "Mehr als 5.000 Gruppen. Bitte die Quelle eingrenzen.",
                "Over 5,000 groups. Narrow the source first.",
            )
            .into());
        }
        if &t.columns != expected
            || t.rows
                .iter()
                .any(|r| r.len() != 4 || (!r[1].is_empty() && number(&r[1]).is_none()))
        {
            return Err(tr(
                "Die Datenquelle hat sich geändert. Bitte Gruppierungen und Kennzahl prüfen.",
                "The data source changed. Check groupings and metric.",
            )
            .into());
        }
        Ok(t)
    }
}

fn connected(book: &Book, table: usize) -> Option<(&Arc<Plan>, usize)> {
    match book.bindings.get(table)?.as_ref()? {
        Source::Live(plan, slot) => Some((plan, *slot)),
        _ => None,
    }
}
impl Studio {
    fn live_change(&mut self, ctx: &Context, current: &Arc<Plan>, next: Plan) {
        if self.hub.job.is_some() {
            return;
        }
        let mut book = self.book.clone();
        // A copied query can share a source. Query each slot once, then
        // run every copy's own transformation steps on the fresh result.
        let mut tables: [Vec<usize>; 3] = Default::default();
        for (i, binding) in book.bindings.iter().enumerate() {
            if let Some(Source::Live(plan, slot)) = binding {
                if Arc::ptr_eq(plan, current) {
                    if let Some(group) = tables.get_mut(*slot) {
                        group.push(i);
                    }
                }
            }
        }
        if tables.iter().any(Vec::is_empty) {
            self.message(tr(
                "Die Live-Tabellen wurden geändert. Übernehmen Sie das Dashboard erneut.",
                "Live tables changed. Pin the dashboard again.",
            ));
            return;
        }
        let revision = self.hub.revision;
        let next = Arc::new(next);
        self.hub.last_tick = Some(Instant::now());
        self.run_worker(ctx, move || {
            let mut updates = Vec::new();
            for (slot, group) in tables.into_iter().enumerate() {
                let data = next.load(slot)?;
                for table in group {
                    updates.push((table, data.clone()));
                    book.bindings[table] = Some(Source::Live(next.clone(), slot));
                }
            }
            let count = updates.len();
            query::refresh_many(&mut book, updates)?;
            book.validate()?;
            Ok(workspace::Load::Refreshed(book, count, revision))
        });
    }

    /// Intercept only clicks on the two original SQL category columns. Ordinary
    /// page filters, modified visuals and Shift-click detail remain local.
    pub fn live_click(&mut self, ctx: &Context, index: usize, f: &Filter) -> bool {
        if f.col != 0 || f.op != 0 {
            return false;
        }
        let Some((plan, slot)) = connected(&self.book, f.table) else {
            return false;
        };
        let chart = &self.book.pages[self.page].charts[index];
        if slot >= 2
            || self.book.tables[f.table].columns != plan.columns[slot]
            || chart.table != f.table
            || chart.x != Some(0)
            || chart.y != Some(1)
            || chart.agg != 0
            || chart.options.mode != 0
            || !chart.options.measure.is_empty()
            || !matches!(chart.kind, Kind::Bar | Kind::Column)
        {
            return false;
        }
        let plan = plan.clone();
        let mut rows = self.book.tables[f.table]
            .rows
            .iter()
            .filter(|r| r.first() == Some(&f.term));
        let Some(row) = rows.next() else { return false };
        if row.len() != 4 || rows.next().is_some() || !matches!(row[3].as_str(), "0" | "1") {
            self.message(tr(
                "Die Kategorie ist nicht eindeutig. Bitte leere Werte in der Quelle unterscheiden.",
                "This category is ambiguous. Distinguish blank values in the source.",
            ));
            return true;
        }
        let key = (row[3] == "0").then(|| row[0].clone());
        let mut next = (*plan).clone();
        next.selection[slot] = if next.selection[slot].as_ref() == Some(&key) {
            None
        } else {
            Some(key)
        };
        self.live_change(ctx, &plan, next);
        true
    }

    /// The bar is outside the export rectangle and only exists when the
    /// current report was connected by the user during this session.
    pub fn live_bar(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        let mut plans = Vec::new();
        for c in &self.book.pages[self.page].charts {
            if c.kind == Kind::Text {
                continue;
            }
            if let Some((plan, _)) = connected(&self.book, c.table) {
                if !plans.iter().any(|p| Arc::ptr_eq(p, plan)) {
                    plans.push(plan.clone())
                }
            }
        }
        if plans.is_empty() {
            return area;
        }
        let height = 34.;
        let head = rect(area.left(), area.top(), area.width(), height);
        fill(ui.painter(), head, tint());
        let mut bar = child(ui, head.shrink2(vec2(7., 4.)), "live_report");
        ScrollArea::horizontal()
            .id_salt("live_choices")
            .show(&mut bar, |ui| {
                ui.horizontal(|ui| {
                    for (i, plan) in plans.into_iter().enumerate() {
                        if i > 0 {
                            ui.separator();
                        }
                        self.live_controls(ui, &plan);
                    }
                });
            });
        Rect::from_min_max(pos2(area.left(), head.bottom()), area.max)
    }

    fn live_controls(&mut self, ui: &mut Ui, plan: &Arc<Plan>) {
        ui.strong("DirectQuery").on_hover_text(tr(
            "Ein Balkenklick filtert die verbundenen Tabellen im Bericht. Die gespeicherte Datei enthält nur die letzten Ergebnisse.",
            "Click a bar to filter all linked report tables. The saved file contains only the latest results.",
        ));
        if ui.button(tr("Neu abfragen", "Run again")).clicked() {
            self.live_change(ui.ctx(), plan, (**plan).clone());
        }
        if !plan.levels.is_empty() {
            let filters = plan
                .levels
                .iter()
                .map(|(field, value)| plan.label(*field, value.as_deref()))
                .collect::<Vec<_>>()
                .join("\n");
            ui.small(format!(
                "{} · {}",
                tr("Festgelegte Filter", "Fixed filters"),
                plan.levels.len()
            ))
            .on_hover_text(filters);
        }
        if plan.selection.iter().all(Option::is_none) {
            ui.small(tr("Balken zum Filtern anklicken", "Click a bar to filter"));
        } else {
            if ui.button(tr("Zurücksetzen", "Reset")).clicked() {
                let mut next = (**plan).clone();
                next.selection = [None, None];
                self.live_change(ui.ctx(), plan, next);
            }
            for (slot, key) in plan.selection.iter().enumerate() {
                if let Some(value) = key {
                    let text = plan.label(plan.axes[slot], value.as_deref());
                    let caption: String = text.chars().take(36).collect();
                    if ui
                        .button(format!("{caption}  ×"))
                        .on_hover_text(text)
                        .clicked()
                    {
                        let mut next = (**plan).clone();
                        next.selection[slot] = None;
                        self.live_change(ui.ctx(), plan, next);
                    }
                }
            }
        }
        if ui
            .button(tr("Trennen", "Disconnect"))
            .on_hover_text(tr(
                "Ergebnisse behalten und SQL-Aktualisierung für die verbundenen Tabellen beenden.",
                "Keep results and stop SQL refresh for the linked tables.",
            ))
            .clicked()
        {
            self.mark();
            for binding in &mut self.book.bindings {
                if matches!(binding, Some(Source::Live(p,_)) if Arc::ptr_eq(plan,p)) {
                    *binding = None;
                }
            }
        }
    }
}

impl Plan {
    fn label(&self, field: usize, value: Option<&str>) -> String {
        let name = &self.fields[field];
        let label = match value {
            None => "NULL",
            Some("") => tr("(leer)", "(empty)"),
            Some(v) => v,
        };
        format!("{name} = {label}")
    }
}
