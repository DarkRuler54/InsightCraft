//! The grid keeps original row indices even when page filters and search are active.
use crate::locale::tr;
use crate::query::Step;
use crate::*;
use std::{cmp::Ordering, collections::HashSet, sync::Weak};

const ROW_H: f32 = 27.0;
const HEADER_H: f32 = 34.0;

#[derive(Clone, Copy, PartialEq)]
enum Action {
    RenameTable,
    RenameColumn,
    AddColumn,
    DeleteColumn,
    AddRow,
    EditRow(usize),
    DeleteRow(usize),
    Sort(bool),
    Trim,
    Replace,
    Unique,
}

impl Action {
    fn title(self) -> &'static str {
        match self {
            Self::RenameTable => tr("Tabelle umbenennen", "Rename table"),
            Self::RenameColumn => tr("Spalte umbenennen", "Rename column"),
            Self::AddColumn => tr("Spalte hinzufügen", "Add column"),
            Self::DeleteColumn => tr("Spalte löschen", "Delete column"),
            Self::AddRow => tr("Zeile hinzufügen", "Add row"),
            Self::EditRow(_) => tr("Zeile bearbeiten", "Edit row"),
            Self::DeleteRow(_) => tr("Zeile löschen", "Delete row"),
            Self::Sort(true) => tr("Aufsteigend sortieren", "Sort ascending"),
            Self::Sort(false) => tr("Absteigend sortieren", "Sort descending"),
            Self::Trim => tr("Leerzeichen entfernen", "Trim whitespace"),
            Self::Replace => tr("Werte ersetzen", "Replace values"),
            Self::Unique => tr("Duplikate entfernen", "Remove duplicates"),
        }
    }
}

#[derive(Clone)]
struct Draft {
    op: Action,
    target: Weak<Table>,
    col: usize,
    values: Vec<String>,
    error: String,
    focus: bool,
}

impl Draft {
    fn new(op: Action, table: &Arc<Table>, col: usize) -> Self {
        let values = match op {
            Action::RenameTable => vec![table.name.clone()],
            Action::RenameColumn => vec![table.columns[col].clone()],
            Action::AddColumn => vec![table.unique(tr("Spalte", "Column")), String::new()],
            Action::AddRow => vec![String::new(); table.columns.len()],
            Action::EditRow(i) => table.rows[i].clone(),
            Action::Replace => vec![String::new(); 2],
            _ => Vec::new(),
        };
        Self {
            op,
            target: Arc::downgrade(table),
            col,
            values,
            error: String::new(),
            focus: true,
        }
    }

    fn show(
        &mut self,
        ctx: &Context,
        table: &Table,
        calculated: &[(String, String)],
    ) -> (bool, bool) {
        let mut open = true;
        let mut save = false;
        let mut cancel = false;
        let screen = ctx.screen_rect();
        Window::new(self.op.title()).id(Id::new("table_entry")).collapsible(false).resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO).open(&mut open)
            .show(ctx, |ui| {
                ui.set_width((screen.width() - 70.0).clamp(195.0, 396.0));
                let mut submit_enter = false;
                let mut edit = |ui:&mut Ui, index:usize, title:&str, first:bool, multi:bool| {
                    ui.add(Label::new(RichText::new(title).color(muted())).truncate()).on_hover_text(title);
                    let value = &mut self.values[index];
                    let field = if multi { TextEdit::multiline(value).desired_rows(2) } else { TextEdit::singleline(value) };
                    let response = ui.add(field.desired_width(f32::INFINITY).id_salt(("value", index)));
                    if self.focus && first { response.request_focus(); }
                    if !multi && response.lost_focus() && ui.input(|i|i.key_pressed(Key::Enter)) {submit_enter = true;}
                };
                let col = &table.columns[self.col];
                match self.op {
                    Action::RenameTable => edit(ui,0,tr("Name der Tabelle","Table name"),true,false),
                    Action::RenameColumn => edit(ui,0,tr("Name der Spalte","Column name"),true,false),
                    Action::AddColumn => {
                        edit(ui,0,tr("Name der Spalte","Column name"),true,false);
                        edit(ui,1,tr("Wert für bestehende Zeilen (optional)","Initial value for existing rows (optional)"),false,false);
                    }
                    Action::DeleteColumn => {
                        ui.add(Label::new(RichText::new(col).strong()).truncate());
                        ui.label(tr("Die Spalte wird aus allen Zeilen gelöscht. Zugehörige Filter, Lesezeichen und Beziehungen entfallen. Prüfen Sie danach betroffene Diagramme und Kennzahlen auf fehlende Felder.","This removes the column from all rows and deletes its filters, bookmarks and relationships. Check affected charts and measures for missing fields."));
                    }
                    Action::AddRow | Action::EditRow(_) => {
                        ui.small(tr("Manuelle Zeilenänderungen gelten für diese Tabelle. Bei einer Aktualisierung werden sie durch neue Quelldaten ersetzt.","Manual row edits apply to the current data. Refreshing the source will replace these edits."));
                        ScrollArea::vertical().id_salt("fields").max_height((screen.height()-245.0).clamp(80.0,390.0)).show(ui,|ui|{
                            for (i, title) in table.columns.iter().enumerate() {
                                let start = if self.op == Action::AddRow {0} else {self.col};
                                if let Some((_,expr))=calculated.iter().find(|(n,_)| n==title) {
                                    ui.label(RichText::new(if crate::locale::english() { format!("{title} · calculated") } else { format!("{title} · berechnet") }).color(accent()));
                                    ui.small(if crate::locale::english() { format!("This value will be recalculated on apply · {expr}") } else { format!("Wird beim Übernehmen neu berechnet · {expr}") });
                                } else {
                                    edit(ui,i,title,start==i,true);
                                }
                                if self.focus && start==i && i>0 {ui.scroll_to_cursor(Some(Align::Center));}
                            }
                        });
                    }
                    Action::DeleteRow(i) => {ui.label(if crate::locale::english() { format!("Delete row {} from the table?",i+1) } else { format!("Zeile {} aus der Tabelle löschen?",i+1) });}
                    Action::Trim => {
                        ui.label(tr("Leerzeichen, Tabulatoren und Zeilenumbrüche am Anfang und Ende jedes Werts entfernen?","Trim spaces, tabs and line breaks at the start and end of each value?"));
                        ui.add(Label::new(RichText::new(col).strong()).truncate());
                    }
                    Action::Replace => {
                        ui.add(Label::new(RichText::new(col).strong()).truncate());
                        edit(ui,0,tr("Suchen nach","Find"),true,false);
                        edit(ui,1,tr("Ersetzen durch","Replace with"),false,false);
                        ui.small(tr("Groß- und Kleinschreibung wird berücksichtigt. Ein leeres Ersatzfeld löscht die Fundstellen.","Case sensitive. Leave the replacement blank to delete matches."));
                    }
                    Action::Unique => {ui.label(tr("Identische Zeilen entfernen? Die erste Zeile jeder Gruppe bleibt erhalten. Der Vergleich berücksichtigt alle Spalten.","Remove duplicate rows? The first row in each group will remain. All columns are compared."));}
                    Action::Sort(_) => {}
                }
                if matches!(self.op,Action::Unique|Action::Replace|Action::Trim|Action::DeleteColumn) {
                    ui.colored_label(accent(),if crate::locale::english() { format!("Applies to all {} rows, including hidden rows.",table.rows.len()) } else { format!("Gilt für alle {} Zeilen, auch ausgeblendete.",table.rows.len()) });
                }
                if !self.error.is_empty() {ui.colored_label(crate::ui::error_text(), &self.error);}
                ui.separator();
                ui.horizontal(|ui|{
                    let title=match self.op{Action::DeleteRow(_)|Action::DeleteColumn=>tr("Löschen","Delete"),Action::AddRow|Action::AddColumn=>tr("Hinzufügen","Add"),_=>tr("Übernehmen","Apply")};
                    save=primary(ui,title)||submit_enter;
                    cancel=ui.button(tr("Abbrechen","Cancel")).clicked();
                });
            });
        self.focus = false;
        (
            open && !cancel && !ctx.input(|i| i.key_pressed(Key::Escape)),
            save,
        )
    }
}

// Keep blanks at the end in both directions. Separate number and text buckets
// so comparisons stay transitive even in a mixed column.
pub(super) fn permutation(t: &Table, col: usize, asc: bool) -> Vec<usize> {
    let mut keys: Vec<_> = t
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let text = row[col].trim();
            let value = ordered_number(text);
            (
                i,
                value,
                if value.is_some() {
                    String::new()
                } else {
                    text.to_lowercase()
                },
            )
        })
        .collect();
    keys.sort_by(|(_, x, a), (_, y, b)| {
        let empty = (x.is_none() && a.is_empty()).cmp(&(y.is_none() && b.is_empty()));
        if empty != Ordering::Equal {
            return empty;
        }
        let ord = match (x, y) {
            (Some(x), Some(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            _ => a.cmp(b),
        };
        if asc {
            ord
        } else {
            ord.reverse()
        }
    });
    keys.into_iter().map(|(i, _, _)| i).collect()
}

pub(super) fn unique_rows(t: &Table) -> Vec<bool> {
    let mut seen = HashSet::new();
    t.rows.iter().map(|row| seen.insert(row)).collect()
}

fn matches_search(table: &Table, mask: &[bool], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() && mask.is_empty() {
        return (0..table.rows.len()).collect();
    }
    table
        .rows
        .iter()
        .enumerate()
        .filter(|(i, row)| {
            mask.get(*i).copied().unwrap_or(true)
                && (query.is_empty() || row.iter().any(|cell| cell.to_lowercase().contains(&query)))
        })
        .map(|(i, _)| i)
        .collect()
}

#[derive(Clone)]
struct Visible {
    key: Id,
    tables: Vec<Weak<Table>>,
    rows: Arc<Vec<usize>>,
    numeric: Arc<Vec<bool>>,
    blanks: usize,
    filtered: bool,
}

impl Visible {
    fn get(studio: &Studio, ui: &Ui) -> Self {
        let p = &studio.book.pages[studio.page];
        let criteria: Vec<_> = p
            .filters
            .iter()
            .map(|f| (f.table, f.col, f.op, &f.term))
            .collect();
        let links: Vec<_> = studio
            .book
            .links
            .iter()
            .map(|l| (l.from, l.key, l.to, l.foreign, l.inactive, l.both, l.many))
            .collect();
        let key = Id::new((
            studio.tab,
            studio.col,
            studio.page,
            &studio.search_data,
            criteria,
            links,
        ));
        let cache = ui.id().with("visible_rows");
        let tables = &studio.book.tables;
        if let Some(old) = ui.data(|d| d.get_temp::<Self>(cache)) {
            if old.key == key
                && old.tables.len() == tables.len()
                && old
                    .tables
                    .iter()
                    .zip(tables)
                    .all(|(w, t)| w.ptr_eq(&Arc::downgrade(t)))
            {
                return old;
            }
        }
        let t = &tables[studio.tab];
        let mask = if p.filters.is_empty() {
            vec![]
        } else {
            studio.book.masks(studio.page).swap_remove(studio.tab)
        };
        let rows = matches_search(t, &mask, &studio.search_data);
        let blanks = rows
            .iter()
            .filter(|&&i| t.rows[i][studio.col].trim().is_empty())
            .count();
        let result = Self {
            key,
            tables: tables.iter().map(Arc::downgrade).collect(),
            rows: Arc::new(rows),
            numeric: Arc::new((0..t.columns.len()).map(|i| t.numeric(i)).collect()),
            blanks,
            filtered: mask.iter().any(|&v| !v),
        };
        ui.data_mut(|d| d.insert_temp(cache, result.clone()));
        result
    }
}

impl Studio {
    fn update_table(&mut self, action: Action, values: &[String]) -> Result<(), String> {
        let (tab, col) = (self.tab, self.col);
        let t = &self.book.tables[tab];
        let input = values.first().map_or("", |s| s.trim());
        let field = t.columns[col].clone();
        if query::derived(&self.book, tab)
            && matches!(
                action,
                Action::AddRow | Action::EditRow(_) | Action::DeleteRow(_)
            )
        {
            return Err(tr(
                "Bitte die Eingabetabelle bearbeiten oder unter Abfrageschritte die Abfrage lösen.",
                "Edit the source table or detach the query under Query steps.",
            )
            .into());
        }
        match action {
            Action::RenameTable => {
                if input == t.name {
                    return Ok(());
                }
                if input.is_empty()
                    || self.book.tables.iter().enumerate().any(|(i, other)| {
                        i != tab && other.name.to_lowercase() == input.to_lowercase()
                    })
                {
                    return Err(tr(
                        "Bitte einen eindeutigen Tabellennamen angeben.",
                        "Enter a unique table name.",
                    )
                    .into());
                }
                if input == "CurrentTable" && query::can_delete(&self.book, tab).is_err() {
                    return Err(tr(
                        "CurrentTable ist in M als Eingabe reserviert. Anderen Namen wählen.",
                        "CurrentTable is reserved for M input. Choose another name.",
                    )
                    .into());
                }
                let mut next = self.book.clone();
                next.rename_measure_table(tab, &t.name, input);
                query::rename_table(&mut next, &t.name, input);
                Arc::make_mut(&mut next.tables[tab]).name = input.into();
                next.validate_measures()?;
                next.validate_inline_change(&self.book, None)?;
                self.mark();
                self.book = next;
            }
            Action::RenameColumn => {
                if field == input {
                    return Ok(());
                }
                return query::append(
                    self,
                    Step::Rename {
                        field,
                        name: input.into(),
                    },
                );
            }
            Action::AddColumn => {
                query::append(
                    self,
                    Step::Add {
                        name: input.into(),
                        value: values[1].clone(),
                    },
                )?;
                self.col = self.book.tables[tab].columns.len() - 1;
                return Ok(());
            }
            Action::DeleteColumn => return query::append(self, Step::Drop { field }),
            Action::Sort(ascending) => return query::append(self, Step::Sort { field, ascending }),
            Action::Trim => return query::append(self, Step::Trim { field }),
            Action::Unique => return query::append(self, Step::Unique),
            Action::Replace => {
                return query::append(
                    self,
                    Step::Replace {
                        field,
                        from: values[0].clone(),
                        to: values[1].clone(),
                    },
                )
            }
            Action::AddRow | Action::EditRow(_) => {
                let row = query::edited_row(&self.book, tab, values)?;
                let mut next = self.book.clone();
                if let Action::EditRow(i) = action {
                    if t.rows.get(i) == Some(&row) {
                        return Ok(());
                    }
                    Arc::make_mut(&mut next.tables[tab]).rows[i] = row;
                } else {
                    if t.rows.len() >= crate::import::MAX_ROWS
                        || t.columns.len().saturating_mul(t.rows.len() + 1)
                            > crate::import::MAX_CELLS
                    {
                        return Err(tr(
                            "Die Tabelle enthält bereits die maximale Zeilenzahl.",
                            "The table already contains the maximum number of rows.",
                        )
                        .into());
                    }
                    let t = Arc::make_mut(&mut next.tables[tab]);
                    t.rows.push(row);
                }
                query::manual_change(&mut next, tab);
                query::cascade(&mut next, &[tab])?;
                self.mark();
                self.book = next;
                if matches!(action, Action::AddRow) {
                    self.row = Some(self.book.tables[tab].rows.len() - 1);
                    self.search_data.clear();
                }
            }
            Action::DeleteRow(i) => {
                let mut next = self.book.clone();
                Arc::make_mut(&mut next.tables[tab]).rows.remove(i);
                query::manual_change(&mut next, tab);
                query::cascade(&mut next, &[tab])?;
                self.mark();
                self.book = next;
                self.row = None;
            }
        }
        self.status = tr("Änderungen übernommen", "Changes applied").into();
        Ok(())
    }
}

fn grid_text(
    p: &Painter,
    r: Rect,
    s: &str,
    right: bool,
    strong: bool,
    color: Color32,
    size: f32,
) -> bool {
    let family = if strong {
        FontFamily::Name("sb".into())
    } else {
        FontFamily::Proportional
    };
    let mut text = String::new();
    for ch in s.chars().take(200) {
        text.push(if ch.is_control() { ' ' } else { ch });
    }
    let mut job =
        eframe::egui::text::LayoutJob::simple_singleline(text, FontId::new(size, family), color);
    job.wrap.max_width = r.width().max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let g = p.layout_job(job);
    let clipped = g.elided || s.len() > 200;
    let x = if right {
        r.right() - g.size().x
    } else {
        r.left()
    };
    p.galley(pos2(x, r.center().y - g.size().y * 0.5), g, color);
    clipped
}

fn action_button(ui: &mut Ui, label: &str, ch: char, enabled: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 27.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    if enabled && response.hovered() {
        p.rect_filled(r, 4, tint());
    }
    let fg = if enabled {
        ink()
    } else {
        Color32::from_gray(156)
    };
    glyph(
        p,
        r.left_center() + vec2(13., 0.),
        ch,
        14.,
        if enabled { accent() } else { fg },
    );
    grid_text(
        p,
        rect(r.left() + 29., r.top(), r.width() - 31., r.height()),
        label,
        false,
        false,
        fg,
        13.,
    );
    enabled && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl Studio {
    fn grid_view(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        v: &Visible,
        action: &mut Option<Action>,
        jump: bool,
    ) {
        let t = &self.book.tables[self.tab];
        let gutter = if t.rows.len() >= 1_000_000 {
            80.
        } else if t.rows.len() > 99999 {
            68.
        } else {
            51.
        };
        let w = ((r.width() - gutter - 12.) / t.columns.len() as f32).clamp(145., 218.);
        let data = rect(
            r.left() + gutter,
            r.top() + HEADER_H,
            r.width() - gutter,
            r.height() - HEADER_H,
        );
        let header = rect(data.left(), r.top(), data.width(), HEADER_H);
        let side = rect(r.left(), data.top(), gutter, data.height());
        let corner = rect(r.left(), r.top(), gutter, HEADER_H);
        fill(ui.painter(), r, paper());
        fill(ui.painter(), header, surface_color());
        fill(ui.painter(), side, surface_color());
        fill(ui.painter(), corner, surface_color());
        border(ui.painter(), corner, 0, edge_color());
        txt(
            ui.painter(),
            corner.center(),
            Align2::CENTER_CENTER,
            "#",
            12.,
            muted(),
        );
        let h = child(ui, header, "headers");
        let s = child(ui, side, "row_numbers");
        let mut b = child(ui, data, "grid_rows");
        b.spacing_mut().item_spacing = Vec2::ZERO;
        let mut scroll = ScrollArea::both()
            .id_salt(("grid", self.tab))
            .auto_shrink([false, false]);
        if jump {
            scroll = scroll.horizontal_scroll_offset(
                (self.col as f32 * w - data.width() * 0.5 + 0.5 * w).max(0.),
            );
            if let Some(i) = self.row.and_then(|row| v.rows.binary_search(&row).ok()) {
                scroll =
                    scroll.vertical_scroll_offset((i as f32 * ROW_H - data.height() * 0.5).max(0.));
            }
        }
        scroll.show_viewport(&mut b, |ui, viewport| {
            let origin = ui.max_rect().min;
            ui.set_min_size(vec2(
                w * t.columns.len() as f32,
                ROW_H * v.rows.len() as f32,
            ));
            let c0 = (viewport.left() / w).floor().max(0.) as usize;
            let c1 = ((viewport.right() / w).ceil() as usize).min(t.columns.len());
            for col in c0..c1 {
                let cell = rect(origin.x + w * col as f32, r.top(), w, HEADER_H);
                let res = zone(&h, cell, ("header", col));
                let selected = col == self.col;
                let fg = if selected { paper() } else { ink() };
                let p = h.painter();
                fill(
                    p,
                    cell,
                    if selected {
                        accent()
                    } else if res.hovered() {
                        tint()
                    } else {
                        surface_color()
                    },
                );
                line(p, cell.right_top(), cell.right_bottom(), edge_color());
                line(p, cell.left_bottom(), cell.right_bottom(), edge_color());
                txt(
                    p,
                    cell.left_center() + vec2(18., 0.),
                    Align2::CENTER_CENTER,
                    if v.numeric[col] { "123" } else { "ABC" },
                    10.,
                    if selected { paper() } else { accent() },
                );
                let label = rect(
                    cell.left() + 37.,
                    cell.top(),
                    cell.width() - 44.,
                    cell.height(),
                );
                grid_text(p, label, &t.columns[col], false, true, fg, 13.);
                if res.clicked() {
                    self.col = col;
                    self.row = None;
                }
                if res.double_clicked() {
                    self.col = col;
                    *action = Some(Action::RenameColumn);
                }
                res.on_hover_text(if crate::locale::english() {
                    format!(
                        "{}\nDouble-click to rename",
                        t.columns[col].chars().take(240).collect::<String>()
                    )
                } else {
                    format!(
                        "{}\nDoppelklick zum Umbenennen",
                        t.columns[col].chars().take(240).collect::<String>()
                    )
                });
            }
            let start = (viewport.top() / ROW_H).floor().max(0.) as usize;
            let end = ((viewport.bottom() / ROW_H).ceil() as usize).min(v.rows.len());
            for display in start..end {
                let row = v.rows[display];
                // Subtract the scroll offset before rounding. At millions of
                // rows the spacing of f32 coordinates exceeds a pixel.
                let y = (f64::from(origin.y) + f64::from(ROW_H) * display as f64) as f32;
                let row_active = self.row == Some(row);
                let num = rect(r.left(), y, gutter, ROW_H);
                let rr = zone(&s, num, ("row", row));
                if rr.clicked() {
                    self.row = Some(row);
                }
                if rr.double_clicked() {
                    *action = Some(Action::EditRow(row));
                }
                if rr.hovered() || row_active {
                    fill(s.painter(), num, tint());
                }
                txt(
                    s.painter(),
                    num.right_center() - vec2(9., 0.),
                    Align2::RIGHT_CENTER,
                    row + 1,
                    12.,
                    if row_active { accent() } else { muted() },
                );
                line(
                    s.painter(),
                    num.left_bottom(),
                    num.right_bottom(),
                    edge_color(),
                );
                line(
                    s.painter(),
                    num.right_top(),
                    num.right_bottom(),
                    edge_color(),
                );
                for col in c0..c1 {
                    let cell = rect(origin.x + w * col as f32, y, w, ROW_H);
                    let res = zone(ui, cell, ("data", row, col));
                    let p = ui.painter();
                    let on = col == self.col;
                    let bg = if row_active || res.hovered() {
                        tint()
                    } else if on {
                        crate::ui::selected_column()
                    } else if display % 2 == 1 {
                        if crate::locale::dark() {
                            Color32::from_rgb(35, 44, 53)
                        } else {
                            Color32::from_gray(251)
                        }
                    } else {
                        paper()
                    };
                    fill(p, cell, bg);
                    line(p, cell.right_top(), cell.right_bottom(), edge_color());
                    line(p, cell.left_bottom(), cell.right_bottom(), edge_color());
                    if on && row_active {
                        border(p, cell, 0, accent());
                    }
                    let value = &t.rows[row][col];
                    let clipped = grid_text(
                        p,
                        cell.shrink2(vec2(9., 0.)),
                        value,
                        v.numeric[col],
                        false,
                        ink(),
                        13.,
                    );
                    if res.clicked() {
                        self.row = Some(row);
                        self.col = col;
                        self.cell = value.clone();
                    }
                    if res.double_clicked() {
                        self.row = Some(row);
                        self.col = col;
                        *action = Some(Action::EditRow(row));
                    }
                    if clipped || value.contains('\n') {
                        res.on_hover_text(value.chars().take(600).collect::<String>());
                    }
                }
            }
        });
        if v.rows.is_empty() {
            let title = if t.rows.is_empty() {
                tr("Die Tabelle ist leer.", "The table is empty.")
            } else {
                tr("Keine passenden Zeilen.", "No matching rows.")
            };
            txt(
                &ui.painter_at(data),
                data.center(),
                Align2::CENTER_CENTER,
                title,
                14.,
                muted(),
            );
        }
    }

    fn tools_panel(&mut self, ui: &mut Ui, r: Rect, v: &Visible, action: &mut Option<Action>) {
        fill(ui.painter(), r, paper());
        line(ui.painter(), r.left_top(), r.left_bottom(), edge_color());
        let t = &self.book.tables[self.tab];
        let mut u = child(ui, r.shrink2(vec2(10., 10.)), "table_tools");
        u.spacing_mut().item_spacing.y = 3.;
        ScrollArea::vertical().id_salt("table_inspector").auto_shrink([false,false]).show(&mut u,|ui|{
            let heading=|ui:&mut Ui,name:&str|{
                ui.add_space(3.);
                ui.label(RichText::new(name).font(FontId::new(15.,FontFamily::Name("sb".into()))).color(ink()));
            };
            if action_button(ui,tr("Abfrageschritte","Query steps"),'\u{e8fd}',true){ self.view=8; }
            ui.separator();
            heading(ui,tr("Spalte","Column"));
            ui.add(Label::new(RichText::new(&t.columns[self.col]).color(accent())).truncate())
                .on_hover_text(&t.columns[self.col]);
            let ty=if v.numeric[self.col]{tr("Zahl","Number")}else{"Text"};
            ui.add(Label::new(RichText::new(if crate::locale::english() { format!("{ty}  ·  {} empty cells",v.blanks) } else { format!("{ty}  ·  {} leere Zellen",v.blanks) }).size(12.).color(muted())).truncate())
                .on_hover_text(tr("Typvorschau aus den ersten 100 Zeilen. Leere Zellen werden in den sichtbaren Zeilen gezählt.","Types are estimated from the first 100 rows. Empty cells are counted in visible rows."));
            ui.add_space(3.);
            if action_button(ui,tr("Aufsteigend sortieren","Sort ascending"),'\u{e74a}',t.rows.len()>1){*action=Some(Action::Sort(true));}
            if action_button(ui,tr("Absteigend sortieren","Sort descending"),'\u{e74b}',t.rows.len()>1){*action=Some(Action::Sort(false));}
            if action_button(ui,tr("Werte ersetzen","Replace values"),'\u{e8ab}',!t.rows.is_empty()){*action=Some(Action::Replace);}
            if action_button(ui,tr("Leerzeichen entfernen","Trim whitespace"),'\u{e75c}',!t.rows.is_empty()){*action=Some(Action::Trim);}
            if action_button(ui,tr("Umbenennen","Rename"),'\u{e70f}',true){*action=Some(Action::RenameColumn);}
            if action_button(ui,tr("Spalte löschen","Delete column"),'\u{e74d}',t.columns.len()>1){*action=Some(Action::DeleteColumn);}
            ui.separator();
            heading(ui,&self.row.map_or_else(||tr("Zeilen","Rows").into(),|x|if crate::locale::english() { format!("Row {}",x+1) } else { format!("Zeile {}",x+1) }));
            if action_button(ui,tr("Zeile hinzufügen","Add row"),'\u{e710}',true){*action=Some(Action::AddRow);}
            if action_button(ui,tr("Zeile bearbeiten","Edit row"),'\u{e70f}',self.row.is_some()){*action=self.row.map(Action::EditRow);}
            if action_button(ui,tr("Zeile löschen","Delete row"),'\u{e74d}',self.row.is_some()){*action=self.row.map(Action::DeleteRow);}
            if action_button(ui,tr("Duplikate entfernen","Remove duplicates"),'\u{e8c8}',t.rows.len()>1){*action=Some(Action::Unique);}
            ui.separator();
            heading(ui,tr("Tabelle","Table"));
            if action_button(ui,tr("Spalte hinzufügen","Add column"),'\u{e710}',true){*action=Some(Action::AddColumn);}
            if action_button(ui,tr("Spalte berechnen","Calculate column"),'\u{e8ef}',true){self.view=6;}
            if action_button(ui,tr("Tabelle umbenennen","Rename table"),'\u{e70f}',true){*action=Some(Action::RenameTable);}
            if action_button(ui,tr("Tabelle löschen","Delete table"),'\u{e74d}',true){self.dialog=Dialog::DeleteTable;}
            ui.add_space(6.);
            ui.small(tr("Schritte gelten für die gesamte Tabelle und werden beim Aktualisieren wiederholt. Zeileneingaben gelten nur für den aktuellen Stand.","Steps apply to all rows and run again on refresh. Manual row edits apply only to the current data."));
        });
    }

    pub fn dataview(&mut self, ui: &mut Ui, r: Rect) {
        fill(ui.painter(), r, paper());
        if self.book.tables.is_empty() {
            let center = r.center();
            sheet(ui.painter(), center - vec2(0., 61.), 61., 0);
            bold(
                ui.painter(),
                center - vec2(0., 7.),
                Align2::CENTER_CENTER,
                tr("Noch keine Tabellen", "No tables yet"),
                22.,
                ink(),
            );
            txt(
                ui.painter(),
                center + vec2(0., 23.),
                Align2::CENTER_CENTER,
                tr(
                    "Importieren Sie eine Datei oder geben Sie Daten ein.",
                    "Import a file or enter data.",
                ),
                14.,
                muted(),
            );
            let mut u = child(
                ui,
                Rect::from_center_size(center + vec2(0., 67.), vec2(278., 36.)),
                "grid_start",
            );
            u.horizontal(|ui| {
                if primary(ui, tr("Daten abrufen", "Get data")) {
                    self.dialog = Dialog::Sources;
                }
                if ui.button(tr("Daten eingeben", "Enter data")).clicked() {
                    self.dialog = Dialog::Paste;
                }
            });
            return;
        }
        self.tab = self.tab.min(self.book.tables.len() - 1);
        self.col = self.col.min(self.book.tables[self.tab].columns.len() - 1);
        let mut action = None;
        let draft_id = ui.id().with("table_draft");
        let mut draft = ui.data(|d| d.get_temp::<Draft>(draft_id));
        if draft.as_ref().is_some_and(|d| {
            !d.target
                .ptr_eq(&Arc::downgrade(&self.book.tables[self.tab]))
                || d.col != self.col
        }) {
            draft = None;
        }
        let mut panel = child(ui, r, "dataview");
        if draft.is_some() {
            panel.disable();
        }
        let ui = &mut panel;
        let narrow = r.width() < 765.;
        let h = if narrow { 85. } else { 47. };
        let right = r.right() - 11.;
        let x = r.left() + 12.;
        let y = r.top() + 9.;
        let pick_w = (r.width() - if narrow { 192. } else { 559. }).clamp(110., 278.);
        let mut picker = child(ui, rect(x, y, pick_w, 31.), "pick_table");
        let names: Vec<&str> = self.book.tables.iter().map(|t| t.name.as_str()).collect();
        let changed = combo(&mut picker, "table_index", &names, &mut self.tab);
        if changed {
            self.col = 0;
            self.row = None;
            self.cell.clear();
            self.search_data.clear();
        }
        if ib(
            ui,
            rect(x + pick_w + 3., y, 28., 28.),
            '\u{e70f}',
            tr("Tabelle umbenennen", "Rename table"),
        ) {
            action = Some(Action::RenameTable);
        }
        if ib(
            ui,
            rect(x + pick_w + 33., y, 28., 28.),
            '\u{e74d}',
            tr("Tabelle löschen", "Delete table"),
        ) {
            self.dialog = Dialog::DeleteTable;
        }
        let mut report = child(ui, rect(right - 110., y, 110., 30.), "return_report");
        if primary(&mut report, tr("Zum Bericht", "Back to report")) {
            self.search_data.clear();
            self.view = 2;
        }
        let sy = if narrow { y + 38. } else { y };
        let end = if narrow { right } else { right - 119. };
        let mut export = child(ui, rect(end - 130., sy, 130., 30.), "csv_save");
        if export
            .button(tr("CSV exportieren", "Export CSV"))
            .on_hover_text(tr("Sichtbare Zeilen exportieren", "Export visible rows"))
            .clicked()
        {
            self.export_csv();
        }
        let search_x = if narrow {
            x
        } else {
            (end - 435.).max(x + pick_w + 72.)
        };
        let search = rect(search_x, sy, end - search_x - 165., 29.);
        let response = ui.put(
            search,
            TextEdit::singleline(&mut self.search_data)
                .hint_text(tr("Zeilen durchsuchen", "Search rows"))
                .desired_width(search.width()),
        );
        let clear = !self.search_data.is_empty()
            && ib(
                ui,
                rect(search.right() + 2., sy, 25., 27.),
                '\u{e711}',
                tr("Suche leeren", "Clear search"),
            );
        if clear {
            self.search_data.clear();
        }
        line(
            ui.painter(),
            pos2(r.left(), r.top() + h - 1.),
            pos2(r.right(), r.top() + h - 1.),
            edge_color(),
        );
        let v = Visible::get(self, ui);
        if self.row.is_some_and(|i| v.rows.binary_search(&i).is_err()) {
            self.row = None;
        }
        let tool_w = (r.width() * 0.225).clamp(197., 251.);
        let pane = rect(r.right() - tool_w, r.top() + h, tool_w, r.height() - h);
        let body = rect(
            r.left(),
            r.top() + h,
            r.width() - tool_w,
            r.height() - h - 30.,
        );
        let foot = rect(body.left(), body.bottom(), body.width(), 30.);
        fill(ui.painter(), foot, surface_color());
        line(
            ui.painter(),
            foot.left_top(),
            foot.right_top(),
            edge_color(),
        );
        let table = &self.book.tables[self.tab];
        let count = if crate::locale::english() {
            format!(
                "{} of {} rows    ·    {} columns{}",
                v.rows.len(),
                table.rows.len(),
                table.columns.len(),
                if v.filtered {
                    tr("    ·    Seitenfilter aktiv", "    ·    Page filter active")
                } else {
                    ""
                }
            )
        } else {
            format!(
                "{} von {} Zeilen    ·    {} Spalten{}",
                v.rows.len(),
                table.rows.len(),
                table.columns.len(),
                if v.filtered {
                    tr("    ·    Seitenfilter aktiv", "    ·    Page filter active")
                } else {
                    ""
                }
            )
        };
        grid_text(
            ui.painter(),
            foot.shrink2(vec2(11., 0.)),
            &count,
            false,
            false,
            muted(),
            12.,
        );
        if foot.width() > 610. {
            txt(
                ui.painter(),
                foot.right_center() - vec2(12., 0.),
                Align2::RIGHT_CENTER,
                tr("Doppelklick zum Bearbeiten", "Double-click to edit"),
                12.,
                muted(),
            );
        }
        let jump_id = ui.id().with("jump_to_cell");
        let jump = ui.data(|d| d.get_temp::<bool>(jump_id)).unwrap_or(false);
        ui.data_mut(|d| d.remove::<bool>(jump_id));
        self.grid_view(
            ui,
            body,
            &v,
            &mut action,
            jump || changed || response.changed() || clear,
        );
        self.tools_panel(ui, pane, &v, &mut action);
        if let Some(op) = action {
            if matches!(op, Action::Sort(_)) {
                if let Err(e) = self.update_table(op, &[]) {
                    self.message(&e);
                }
            } else {
                draft = Some(Draft::new(op, &self.book.tables[self.tab], self.col));
            }
        }
        if self.dialog != Dialog::None {
            return;
        }
        if let Some(mut item) = draft {
            let calculated = query::calculated(&self.book, self.tab);
            let (mut open, save) = item.show(ui.ctx(), &self.book.tables[self.tab], &calculated);
            if open && save {
                match self.update_table(item.op, &item.values) {
                    Ok(()) => {
                        if matches!(item.op, Action::AddColumn | Action::AddRow) {
                            ui.data_mut(|d| d.insert_temp(jump_id, true));
                        }
                        open = false;
                    }
                    Err(e) => item.error = e,
                }
            }
            if open {
                ui.data_mut(|d| d.insert_temp(draft_id, item));
                return;
            }
        }
        ui.data_mut(|d| d.remove::<Draft>(draft_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing_source_rebuilds_local_result_and_undo_restores_both() {
        let mut s = Studio::new(None);
        for (name, data) in [
            ("Orders", "Item;Qty\nA;1"),
            ("Archive", "Item;Qty\nB;2"),
            ("All", "Item;Qty\nA;1\nB;2"),
        ] {
            s.book.add(import::parse(name, data).unwrap());
        }
        s.book.queries=vec![Default::default(),Default::default(),serde_json::from_value(serde_json::json!({
            "input":"Orders","columns":["Item","Qty"],"steps":[{"Transform":{"Relate":{"Append":{"table":"Archive"}}}}]
        })).unwrap()];
        s.book.validate().unwrap();
        s.update_table(Action::EditRow(0), &["A".into(), "9".into()])
            .unwrap();
        assert_eq!(s.book.tables[2].rows, vec![["A", "9"], ["B", "2"]]);
        s.undo(false);
        assert_eq!(s.book.tables[2].rows, vec![["A", "1"], ["B", "2"]]);
        s.tab = 1;
        s.update_table(Action::RenameTable, &["Prev".into()])
            .unwrap();
        s.update_table(Action::DeleteRow(0), &[]).unwrap();
        assert_eq!(s.book.tables[2].rows, vec![["A", "1"]]);
        s.tab = 2;
        assert!(s
            .update_table(Action::AddRow, &["X".into(), "9".into()])
            .is_err());
        s.book.validate().unwrap();
    }
    #[test]
    fn row_editor_updates_calculated_cells_and_rejects_invalid_edits_atomically() {
        let mut s = Studio::new(None);
        s.book
            .add(import::parse("Absatz", "Menge;Preis\n2;10").unwrap());
        query::append(
            &mut s,
            Step::Calculate {
                name: "Umsatz".into(),
                expr: "[Menge]*[Preis]".into(),
            },
        )
        .unwrap();
        let rows_before = s.book.tables[0].rows.clone();
        let count = s.history.len();
        assert!(s
            .update_table(Action::EditRow(0), &["x", "10", "20"].map(str::to_owned))
            .is_err());
        assert_eq!(s.history.len(), count);
        assert_eq!(s.book.tables[0].rows, rows_before);
        s.update_table(Action::EditRow(0), &["3", "10", "20"].map(str::to_owned))
            .unwrap();
        assert_eq!(s.book.tables[0].rows[0][2], "30");
        s.update_table(Action::AddRow, &["4", "10", ""].map(str::to_owned))
            .unwrap();
        assert_eq!(s.book.tables[0].rows[1][2], "40");
        s.undo(false);
        s.undo(false);
        assert_eq!(s.book.tables[0].rows, rows_before);
        s.undo(true);
        assert_eq!(s.book.tables[0].rows[0][2], "30");
        s.book.validate().unwrap();
    }

    #[test]
    fn edits_validate_and_each_mutation_can_be_undone() {
        let mut studio = Studio::default();
        studio.book.add(data());
        assert!(studio
            .update_table(Action::RenameColumn, &["b".into()])
            .is_err());
        assert!(studio
            .update_table(Action::Replace, &["".into(), "X".into()])
            .is_err());
        assert!(studio.history.is_empty());
        let actions = [
            (Action::RenameTable, vec!["Quelle".into()]),
            (Action::RenameColumn, vec!["Ort".into()]),
            (Action::EditRow(0), vec!["  Neu  ".into(), "2".into()]),
            (Action::Trim, vec![]),
            (Action::Replace, vec!["Neu".into(), "Ulm".into()]),
            (Action::Unique, vec![]),
            (Action::Sort(true), vec![]),
            (Action::AddRow, vec!["Bonn".into(), "5".into()]),
            (Action::DeleteRow(1), vec![]),
            (Action::AddColumn, vec!["Ortsteil".into(), "1".into()]),
            (Action::DeleteColumn, vec![]),
        ];
        let mut before = Vec::new();
        for (op, values) in actions {
            before.push(studio.book.tables[0].clone());
            studio.update_table(op, &values).unwrap();
            studio.book.validate().unwrap();
            assert_ne!(before.last().unwrap(), &studio.book.tables[0]);
            assert_eq!(studio.history.len(), before.len());
        }
        for expected in before.into_iter().rev() {
            studio.undo(false);
            assert_eq!(studio.book.tables[0], expected);
        }
    }

    #[test]
    fn grid_resizes_and_keeps_filtered_source_row_index() {
        let mut studio = Studio::default();
        studio.book.add(data());
        studio.search_data = "1,5".into();
        let ctx = Context::default();
        style(&ctx);
        for width in [655., 1180.] {
            let frame = ctx.run(
                RawInput {
                    screen_rect: Some(rect(0., 0., width, 540.)),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        let r = ui.max_rect();
                        studio.dataview(ui, r);
                        assert_eq!(*Visible::get(&studio, ui).rows, vec![4]);
                    });
                },
            );
            assert!(!frame.shapes.is_empty());
        }
        assert!(!studio.dirty);
    }

    #[test]
    fn clicking_filtered_grid_keeps_the_source_row_for_editing() {
        let mut studio = Studio::default();
        studio.book.add(data());
        studio.search_data = "1,5".into();
        let ctx = Context::default();
        style(&ctx);
        let mut pos = pos2(95., 110.);
        for pressed in [None, Some(true), Some(false)] {
            let mut input = RawInput {
                screen_rect: Some(rect(0., 0., 1180., 540.)),
                ..Default::default()
            };
            input.events.push(Event::PointerMoved(pos));
            if let Some(pressed) = pressed {
                input.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let r = ui.max_rect();
                    pos = r.min + vec2(88., 47. + HEADER_H + ROW_H * 0.5);
                    studio.dataview(ui, r);
                });
            });
        }
        assert_eq!(studio.row, Some(4));
        assert!(!studio.dirty);
    }
    fn data() -> Table {
        Table {
            name: "T".into(),
            columns: vec!["A".into(), "B".into()],
            rows: [
                ["Ähre", "12,2"],
                ["Wald", "2"],
                ["Wald", "2"],
                ["Netz", ""],
                ["Wald", "1,5"],
            ]
            .iter()
            .map(|r| r.iter().map(|s| s.to_string()).collect())
            .collect(),
        }
    }
    #[test]
    fn filters_and_search_keep_original_indices() {
        let t = data();
        assert_eq!(
            matches_search(&t, &[true, false, true, false, true], " WALD "),
            vec![2, 4]
        );
        assert_eq!(matches_search(&t, &[], "äh"), vec![0]);
        assert_eq!(matches_search(&t, &[], "1,5"), vec![4]);
    }
    #[test]
    fn numeric_order_is_stable_and_empties_stay_last() {
        let t = data();
        assert_eq!(permutation(&t, 1, true), vec![4, 1, 2, 0, 3]);
        assert_eq!(permutation(&t, 1, false), vec![0, 1, 2, 4, 3]);
        assert_eq!(unique_rows(&t), vec![true, true, false, true, true]);
    }
}
