//! Server-side exploration. Queries and credentials live only in this session.
use crate::*;
use locale::tr;
use std::sync::mpsc::{self, Receiver};
use workspace::Source;
#[path = "direct_canvas.rs"]
mod canvas;
pub use canvas::Plan;

type Data = Result<Vec<(Table, Source)>, String>;
use std::time::{Duration, Instant};
#[derive(Default)]
pub struct Session {
    base: Option<Source>,
    dialect: usize,
    fields: Vec<String>,
    dim: usize,
    val: usize,
    agg: usize,
    levels: Vec<(usize, Option<String>)>,
    pending: Option<Receiver<Data>>,
    result: Option<(Table, Source)>,
    error: String,
    live: bool,
    snapshot: bool,
    second: usize,
    extra: Vec<(Table, Source)>,
    interval: usize,
    completed: Option<Instant>,
    again: bool,
}
fn invalid() -> String {
    tr(
        "Bitte einfache, eindeutige Spaltennamen oder SQL-Aliase angeben.",
        "Use simple, distinct column names or SQL aliases.",
    )
    .into()
}
impl Session {
    fn column(&self, col: usize) -> Result<String, String> {
        let name = self.fields.get(col).ok_or_else(invalid)?;
        if name.trim().is_empty()
            || name.len() > 256
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.'))
        {
            return Err(invalid());
        }
        Ok(match self.dialect {
            1 => format!("[{name}]"),
            3 => format!("\u{60}{name}\u{60}"),
            _ => format!("\"{name}\""),
        })
    }
    fn query(&self) -> Result<Source, String> {
        self.statement(true)
    }
    fn statement(&self, limited: bool) -> Result<Source, String> {
        self.make_sql(limited, Some(self.dim))
    }
    fn make_sql(&self, limited: bool, axis: Option<usize>) -> Result<Source, String> {
        let src = self.base.as_ref().ok_or_else(invalid)?;
        let base = match src {
            Source::File(..) | Source::Live(..) => return Err(invalid()),
            Source::Sqlite(_, q) | Source::Odbc(_, q) => q,
        };
        let base = base.trim().trim_end_matches(';').trim_end();
        if !base
            .split_whitespace()
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("SELECT"))
            || base.contains([';', '\0'])
            || base.contains("--")
            || base.contains("/*")
        {
            return Err(tr(
                "Eine SELECT-Abfrage ohne Kommentare als Unterabfrage verwenden.",
                "Use a single SELECT without comments, suitable as a subquery.",
            )
            .into());
        }
        let from = format!("({base}) AS ic_source");
        let sql = if self.fields.is_empty() {
            format!("SELECT * FROM {from} WHERE 1=0")
        } else {
            let dim = self.column(axis.unwrap_or(self.dim))?;
            let val = self.column(self.val)?;
            let measure = match self.agg {
                0 => "COUNT(*)".into(),
                1 => format!("SUM({val})"),
                2 if self.dialect == 1 => format!("AVG(CAST({val} AS FLOAT))"),
                2 => format!("AVG({val})"),
                3 => format!("MIN({val})"),
                4 => format!("MAX({val})"),
                5 => format!("COUNT(DISTINCT {val})"),
                _ => return Err(invalid()),
            };
            let mut filters = Vec::new();
            for (column, label) in &self.levels {
                let col = self.column(*column)?;
                if let Some(text) = label {
                    if text.len() > 4096
                        || text.contains(['\\', ';', '{', '}', '#'])
                        || text.chars().any(char::is_control)
                        || text.contains("/*")
                        || text.contains("--")
                    {
                        return Err(tr("Dieser Filterwert lässt sich nicht eindeutig an den Treiber übergeben.","This value cannot be passed unambiguously to the driver.").into());
                    }
                    let prefix = if self.dialect == 1 { "N" } else { "" };
                    // Derived SQLite expressions may have no type affinity.
                    let lhs = if matches!(src, Source::Sqlite(..)) {
                        format!("CAST({col} AS TEXT)")
                    } else {
                        col
                    };
                    filters.push(format!("{lhs}={prefix}'{}'", text.replace('\'', "''")));
                } else {
                    filters.push(format!("{col} IS NULL"))
                }
            }
            let pred = if filters.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", filters.join(" AND "))
            };
            let top = if limited && self.dialect == 1 {
                "TOP 5001 "
            } else {
                ""
            };
            let end = if limited && matches!(self.dialect, 0 | 2 | 3) {
                " LIMIT 5001"
            } else {
                ""
            };
            if axis.is_none() {
                format!("SELECT 'Total' AS Category, {measure} AS Metric, COUNT(*) AS SourceRows, 0 AS MissingKey FROM {from} {pred}")
            } else {
                format!("SELECT {top}{dim} AS Category, {measure} AS Metric, COUNT(*) AS SourceRows, CASE WHEN {dim} IS NULL THEN 1 ELSE 0 END AS MissingKey FROM {from} {pred} GROUP BY {dim} ORDER BY 2 DESC{end}")
            }
        };
        Ok(match src {
            Source::Sqlite(path, _) => Source::Sqlite(path.clone(), sql),
            Source::Odbc(conn, _) => Source::Odbc(conn.clone(), sql),
            Source::File(..) | Source::Live(..) => return Err(invalid()),
        })
    }
    pub fn uses_odbc(&self) -> bool {
        self.base.as_ref().is_some_and(Source::is_remote)
    }
    pub fn connect(&mut self, src: Source, dialect: usize, ctx: &Context) {
        *self = Self {
            base: Some(src),
            dialect,
            ..Self::default()
        };
        self.request(ctx);
    }
    fn sources(&self, limited: bool) -> Result<Vec<Source>, String> {
        let mut sources = vec![if limited {
            self.query()?
        } else {
            self.statement(false)?
        }];
        if self.live && !self.fields.is_empty() {
            if self.second == self.dim {
                return Err(tr(
                    "Zwei verschiedene Gruppierungen auswählen.",
                    "Choose two different groupings.",
                )
                .into());
            }
            sources.push(self.make_sql(limited, Some(self.second))?);
            sources.push(self.make_sql(limited, None)?);
        }
        Ok(sources)
    }
    fn request(&mut self, ctx: &Context) {
        self.result = None;
        self.extra.clear();
        self.completed = None;
        self.error.clear();
        // Keep only the newest interaction while a slow driver is still running.
        self.again = self.pending.is_some();
        if self.again {
            return;
        }
        let sources = match self.sources(true) {
            Ok(q) => q,
            Err(e) => {
                self.error = e;
                return;
            }
        };
        let (send, recv) = mpsc::channel();
        self.pending = Some(recv);
        let en = locale::english();
        let ctx = ctx.clone();
        let schema = self.fields.is_empty();
        std::thread::spawn(move || {
            locale::set_worker(en);
            let batch=sources.into_iter().map(|src|{
                let t=src.load()?;
                if !schema {
                    if t.rows.len()>5000 {return Err(tr("Mehr als 5.000 Gruppen. Bitte gröber gruppieren oder die Quelle eingrenzen.",
                        "Over 5,000 groups. Choose a coarser grouping or narrow the source.").into())}
                    if t.columns.len()!=4 || t.rows.iter().any(|row|row.len()!=4){return Err(invalid())}
                }
                Ok((t,src))
            }).collect::<Data>();
            let _ = send.send(batch);
            ctx.request_repaint();
        });
    }
    fn receive(&mut self, ctx: &Context) {
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Ok(x) => x,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(tr("Verbindung unterbrochen.", "Disconnected.").into())
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
        };
        self.pending = None;
        if self.again {
            self.request(ctx);
            return;
        }
        match result {
            Err(e) => self.error = e,
            Ok(mut batch) if self.fields.is_empty() => {
                self.fields = batch.remove(0).0.columns;
                if self.fields.is_empty() {
                    self.error = invalid();
                    return;
                }
                self.val = usize::from(self.fields.len() > 1);
                self.second = 2.min(self.fields.len() - 1);
                self.request(ctx);
            }
            Ok(mut batch) => {
                self.result = Some(batch.remove(0));
                self.extra = batch;
                self.completed = Some(Instant::now());
            }
        }
    }
    fn due(&self, ctx: &Context) -> bool {
        if self.live && self.interval > 0 {
            if let Some(done) = self.completed {
                let left = Duration::from_secs([0, 15, 60, 300][self.interval])
                    .saturating_sub(done.elapsed());
                if left.is_zero() {
                    return true;
                }
                ctx.request_repaint_after(left);
            }
        }
        false
    }
    fn ui(&mut self, ui: &mut Ui) -> bool {
        self.receive(ui.ctx());
        let mut update = self.due(ui.ctx());
        let mut pin = false;
        let mut clear = false;
        ui.horizontal(|ui| {
            ui.heading("DirectQuery");
            ui.label(RichText::new(self.base.as_ref().map_or("", Source::label)).color(accent()));
            if ui.button(tr("Neu abfragen", "Run again")).clicked() {
                update = true
            }
            if ui.button(tr("Trennen", "Disconnect")).clicked() {
                clear = true
            }
            if self.pending.is_some() {
                ui.spinner();
                ui.label(tr("Abfrage läuft …", "Running query …"));
            }
        });
        if clear {
            *self = Session::default();
            return false;
        }
        if self.fields.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                update |= ui
                    .selectable_value(&mut self.live, false, tr("Detailanalyse", "Explore"))
                    .changed();
                update |= ui
                    .selectable_value(&mut self.live, true, "Live-Dashboard")
                    .changed();
                if self.live {
                    ui.label(tr("Aktualisierung", "Refresh"));
                    update |= combo(
                        ui,
                        "interval",
                        &[tr("Manuell", "Manual"), "15 s", "1 min", "5 min"],
                        &mut self.interval,
                    );
                }
            });
        }
        if self.live {
            ui.small(tr("Ein Klick filtert beide Diagramme und die Kennzahl in der Datenbank. Die automatische Aktualisierung läuft nur in dieser Ansicht.","Click to filter both charts and the metric at the source. Automatic refresh runs only in this view."));
        } else {
            ui.label(tr("Gruppierung und Filter werden in der Datenbank ausgeführt. Eine Zeile anklicken, um die nächste Ebene abzufragen.","Grouping and filtering run in the database. Click a row to query the next level."));
        }
        if !self.fields.is_empty() {
            ui.columns(3, |cols| {
                cols[0].label(tr("Gruppieren nach", "Group by"));
                update |= combo(
                    &mut cols[0],
                    "direct_dimension",
                    &self.fields,
                    &mut self.dim,
                );
                cols[1].label(tr("Berechnung", "Calculation"));
                let ops = if locale::english() {
                    [
                        "Count rows",
                        "Sum",
                        "Average",
                        "Minimum",
                        "Maximum",
                        "Distinct count",
                    ]
                } else {
                    [
                        "Zeilen zählen",
                        "Summe",
                        "Mittelwert",
                        "Minimum",
                        "Maximum",
                        "Eindeutige Werte",
                    ]
                };
                update |= combo(&mut cols[1], "direct_op", &ops, &mut self.agg);
                cols[2].label(tr("Wertspalte", "Value field"));
                cols[2].add_enabled_ui(self.agg != 0, |ui| {
                    update |= combo(ui, "direct_value", &self.fields, &mut self.val)
                });
            });
        }
        if self.live {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Zweite Gruppierung", "Second grouping"));
                update |= combo(ui, "dimension_b", &self.fields, &mut self.second);
            });
        }
        if !self.levels.is_empty() {
            let mut back = None;
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Alle Filter löschen", "Clear all")).clicked() {
                    back = Some(if self.live { usize::MAX } else { 0 })
                }
                for (i, (field, v)) in self.levels.iter().enumerate() {
                    if ui
                        .button(format!(
                            "{} = {}  ×",
                            self.fields[*field],
                            v.as_deref().unwrap_or("NULL")
                        ))
                        .clicked()
                    {
                        back = Some(i)
                    }
                }
            });
            if let Some(i) = back {
                if self.live {
                    if i == usize::MAX {
                        self.levels.clear()
                    } else {
                        self.levels.remove(i);
                    }
                } else {
                    self.dim = self.levels[i].0;
                    self.levels.truncate(i);
                }
                update = true;
            }
        }
        if update {
            self.request(ui.ctx())
        }
        if !self.error.is_empty() {
            ui.colored_label(error_text(), &self.error);
        }
        if self.live && self.extra.len() == 2 {
            let other = &self.extra[0].0;
            if let (Some((t, _)), Some(total)) = (&self.result, self.extra[1].0.rows.first()) {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.strong(tr("Kennzahl", "Metric"));
                    ui.label(
                        RichText::new(if total[1].is_empty() {
                            "—"
                        } else {
                            &total[1]
                        })
                        .size(23.)
                        .color(accent()),
                    );
                    ui.label(format!("{} {}", total[2], tr("Datenzeilen", "rows")));
                    if ui
                        .add_enabled(
                            !t.rows.is_empty() && !other.rows.is_empty(),
                            Button::new(tr("Als Berichtsseite übernehmen", "Pin as report page")),
                        )
                        .clicked()
                    {
                        pin = true;
                    }
                    ui.checkbox(&mut self.snapshot,tr("Nur Momentaufnahme","Snapshot only")).on_hover_text(tr("Ohne Häkchen fragt ein Balkenklick in dieser Sitzung die Datenbank erneut ab. Gespeichert werden nur die letzten Ergebnisse.","Unchecked, a click on a report bar runs a fresh query during this session. Saving stores only the latest results."));
                });
                let mut hit = None;
                ui.columns(2, |cols| {
                    for (n, (axis, data)) in [(self.dim, t), (self.second, other)]
                        .into_iter()
                        .enumerate()
                    {
                        cols[n].strong(&self.fields[axis]);
                        if let Some(item) = Self::bars(&mut cols[n], data, axis, self.levels.len())
                        {
                            hit = Some(item)
                        }
                    }
                });
                if let Some((axis, key)) = hit {
                    self.levels.retain(|(f, _)| *f != axis);
                    self.levels.push((axis, key));
                    self.request(ui.ctx());
                }
            }
            return pin;
        }
        let mut drill = None;
        if let Some((t, _)) = &self.result {
            ui.separator();
            let rows: u128 = t
                .rows
                .iter()
                .filter_map(|r| r[2].parse::<u64>().ok().map(u128::from))
                .sum();
            ui.horizontal(|ui| {
                let summary = if locale::english() {
                    format!("{rows} rows · {} groups", t.rows.len())
                } else {
                    format!("{rows} Datenzeilen · {} Gruppen", t.rows.len())
                };
                ui.strong(summary);
                if ui
                    .add_enabled(
                        !t.rows.is_empty(),
                        Button::new(tr("Ergebnis in Bericht übernehmen", "Pin result to report")),
                    )
                    .clicked()
                {
                    pin = true
                }
                ui.small(tr(
                    "Speichert nur die gruppierte Tabelle.",
                    "Only the grouped table is saved.",
                ));
            });
            drill = Self::bars(ui, t, self.dim, self.levels.len());
        }
        if let Some(level) = drill {
            self.levels.push(level);
            if let Some(next) = (0..self.fields.len()).find(|i| {
                (*i != self.val || self.agg == 0) && self.levels.iter().all(|(used, _)| used != i)
            }) {
                self.dim = next;
            }
            self.request(ui.ctx());
        }
        pin
    }
    fn bars(ui: &mut Ui, t: &Table, axis: usize, depth: usize) -> Option<(usize, Option<String>)> {
        let mut drill = None;
        let max = t
            .rows
            .iter()
            .filter_map(|r| number(&r[1]))
            .map(f64::abs)
            .fold(0., f64::max);
        let h = (ui.available_height() - 6.).max(60.);
        ScrollArea::vertical()
            .id_salt(("direct_rows", axis))
            .max_height(h)
            .show_rows(ui, 27., t.rows.len(), |ui, range| {
                for i in range {
                    let item = &t.rows[i];
                    let label = if item[3] == "1" {
                        "NULL"
                    } else if item[0].is_empty() {
                        tr("(leer)", "(empty)")
                    } else {
                        &item[0]
                    };
                    let (r, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 27.), Sense::click());
                    if resp.hovered() {
                        fill(ui.painter(), r, tint())
                    }
                    let w = r.width();
                    let p = ui.painter().with_clip_rect(r.shrink(1.));
                    let a = r.left_center();
                    txt(
                        &p.with_clip_rect(rect(r.left(), r.top(), w * 0.29, 27.)),
                        a + vec2(6., 0.),
                        Align2::LEFT_CENTER,
                        label,
                        14.,
                        ink(),
                    );
                    if let Some(n) = number(&item[1]).filter(|_| max > 0.) {
                        let color = if n < 0. { error_text() } else { accent() };
                        p.rect_filled(
                            rect(
                                r.left() + w * 0.30,
                                r.top() + 6.,
                                w * 0.42 * (n.abs() / max) as f32,
                                15.,
                            ),
                            3,
                            color,
                        );
                    }
                    txt(
                        &p,
                        r.right_center() - vec2(6., 0.),
                        Align2::RIGHT_CENTER,
                        if item[1].is_empty() { "—" } else { &item[1] },
                        14.,
                        ink(),
                    );
                    let res = resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(label);
                    if res.clicked() && depth < 12 {
                        drill = Some((axis, (item[3] != "1").then(|| item[0].clone())));
                    }
                }
            });

        drill
    }
}
impl Studio {
    pub fn direct_view(&mut self, ui: &mut Ui, r: Rect) {
        fill(ui.painter(), r, paper());
        let mut view = child(ui, r.shrink(18.), "direct_view");
        if self.direct.base.is_none() {
            view.heading("DirectQuery");
            view.label(tr("Daten direkt in der Datenbank gruppieren. Es wird keine vollständige Tabelle geladen.","Group data in the database without loading the complete table."));
            if primary(
                &mut view,
                tr("Mit Datenbank verbinden", "Connect to database"),
            ) {
                self.tools(44)
            }
        } else if self.direct.ui(&mut view) {
            if self.direct.live {
                if let Err(e) = self.pin_live() {
                    self.message(&e)
                }
            } else {
                self.pin_direct();
            }
        }
    }
    fn pin_live(&mut self) -> Result<(), String> {
        let d = &self.direct;
        let plan = (!d.snapshot)
            .then(|| Plan::from_session(d).map(Arc::new))
            .transpose()?;
        let data = d.result.iter().chain(&d.extra);
        if d.extra.len() != 2 || d.result.is_none() {
            return Err(invalid());
        }
        let mut next = self.book.clone();
        let mut page = Page {
            name: unique("DirectQuery", next.pages.iter().map(|p| p.name.as_str())),
            ..Default::default()
        };
        for (i, (data, _)) in data.enumerate() {
            if !data.rows.iter().any(|r| !r[1].trim().is_empty())
                || data
                    .rows
                    .iter()
                    .any(|r| !r[1].trim().is_empty() && number(&r[1]).is_none())
            {
                return Err(tr(
                    "Für die Berichtsseite eine numerische Kennzahl auswählen.",
                    "Choose a numeric metric to pin a report page.",
                )
                .into());
            }
            let mut t = data.clone();
            let caption = match i {
                0 => &d.fields[d.dim],
                1 => &d.fields[d.second],
                _ => tr("Gesamt", "Total"),
            };
            t.name = format!("DirectQuery · {caption}");
            let table = next.tables.len();
            next.add(t);
            next.bindings.resize(table + 1, None);
            next.bindings[table] = plan.as_ref().map(|plan| Source::Live(plan.clone(), i));
            let mut c = Chart::new(
                if i == 2 { Kind::Card } else { Kind::Bar },
                table,
                Some(&next.tables[table]),
                i,
            );
            c.x = Some(0);
            c.y = Some(1);
            c.agg = 0;
            c.title = format!(
                "{} · {}",
                caption,
                if d.agg == 0 {
                    tr("Zeilen", "Rows")
                } else {
                    &d.fields[d.val]
                }
            );
            c.bounds = match i {
                0 => [0.025, 0.31, 0.46, 0.65],
                1 => [0.515, 0.31, 0.46, 0.65],
                _ => [0.025, 0.04, 0.95, 0.23],
            };
            page.charts.push(c);
        }
        next.pages.push(page);
        next.validate()?;
        self.mark();
        self.book = next;
        self.switch_page(self.book.pages.len() - 1);
        Ok(())
    }
    fn pin_direct(&mut self) {
        let Some((mut t, _)) = self.direct.result.clone() else {
            return;
        };
        let Ok(src) = self.direct.statement(false) else {
            return;
        };
        t.name = format!("DirectQuery · {}", self.direct.fields[self.direct.dim]);
        self.mark();
        self.tab = self.book.tables.len();
        self.book.add(t);
        self.book.bindings.resize(self.tab + 1, None);
        self.book.bindings[self.tab] = Some(src);
        let page = &mut self.book.pages[self.page];
        let mut c = Chart::new(
            Kind::Bar,
            self.tab,
            Some(&self.book.tables[self.tab]),
            page.charts.len(),
        );
        c.title = format!(
            "{} · {}",
            self.direct.fields[self.direct.dim],
            if self.direct.agg == 0 {
                tr("Zeilen", "Rows")
            } else {
                &self.direct.fields[self.direct.val]
            }
        );
        c.x = Some(0);
        c.y = Some(1);
        c.agg = 0;
        c.place(&page.charts);
        self.selected = Some(page.charts.len());
        page.charts.push(c);
        self.show(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wait(s: &mut Session, ctx: &Context) {
        let start = std::time::Instant::now();
        while s.pending.is_some() {
            assert!(start.elapsed().as_secs() < 30);
            std::thread::sleep(std::time::Duration::from_millis(5));
            s.receive(ctx);
        }
        assert!(s.error.is_empty(), "{}", s.error);
    }

    #[test]
    fn six_aggregations_drill_and_pin_from_one_million_rows() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("large-source-{}.db", std::process::id()));
        fs::File::create_new(&path).unwrap();
        let base="SELECT CASE WHEN x%2=0 THEN 'O''Brien' ELSE 'Nord' END AS Region, x%10 AS Betrag, x%3 AS Klasse FROM (WITH RECURSIVE seq(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM seq WHERE x<1000000) SELECT x FROM seq)";
        let ctx = Context::default();
        let mut s = Studio::new(None);
        let d = &mut s.direct;
        d.connect(Source::Sqlite(path.clone(), base.into()), 0, &ctx);
        wait(d, &ctx);
        assert_eq!(d.result.as_ref().unwrap().0.rows.len(), 2);
        let row = |s: &Session| {
            s.result
                .as_ref()
                .unwrap()
                .0
                .rows
                .iter()
                .find(|r| r[0] == "O'Brien")
                .unwrap()[1]
                .clone()
        };
        assert_eq!(row(d), "500000");
        d.levels.push((0, Some("O'Brien".to_string())));
        for (agg, expected) in [(1, 2_000_000.), (2, 4.), (3, 0.), (4, 8.), (5, 5.)] {
            d.agg = agg;
            d.request(&ctx);
            wait(d, &ctx);
            assert_eq!(number(&row(d)), Some(expected));
        }
        d.agg = 0;
        d.dim = 2;
        d.request(&ctx);
        wait(d, &ctx);
        assert_eq!(d.result.as_ref().unwrap().0.rows.len(), 3);
        s.pin_direct();
        s.book.validate().unwrap();
        assert_eq!(s.book.tables[0].rows.len(), 3);
        assert_eq!(s.book.pages[0].charts.len(), 1);
        assert!(!serde_json::to_string(&s.book).unwrap().contains("seq("));
        assert_eq!(
            s.book.bindings[0]
                .as_ref()
                .unwrap()
                .load()
                .unwrap()
                .rows
                .len(),
            3
        );
        s.undo(false);
        assert!(s.book.tables.is_empty());
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn live_dashboard_filters_at_source_and_pins_a_refreshable_page() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("live-{}.db", std::process::id()));
        fs::File::create_new(&path).unwrap();
        let sql="SELECT 'North' AS Region, 10 AS Amount, 'A' AS Item UNION ALL SELECT 'North', 10, 'B' UNION ALL SELECT 'North',40,'A' UNION ALL SELECT 'South',100,'C'";
        let ctx = Context::default();
        let mut studio = Studio::new(None);
        let s = &mut studio.direct;
        s.connect(Source::Sqlite(path.clone(), sql.into()), 0, &ctx);
        wait(s, &ctx);
        s.live = true;
        s.agg = 2;
        s.request(&ctx);
        wait(s, &ctx);
        assert_eq!(s.extra[0].0.rows.len(), 3);
        assert_eq!(number(&s.extra[1].0.rows[0][1]), Some(40.0));
        s.agg = 5;
        s.request(&ctx);
        s.levels.push((0, Some("North".into())));
        s.request(&ctx);
        assert!(s.again);
        wait(s, &ctx);
        assert_eq!(s.extra[0].0.rows.len(), 2);
        assert_eq!(s.extra[1].0.rows[0][1], "2");
        assert_eq!(s.extra[1].0.rows[0][2], "3");
        s.interval = 1;
        assert!(!s.due(&ctx));
        s.completed = Some(Instant::now() - Duration::from_secs(16));
        assert!(s.due(&ctx));
        s.interval = 0;
        assert!(!s.due(&ctx));
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                assert!(!s.ui(ui));
            });
        });
        studio.pin_live().unwrap();
        assert_eq!(studio.page, 1);
        assert_eq!(studio.book.pages[1].charts.len(), 3);
        for (i, t) in studio.book.tables.iter().enumerate() {
            let src = studio.book.bindings[i].as_ref().unwrap();
            assert_eq!(t.rows, src.load().unwrap().rows);
        }
        assert!(!serde_json::to_string(&studio.book)
            .unwrap()
            .contains("UNION"));
        studio.undo(false);
        assert!(studio.book.tables.is_empty());
        let s = &mut studio.direct;
        s.second = s.dim;
        s.request(&ctx);
        assert!(!s.error.is_empty() && s.result.is_none() && s.extra.is_empty());
        fs::remove_file(path).unwrap();
    }
    fn wait_job(studio: &mut Studio, ctx: &Context) {
        let start = Instant::now();
        assert!(studio.hub.job.is_some());
        while studio.hub.job.is_some() {
            assert!(start.elapsed().as_secs() < 30);
            std::thread::sleep(Duration::from_millis(5));
            studio.begin_frame(ctx);
        }
    }

    fn from_sql(name: &str, sql: &str, snapshot: bool) -> (Studio, Context, PathBuf) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("canvas-{name}-{}.db", std::process::id()));
        fs::File::create_new(&path).unwrap();
        let ctx = Context::default();
        let mut studio = Studio::new(None);
        let s = &mut studio.direct;
        s.connect(Source::Sqlite(path.clone(), sql.into()), 0, &ctx);
        wait(s, &ctx);
        s.live = true;
        s.agg = 1;
        s.snapshot = snapshot;
        s.request(&ctx);
        wait(s, &ctx);
        studio.pin_live().unwrap();
        (studio, ctx, path)
    }

    fn click(studio: &mut Studio, ctx: &Context, axis: usize, term: &str) -> bool {
        let filter = studio.book.pages[studio.page].charts[axis]
            .axis_filter(term.into())
            .unwrap();
        studio.live_click(ctx, axis, &filter)
    }

    #[test]
    fn report_cross_filter_requeries_both_axes_and_total_and_preserves_undo() {
        let sql="SELECT 'O''Brien' AS Region, 10 AS Amount, 'A' AS Item UNION ALL SELECT 'O''Brien', 15, 'B' UNION ALL SELECT 'South', 40, 'A' UNION ALL SELECT NULL, 11, 'B'";
        let (mut s, ctx, path) = from_sql("cross", sql, false);
        let stats = |b: &Book| {
            (
                b.tables[0].rows.len(),
                b.tables[1].rows.len(),
                b.tables[2].rows[0][1].clone(),
            )
        };
        assert_eq!(stats(&s.book), (3, 2, "76".into()));
        assert!(click(&mut s, &ctx, 0, "O'Brien"));
        wait_job(&mut s, &ctx);
        assert_eq!(stats(&s.book), (1, 2, "25".into()));
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let area = ui.max_rect();
                assert!(s.live_bar(ui, area).height() < area.height());
            });
        });
        assert!(click(&mut s, &ctx, 1, "B"));
        wait_job(&mut s, &ctx);
        assert_eq!(stats(&s.book), (1, 1, "15".into()));
        assert!(s.book.pages[s.page].filters.is_empty());
        s.undo(false);
        assert_eq!(stats(&s.book), (1, 2, "25".into()));
        assert!(click(&mut s, &ctx, 0, "O'Brien"));
        wait_job(&mut s, &ctx);
        assert_eq!(stats(&s.book), (3, 2, "76".into()));
        assert!(click(&mut s, &ctx, 0, ""));
        wait_job(&mut s, &ctx);
        assert_eq!(stats(&s.book), (1, 1, "11".into()));
        assert_eq!(s.book.tables[0].rows[0][3], "1");
        s.refresh_linked(&ctx, Some(1));
        wait_job(&mut s, &ctx);
        assert_eq!(stats(&s.book), (1, 1, "11".into()));
        let serialized = serde_json::to_string(&s.book).unwrap();
        assert!(!serialized.contains("UNION"));
        assert!(!serialized.contains("O'Brien"));
        let reopened: Book = serde_json::from_str(&serialized).unwrap();
        assert!(reopened.bindings.is_empty());
        assert_eq!(stats(&reopened), stats(&s.book));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn report_snapshot_and_ambiguous_blank_categories_do_not_query_the_database() {
        let sql="SELECT NULL AS Region, 10 AS Amount, 'A' AS Item UNION ALL SELECT '', 5, 'B' UNION ALL SELECT 'South',3,'C'";
        let (mut s, ctx, path) = from_sql("blank", sql, true);
        assert!(s.book.bindings.iter().all(Option::is_none));
        assert!(!click(&mut s, &ctx, 0, "South"));
        s.undo(false);
        s.direct.snapshot = false;
        s.pin_live().unwrap();
        assert!(click(&mut s, &ctx, 0, ""));
        assert!(s.dialog == Dialog::Error && s.hub.job.is_none());
        s.dialog = Dialog::None;
        s.book.pages[1].charts[0].agg = 2;
        assert!(!click(&mut s, &ctx, 0, "South"));
        assert!(s.hub.job.is_none());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn report_copies_stay_in_sync_and_failed_or_stale_work_never_commits() {
        let sql =
            "SELECT 'West' AS Region, 20 AS Amount, 'A' AS Item UNION ALL SELECT 'East', 6, 'B'";
        let (mut s, ctx, path) = from_sql("atomic", sql, false);
        s.book.add((*s.book.tables[0]).clone());
        s.book.bindings.push(s.book.bindings[0].clone());
        assert!(click(&mut s, &ctx, 0, "West"));
        s.mark();
        wait_job(&mut s, &ctx);
        assert_eq!(s.book.tables[2].rows[0][1], "26");
        assert!(click(&mut s, &ctx, 0, "West"));
        wait_job(&mut s, &ctx);
        assert_eq!(s.book.tables[2].rows[0][1], "20");
        assert_eq!(s.book.tables[3].rows, s.book.tables[0].rows);
        let before = serde_json::to_string(&s.book).unwrap();
        fs::remove_file(path).unwrap();
        assert!(click(&mut s, &ctx, 0, "West"));
        wait_job(&mut s, &ctx);
        assert_eq!(serde_json::to_string(&s.book).unwrap(), before);
        assert!(s.dialog == Dialog::Error);
    }
    #[test]
    fn report_pointer_filters_resets_and_disconnects_on_the_page() {
        let sql =
            "SELECT 'West' AS Region, 20 AS Amount, 'A' AS Item UNION ALL SELECT 'East', 6, 'B'";
        let (mut s, ctx, path) = from_sql("pointer", sql, false);
        ui::style(&ctx);
        let mut time = 0.;
        let mut frame = |s: &mut Studio, events| {
            time += 0.08;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.))),
                time: Some(time),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| s.draw(ctx))
        };
        let mut press = |s: &mut Studio, name: &str, x: f32| {
            for _ in 0..3 {
                frame(s, vec![]);
            }
            let output = frame(s, vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| {
                    if let Shape::Text(label) = &shape.shape {
                        if label.galley.text() == name {
                            let p = label.pos + label.galley.size() / 2.;
                            if shape.clip_rect.contains(p) {
                                return Some(p + vec2(x, 0.));
                            }
                        }
                    }
                    None
                })
                .unwrap_or_else(|| panic!("Missing {name}"));
            frame(s, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    s,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        press(&mut s, "West", 150.);
        wait_job(&mut s, &ctx);
        assert_eq!(s.book.tables[2].rows[0][1], "20");
        press(&mut s, tr("Zurücksetzen", "Reset"), 0.);
        wait_job(&mut s, &ctx);
        assert_eq!(s.book.tables[2].rows[0][1], "26");
        press(&mut s, tr("Trennen", "Disconnect"), 0.);
        assert!(s.book.bindings.iter().all(Option::is_none));
        press(&mut s, "West", 150.);
        assert!(s.hub.job.is_none());
        assert_eq!(s.book.pages[s.page].filters[0].term, "West");
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn dialects_quote_fields_and_reject_ambiguous_values() {
        let mut s = Session {
            base: Some(Source::Odbc(
                "DSN=sample".into(),
                "SELECT city, price FROM sales".into(),
            )),
            fields: vec!["city".into(), "price".into()],
            val: 1,
            agg: 1,
            ..Default::default()
        };
        for (n, test) in [
            (1, "TOP 5001 [city]"),
            (2, "\"city\""),
            (3, "\u{60}city\u{60}"),
        ] {
            s.dialect = n;
            let Source::Odbc(_, sql) = s.query().unwrap() else {
                panic!()
            };
            assert!(sql.contains(test) && sql.contains("GROUP BY"));
        }
        s.levels.push((0, Some("x\\y".into())));
        assert!(s.query().is_err());
        s.levels.clear();
        s.fields[0] = "price]".into();
        assert!(s.query().is_err());
    }
}
