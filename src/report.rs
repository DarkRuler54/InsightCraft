use crate::*;
#[path = "measure_editor.rs"]
mod measure_editor;
#[path = "report_controls.rs"]
mod report_controls;
use report_controls::Field;
impl Studio {
    pub fn report(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let w = r.width();
        let wide = w > 1120.;
        let panel: f32 = if wide { 216. } else { 184. };
        let narrow = w < 1090. && self.filters_open;
        let mut edge = r.right();
        for k in 0..3 {
            let collapsed = match k {
                0 => self.hide_data || narrow,
                1 => self.hide_vis,
                _ => !self.filters_open,
            };
            let width = if collapsed {
                32.
            } else {
                match k {
                    0 => {
                        if wide {
                            207.
                        } else {
                            180.
                        }
                    }
                    1 => panel,
                    _ => 202.,
                }
            }
            .clamp(32., 420.);
            edge -= width;
            let area = rect(edge, r.top(), width, r.height());
            fill(&p, area, if collapsed { surface_color() } else { paper() });
            line(&p, area.left_top(), area.left_bottom(), edge_color());
            let cap = rect(edge + 1., r.top() + 2., width - 2., 35.);
            let label = [
                crate::locale::tr("Daten", "Data"),
                crate::locale::tr("Visualisierungen", "Visualizations"),
                "Filter",
            ][k];
            let fold = if collapsed {
                let response = hit(ui, area, ("fold", k));
                glyph(&p, cap.center(), '\u{e76b}', 12., muted());
                glyph(
                    &p,
                    pos2(cap.center().x, r.top() + 56.),
                    ['\u{e80a}', '\u{e9d2}', '\u{e71c}'][k],
                    16.,
                    accent(),
                );
                let galley = p.layout_no_wrap(
                    label.to_string(),
                    FontId::new(14., FontFamily::Name("sb".into())),
                    ink(),
                );
                p.add(
                    epaint::TextShape::new(
                        pos2(cap.center().x + 10., r.top() + 74.),
                        galley,
                        ink(),
                    )
                    .with_angle(std::f32::consts::FRAC_PI_2),
                );
                response.on_hover_text(label).clicked()
            } else {
                bold(
                    &p,
                    cap.left_center() + vec2(12., 0.),
                    Align2::LEFT_CENTER,
                    label,
                    16.,
                    ink(),
                );
                let down = ib(
                    ui,
                    rect(cap.right() - 29., cap.top() + 4., 25., 26.),
                    '\u{e76c}',
                    &if crate::locale::english() {
                        format!("Collapse {label}")
                    } else {
                        format!("{label} einklappen")
                    },
                );
                let mut sub = child(
                    ui,
                    rect(edge + 10., r.top() + 43., width - 20., r.height() - 48.),
                    label,
                );
                ScrollArea::vertical()
                    .id_salt(("panel", k))
                    .auto_shrink([false, false])
                    .show(&mut sub, |ui| {
                        ui.set_width((width - 21.).min(ui.available_width()));
                        match k {
                            0 => self.fields(ui),
                            1 => self.visuals(ui),
                            _ => self.filters(ui),
                        }
                    });
                down
            };
            if fold {
                match k {
                    0 => {
                        if narrow {
                            self.filters_open = false;
                            self.hide_data = false;
                        } else {
                            self.hide_data = !self.hide_data;
                        }
                    }
                    1 => self.hide_vis = !self.hide_vis,
                    _ => self.filters_open = !self.filters_open,
                }
            }
        }
        let tabs = rect(r.left(), r.bottom() - 40., edge - r.left(), 40.);
        fill(&p, tabs, surface_color());
        line(&p, tabs.left_top(), tabs.right_top(), edge_color());
        let half = tabs.center().y;
        for (i, ch) in ['\u{e76b}', '\u{e76c}'].iter().enumerate() {
            if ib(
                ui,
                rect(r.left() + 6. + i as f32 * 25., half - 14., 25., 28.),
                *ch,
                if i == 0 {
                    crate::locale::tr("Vorherige Seite", "Previous page")
                } else {
                    crate::locale::tr("Nächste Seite", "Next page")
                },
            ) {
                self.switch_page(if i == 0 {
                    self.page.saturating_sub(1)
                } else {
                    (self.page + 1).min(self.book.pages.len() - 1)
                })
            }
        }
        let mut pagebar = child(
            ui,
            rect(tabs.left() + 63., tabs.top() + 1., tabs.width() - 65., 39.),
            "pages",
        );
        ScrollArea::horizontal()
            .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut pagebar, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let page = self.page;
                    let key = ui.id().with("last_page");
                    let reveal = ui.data_mut(|d| {
                        let old = d.get_temp::<usize>(key);
                        d.insert_temp(key, page);
                        old != Some(page)
                    });
                    for i in 0..self.book.pages.len() {
                        let title = &self.book.pages[i].name;
                        let color = if i == page { accent() } else { ink() };
                        let mut job = eframe::egui::text::LayoutJob::simple_singleline(
                            title.chars().take(256).collect(),
                            FontId::new(13.4, FontFamily::Name("sb".into())),
                            color,
                        );
                        job.wrap.max_width = 220.;
                        job.wrap.max_rows = 1;
                        job.wrap.break_anywhere = true;
                        let text = ui.painter().layout_job(job);
                        let width = (text.size().x + 24.).max(115.);
                        let (b, res) = ui.allocate_exact_size(vec2(width, 38.), Sense::click());
                        let res = if text.elided {
                            res.on_hover_text(title)
                        } else {
                            res
                        };
                        let pipe = ui.painter_at(b);
                        if i == page {
                            if reveal {
                                res.scroll_to_me(Some(Align::Center));
                            }
                            fill(&pipe, b, paper());
                            fill(
                                &pipe,
                                rect(b.left(), b.bottom() - 3., b.width(), 3.),
                                accent(),
                            );
                        } else if res.hovered() {
                            fill(&pipe, b, tint());
                        }
                        line(&pipe, b.left_top(), b.left_bottom(), edge_color());
                        pipe.galley(b.center() - text.size() * 0.5 - vec2(0., 1.), text, color);
                        if res.clicked() && ui.input(|k| k.modifiers.ctrl) {
                            self.transfer_filters(i);
                        } else if res.clicked() || res.secondary_clicked() {
                            self.switch_page(i);
                        }
                        if res.double_clicked() {
                            self.act(22)
                        }
                        res.on_hover_cursor(CursorIcon::PointingHand)
                            .context_menu(|ui| {
                                for j in [22, 21, 23] {
                                    if ui.button(shell::actions()[j]).clicked() {
                                        self.act(j);
                                        ui.close_menu()
                                    }
                                }
                            });
                    }
                    let (b, res) = ui.allocate_exact_size(vec2(44., 38.), Sense::click());
                    ui.painter().rect_filled(
                        Rect::from_center_size(b.center(), vec2(26., 26.)),
                        4,
                        accent(),
                    );
                    glyph(ui.painter(), b.center(), '\u{e710}', 14., paper());
                    if res
                        .on_hover_text(crate::locale::tr("Neue Seite", "New page"))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.add_page(false);
                    }
                });
            });
        let canvas = self.live_bar(
            ui,
            rect(r.left(), r.top(), edge - r.left(), tabs.top() - r.top()),
        );
        self.render_canvas(ui, canvas, false);
        self.design_window(ui.ctx());
        self.model_measures_modal(ui.ctx());
    }
    fn fields(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let resp = ui.add_sized(
            [w, 30.],
            TextEdit::singleline(&mut self.field_search)
                .hint_text(crate::locale::tr("  Suchen", "  Search")),
        );
        glyph(
            ui.painter(),
            resp.rect.right_center() - vec2(15., 0.),
            '\u{e721}',
            14.,
            muted(),
        );
        if self.book.tables.is_empty() {
            ui.add_space(29.);
            let (r, _) = ui.allocate_exact_size(vec2(w, 46.), Sense::hover());
            let p = ui.painter();
            let c = r.center();
            let a = Rect::from_center_size(c - vec2(3., 2.), vec2(35., 33.));
            p.rect_filled(a, 4, surface_color());
            border(p, a, 4, Color32::from_gray(167));
            for i in 1..4 {
                line(
                    p,
                    a.left_top() + vec2(0., 8. * i as f32),
                    a.right_top() + vec2(0., 8. * i as f32),
                    edge_color(),
                );
            }
            for i in 1..3 {
                line(
                    p,
                    a.left_top() + vec2(11. * i as f32, 0.),
                    a.left_bottom() + vec2(11. * i as f32, 0.),
                    edge_color(),
                );
            }
            p.circle_filled(c + vec2(12., 10.), 10., accent());
            glyph(p, c + vec2(12., 10.), '\u{e710}', 11., paper());
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(crate::locale::tr("Noch keine Daten", "No data yet"))
                        .strong()
                        .size(14.),
                );
                ui.label(
                    RichText::new(crate::locale::tr(
                        "Importieren Sie Daten, um hier Felder auszuwählen.",
                        "Import data to select fields here.",
                    ))
                    .size(13.)
                    .color(muted()),
                );
                if ui
                    .link(crate::locale::tr("Daten abrufen", "Get data"))
                    .clicked()
                {
                    self.act(0)
                }
            });
            return;
        }
        let term = self.field_search.to_lowercase();
        let mut choice = None;
        for (k, t) in self.book.tables.iter().enumerate() {
            if !term.is_empty()
                && !t.name.to_lowercase().contains(&term)
                && !t.columns.iter().any(|c| c.to_lowercase().contains(&term))
            {
                continue;
            }
            let mut head =
                CollapsingHeader::new(RichText::new(&t.name).strong().color(if self.tab == k {
                    accent()
                } else {
                    ink()
                }))
                .id_salt(("table", k))
                .default_open(true);
            if !term.is_empty() {
                head = head.open(Some(true))
            }
            let h = head.show(ui, |ui| {
                for (j, col) in t.columns.iter().enumerate() {
                    if !col.to_lowercase().contains(&term) && !t.name.to_lowercase().contains(&term)
                    {
                        continue;
                    }
                    let mut checked = self.selected.is_some_and(|i| {
                        let c = &self.book.pages[self.page].charts[i];
                        c.has_field(Field(k, j))
                    });
                    let numeric = t.numeric(j);
                    let label = if numeric {
                        format!("Σ  {col}")
                    } else {
                        col.clone()
                    };
                    ui.horizontal(|ui| {
                        let id = ui.id().with(("drag_field", k, j));
                        ui.dnd_drag_source(id, Field(k, j), |ui| {
                            ui.label(RichText::new("≡").color(accent()).strong());
                        })
                        .response
                        .on_hover_text(crate::locale::tr(
                            "Auf ein Diagramm oder die Seite ziehen",
                            "Drag onto a chart or the page",
                        ));
                        if ui.checkbox(&mut checked, label).clicked() {
                            choice = Some((k, j, numeric, checked));
                        }
                    });
                }
            });
            if h.header_response.clicked() {
                self.tab = k;
                self.row = None;
            }
        }
        if let Some((k, j, numeric, checked)) = choice {
            self.tab = k;
            let fresh = self.selected.is_none_or(|i| {
                let c = &self.book.pages[self.page].charts[i];
                (c.table != k && c.axis_table() != k && !self.book.can_group(k, c.table))
                    || ((c.kind == Kind::Card || c.options.mode == GEO) && c.table != k)
                    || c.kind == Kind::Text
            });
            if fresh {
                self.add_chart(Kind::Column, false)
            } else {
                self.mark()
            }
            let c = &mut self.book.pages[self.page].charts[self.selected.unwrap()];
            if checked {
                c.bind_field(Field(k, j), numeric, None, fresh, false);
            } else {
                c.unbind_field(Field(k, j));
            }
        }
        ui.separator();
        if ui
            .link(crate::locale::tr("+  Daten hinzufügen", "+  Add data"))
            .clicked()
        {
            self.act(0)
        }
    }
    fn visuals(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!self.format, crate::locale::tr("Erstellen", "Build"))
                .clicked()
            {
                self.format = false;
            }
            if ui.selectable_label(self.format, "Format").clicked() {
                self.format = true;
            }
        });
        ui.separator();
        let kind = self
            .selected
            .map(|i| self.book.pages[self.page].charts[i].kind);
        if !self.format {
            let (r, _) = ui.allocate_exact_size(vec2(w, 3. * (w / 4.).min(41.)), Sense::hover());
            for (i, &k) in KINDS.iter().enumerate() {
                let b = rect(
                    r.left() + (i % 4) as f32 * w / 4.,
                    r.top() + (i / 4) as f32 * r.height() / 3.,
                    w / 4. - 1.,
                    r.height() / 3. - 1.,
                );
                if kind == Some(k)
                    && self.selected.is_some_and(|i| {
                        self.book.pages[self.page].charts[i].options.mode == 0
                            && self.book.pages[self.page].charts[i].design.style == 0
                    })
                {
                    ui.painter().rect_filled(b, 4, tint());
                    border(ui.painter(), b, 4, accent());
                }
                let res = hit(ui, b, ("chart", i));
                symbol(
                    ui.painter(),
                    k,
                    Rect::from_center_size(b.center(), vec2(26., 26.)),
                );
                if res.on_hover_text(k.label()).clicked() {
                    self.add_chart(k, true);
                    let c = &mut self.book.pages[self.page].charts[self.selected.unwrap()];
                    c.options.mode = 0;
                    if k == Kind::Scatter {
                        c.options.period = 0;
                        if let Some(t) = self.book.tables.get(c.table) {
                            if c.axis_table() == c.table && c.options.measure.is_empty() {
                                let mut nums = (0..t.columns.len()).filter(|&i| t.numeric(i));
                                if let (Some(x), Some(y)) = (nums.next(), nums.next()) {
                                    if c.x.is_none_or(|i| !t.numeric(i))
                                        || c.y.is_none_or(|i| !t.numeric(i))
                                    {
                                        c.x = Some(x);
                                        c.y = Some(y);
                                        c.options.needs_value = false;
                                    }
                                    c.options.raw_points = true;
                                }
                            }
                        }
                    }
                }
            }
            self.extra_visuals(ui);
            self.chart_gallery(ui);
            ui.separator();
        }
        if ui
            .small_button(crate::locale::tr("Layout und Ebenen", "Layout and layers"))
            .on_hover_text("Ctrl + L")
            .clicked()
        {
            self.designer.open = true;
        }
        if (2..=80).contains(&self.book.pages[self.page].charts.len())
            && !self.book.pages[self.page]
                .charts
                .iter()
                .any(|c| c.design.locked)
            && ui
                .small_button(crate::locale::tr("Im Raster anordnen", "Arrange in grid"))
                .clicked()
        {
            self.mark();
            self.book.pages[self.page].arrange();
        }
        let Some(i) = self.selected else {
            if self.format {
                ui.strong(crate::locale::tr("Seitenformat", "Page format"));
                let mut s = self.book.pages[self.page].size;
                if combo(
                    ui,
                    "pgsize",
                    &["16:9 · HD", "16:9 · Full HD", "4:3 · Standard"],
                    &mut s,
                ) {
                    self.mark();
                    self.book.pages[self.page].size = s;
                    self.book.pages[self.page].paper_size = None;
                    self.zoom = 0.;
                }
                if ui
                    .button(crate::locale::tr("Seite umbenennen", "Rename page"))
                    .clicked()
                {
                    self.act(22)
                }
            } else {
                for name in [
                    crate::locale::tr("X-Achse", "X axis"),
                    crate::locale::tr("Y-Achse", "Y axis"),
                ] {
                    ui.strong(name);
                    let (r, _) = ui.allocate_exact_size(vec2(w, 34.), Sense::hover());
                    ui.painter().rect_filled(r, 3, surface_color());
                    border(ui.painter(), r, 3, edge_color());
                    txt(
                        ui.painter(),
                        r.left_center() + vec2(9., 0.),
                        Align2::LEFT_CENTER,
                        crate::locale::tr("Feld auswählen", "Select a field"),
                        13.,
                        muted(),
                    );
                    let well = hit(ui, r, ("well", name));
                    if let Some(field) = well.dnd_release_payload::<Field>() {
                        self.drop_field(
                            *field,
                            None,
                            Some(name == crate::locale::tr("Y-Achse", "Y axis")),
                        );
                    } else if well.clicked() {
                        if self.book.tables.is_empty() {
                            self.act(0)
                        } else {
                            self.add_chart(Kind::Column, false)
                        }
                    }
                }
                ui.add_space(4.);
                ui.separator();
                ui.label(
                    RichText::new(crate::locale::tr(
                        "Wählen Sie einen Visualtyp oder ein Datenfeld aus.",
                        "Choose a visual or data field.",
                    ))
                    .color(muted())
                    .size(13.),
                );
            }
            return;
        };
        let mut c = self.book.pages[self.page].charts[i].clone();
        let mut changed = false;
        if self.format || c.kind == Kind::Text {
            ui.strong(if c.kind == Kind::Text {
                "Text"
            } else {
                crate::locale::tr("Titel", "Title")
            });
            changed |= if c.kind == Kind::Text {
                ui.add(
                    TextEdit::multiline(&mut c.title)
                        .desired_rows(5)
                        .desired_width(w),
                )
                .changed()
            } else {
                ui.add(
                    TextEdit::singleline(&mut c.title)
                        .hint_text(crate::locale::tr("Automatisch", "Automatic"))
                        .desired_width(w),
                )
                .changed()
            };
            ui.label(crate::locale::tr("Farbe", "Color"));
            ui.horizontal(|ui| {
                changed |= ui.color_edit_button_srgb(&mut c.color).changed();
                for color in [
                    [19, 124, 141],
                    [47, 117, 207],
                    [117, 78, 174],
                    [218, 138, 39],
                ] {
                    let (r, res) = ui.allocate_exact_size(vec2(17., 17.), Sense::click());
                    ui.painter().circle_filled(
                        r.center(),
                        8.,
                        Color32::from_rgb(color[0], color[1], color[2]),
                    );
                    if res.clicked() {
                        c.color = color;
                        changed = true
                    }
                }
            });
            if c.kind != Kind::Text {
                changed |= ui
                    .checkbox(
                        &mut c.labels,
                        crate::locale::tr("Datenbeschriftungen", "Data labels"),
                    )
                    .changed();
                if !matches!(
                    c.options.mode,
                    GEO | SLICER | WATERFALL | STACKED | STACKED_PERCENT
                ) && !matches!(c.kind, Kind::Ring | Kind::Pie | Kind::Treemap)
                {
                    changed |= ui
                        .checkbox(
                            &mut c.options.conditional,
                            crate::locale::tr("Bedingte Farbe", "Conditional color"),
                        )
                        .changed();
                    if c.options.conditional {
                        ui.label(crate::locale::tr("Rot unter", "Use red below"));
                        changed |= ui
                            .add(DragValue::new(&mut c.options.threshold).speed(0.1))
                            .changed();
                    }
                }
            }
            changed |= self.insight_format(ui, &mut c);
        } else if !self.book.tables.is_empty() {
            changed |= self.bindings_ui(ui, &mut c);
        } else if ui
            .link(crate::locale::tr("Daten abrufen", "Get data"))
            .clicked()
        {
            self.act(0)
        }
        if changed && c.options.measure.len() > 4096 {
            self.message(crate::locale::tr("Die Kennzahl darf höchstens 4.096 UTF-8-Bytes umfassen. Die letzte Eingabe wurde verworfen.","A measure can contain up to 4,096 UTF-8 bytes. The last edit was discarded."));
            return;
        }
        if changed {
            self.mark();
            let p = &mut self.book.pages[self.page];
            let old = &p.charts[i];
            if old.options.period > c.options.period
                && old.axis_table() == c.axis_table()
                && old.x == c.x
            {
                p.filters.retain(|f| {
                    f.table != c.axis_table()
                        || Some(f.col) != c.x
                        || !((6 + c.options.period).max(7)..=10).contains(&f.op)
                });
            }
            if old.x != c.x
                || old.axis_table() != c.axis_table()
                || old.options.period != c.options.period
            {
                c.design.click_op = None;
            }
            p.charts[i] = c;
        }
        if self.format {
            self.interaction_picker(ui, i);
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui
                .small_button(crate::locale::tr("Duplizieren", "Duplicate"))
                .clicked()
            {
                self.duplicate_chart()
            }
            if ui
                .small_button(crate::locale::tr("Löschen", "Delete"))
                .clicked()
            {
                self.remove_chart()
            }
        });
    }
    fn add_page_filter(&mut self) -> Result<(), &'static str> {
        use crate::locale::tr;
        let mut f = self.filter.clone();
        let term = f.term.trim();
        match f.op {
            2 | 3 | 11 | 12 if number(term).is_none() => {
                return Err(tr(
                    "Bitte eine gültige Zahl eingeben.",
                    "Enter a valid number.",
                ))
            }
            13 if crate::relative::span(term).is_none() => {
                return Err(tr("1 bis 36.600 Tage angeben.", "Enter 1 to 36,600 days."))
            }
            5 | 6 => f.term.clear(),
            7..=10 => {
                let date = match f.op {
                    7 => format!("{term}-01-01"),
                    8 => {
                        let (year, quarter) = term.split_once(" Q").unwrap_or_default();
                        let month = match quarter {
                            "1" => 1,
                            "2" => 4,
                            "3" => 7,
                            "4" => 10,
                            _ => 0,
                        };
                        format!("{year}-{month:02}-01")
                    }
                    9 => format!("{term}-01"),
                    _ => term.to_owned(),
                };
                if date_label(&date, f.op - 6).as_deref() != Some(term) {
                    return Err(tr(
                        "Bitte das angezeigte Datumsformat und einen gültigen Zeitraum verwenden.",
                        "Use the displayed date format and a valid period.",
                    ));
                }
                f.term = term.to_owned();
            }
            _ => {}
        }
        if !self.book.pages[self.page].filters.contains(&f) {
            self.mark();
            self.book.pages[self.page].own_click(&f, None);
            self.book.pages[self.page].filters.push(f);
        }
        self.filter.term.clear();
        Ok(())
    }
    fn clear_synced_filter(&mut self, removed: &Filter) {
        self.book.pages[self.page].own_click(removed, None);
        if self.book.pages[self.page]
            .charts
            .iter()
            .any(|c| c.design.sync && c.axis_filter(removed.term.clone()).as_ref() == Some(removed))
        {
            for p in &mut self.book.pages {
                p.filters.retain(|f| f != removed);
            }
        }
    }
    fn filters(&mut self, ui: &mut Ui) {
        ui.strong(crate::locale::tr("Auf dieser Seite", "On this page"));
        if self.book.tables.is_empty() {
            ui.label(crate::locale::tr(
                "Laden Sie zuerst eine Tabelle.",
                "Load a table first.",
            ));
            return;
        }
        let names: Vec<_> = self.book.tables.iter().map(|t| t.name.as_str()).collect();
        if combo(ui, "ft", &names, &mut self.filter.table) {
            self.filter.col = 0;
        }
        let cols = &self.book.tables[self.filter.table].columns;
        combo(ui, "fc", cols, &mut self.filter.col);
        combo(ui, "fo", &OPS, &mut self.filter.op);
        if !matches!(self.filter.op, 5 | 6) {
            let hint = match self.filter.op {
                13 => "30",
                7 => "2026",
                8 => "2026 Q1",
                9 => "2026-03",
                10 => "2026-03-01",
                _ => crate::locale::tr("Wert", "Value"),
            };
            ui.add(TextEdit::singleline(&mut self.filter.term).hint_text(hint));
        }
        self.filter_search(ui);
        if primary(ui, crate::locale::tr("Filter hinzufügen", "Add filter")) {
            if let Err(message) = self.add_page_filter() {
                self.message(message);
            }
        }
        ui.separator();
        let mut del = None;
        for (i, f) in self.book.pages[self.page].filters.iter().enumerate() {
            let t = &self.book.tables[f.table];
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("×").clicked() {
                    del = Some(i)
                }
                ui.strong(format!("{} · {}", t.name, t.columns[f.col]));
            });
            ui.label(format!(
                "{} {}",
                crate::locale::tr(OPS[f.op], OP_LABELS_EN[f.op]),
                if matches!(f.op, 5 | 6) { "" } else { &f.term }
            ));
            ui.separator();
        }
        if let Some(i) = del {
            self.mark();
            let removed = self.book.pages[self.page].filters.remove(i);
            self.clear_synced_filter(&removed);
        }
        if !self.book.pages[self.page].filters.is_empty()
            && ui
                .link(crate::locale::tr(
                    "Alle Filter löschen",
                    "Clear all filters",
                ))
                .clicked()
        {
            self.mark();
            for removed in std::mem::take(&mut self.book.pages[self.page].filters) {
                self.clear_synced_filter(&removed);
            }
        }
        self.bookmarks_ui(ui);
    }
    pub fn render_canvas(&mut self, ui: &mut Ui, r: Rect, clean: bool) {
        let backdrop = if crate::locale::dark() {
            Color32::from_rgb(12, 18, 24)
        } else {
            Color32::from_rgb(234, 234, 234)
        };
        let _palette = crate::locale::canvas();
        let mut sub = child(ui, r, "canvas");
        let p = sub.painter().clone();
        fill(&p, r, if clean { paper() } else { backdrop });
        let preview = clean && (self.viewer || self.fullscreen) && self.export.is_none();
        let (w, h) = self.book.pages[self.page].dimensions();
        let margin = if clean { 0. } else { 15. };
        let fit = ((r.width() - 2. * margin) / w).min((r.height() - 2. * margin) / h);
        let scale = if self.zoom == 0. || clean {
            fit
        } else {
            self.zoom
        }
        .max(0.01);
        let size = vec2(w, h) * scale;
        ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt(("pan", self.page))
            .show(&mut sub, |ui| {
                let full = (size + Vec2::splat(margin * 2.)).max(r.size());
                let (bg, _) = ui.allocate_exact_size(full, Sense::hover());
                let page = Rect::from_center_size(bg.center(), size);
                self.canvas = Some(page);
                if !clean {
                    p.rect_filled(
                        page.expand(1.).translate(vec2(0., 2.)),
                        2,
                        Color32::from_black_alpha(20),
                    );
                }
                fill(&p, page, paper());
                if !clean {
                    border(&p, page, 0, Color32::from_gray(203));
                }
                let base = ui.interact(
                    page,
                    ui.id().with("sheet"),
                    if clean {
                        Sense::hover()
                    } else {
                        Sense::click_and_drag()
                    },
                );
                if base.clicked() && !clean {
                    self.designer.clear();
                    self.selected = None;
                }
                let count = self.book.pages[self.page].charts.len();
                if count == 0 && !clean {
                    if let Some(field) = base.dnd_release_payload::<Field>() {
                        self.drop_field(*field, None, None);
                        return;
                    }
                    if self.book.tables.is_empty() {
                        if page.height() >= 222. && page.width() >= 360. {
                            if let Some(a) = tiles(ui, page) {
                                self.act([1, 2, 3, 13, 0][a])
                            }
                        } else if ui
                            .put(
                                Rect::from_center_size(page.center(), vec2(130., 30.)),
                                Button::new(crate::locale::tr("Daten abrufen", "Get data")),
                            )
                            .clicked()
                        {
                            self.act(0)
                        }
                    } else {
                        let c = page.center();
                        symbol(
                            &p,
                            Kind::Column,
                            Rect::from_center_size(c - vec2(0., 57.), vec2(47., 47.)),
                        );
                        bold(
                            &p,
                            c - vec2(0., 6.),
                            Align2::CENTER_CENTER,
                            crate::locale::tr("Visual erstellen", "Create a visual"),
                            21.,
                            ink(),
                        );
                        txt(
                            &p,
                            c + vec2(0., 23.),
                            Align2::CENTER_CENTER,
                            crate::locale::tr(
                                "Wählen Sie rechts ein Datenfeld aus.",
                                "Select a data field on the right.",
                            ),
                            14.,
                            muted(),
                        );
                        let b = Rect::from_center_size(c + vec2(0., 65.), vec2(192., 34.));
                        p.rect_filled(b, 5, accent());
                        bold(
                            &p,
                            b.center(),
                            Align2::CENTER_CENTER,
                            crate::locale::tr("Diagramm erstellen", "Create chart"),
                            14.,
                            paper(),
                        );
                        if hit(ui, b, "create").clicked() {
                            self.add_chart(Kind::Column, false);
                        }
                    }
                    return;
                }
                if self.book.pages[self.page]
                    .filters
                    .iter()
                    .any(|f| f.op == 13)
                {
                    let today = crate::relative::today();
                    if self.designer.calendar_day.replace(today) != Some(today) {
                        self.invalidate();
                    }
                    if !clean || preview {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_secs(60));
                    }
                }
                if self.cache.is_none() {
                    self.cache = Some(self.book.masks(self.page));
                }
                self.series.resize_with(count, || None);
                self.analyses.resize_with(count, Analysis::default);
                let mut filter = None;
                let mut navigate = None;
                let mut new_metric = None;
                let mut dropped = None;
                for i in 0..count {
                    let c = self.book.pages[self.page].charts[i].clone();
                    if c.design.hidden {
                        continue;
                    }
                    let [x, y, a, b] = c.bounds;
                    let frame = rect(
                        page.left() + x * size.x,
                        page.top() + y * size.y,
                        a * size.x,
                        b * size.y,
                    );
                    let id = ui.id().with(("plot", self.page, i));
                    let res = ui.interact(
                        frame,
                        id,
                        if preview {
                            Sense::click()
                        } else if clean {
                            Sense::hover()
                        } else {
                            Sense::click_and_drag()
                        },
                    );
                    let on = self.on_canvas(i) && !clean;
                    let ctrl = ui.input(|s| s.modifiers.ctrl);
                    let toggle = ctrl && !(1..4).contains(&c.options.period);
                    let action = (preview || (!clean && ui.input(|s| s.modifiers.alt)))
                        && !c.design.target_page.is_empty();
                    if action && res.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if action && res.clicked() && c.kind == Kind::Text {
                        navigate = Some((i, None));
                    }
                    let body = frame.shrink(5.);
                    let tp = ui.painter_at(frame.intersect(page));
                    tp.rect_filled(frame, 1, paper());
                    let color = Color32::from_rgb(c.color[0], c.color[1], c.color[2]);
                    if c.kind == Kind::Text {
                        bold(
                            &tp,
                            body.left_top(),
                            Align2::LEFT_TOP,
                            self.book.pages[self.page].display_title(&c, &self.book),
                            (24. * scale).clamp(14., 42.),
                            color,
                        );
                    } else {
                        bold(
                            &tp,
                            body.left_top() + vec2(5., 1.),
                            Align2::LEFT_TOP,
                            self.book.pages[self.page].display_title(&c, &self.book),
                            14.,
                            ink(),
                        );
                        if preview {
                            if let Some(metric) = self.pick_view_metric(ui, i, frame) {
                                new_metric = Some((i, metric));
                            }
                        }
                        if self.series[i].is_none() {
                            let mut local_masks = None;
                            if c.options.mode == SLICER {
                                let mut local = self.book.clone();
                                local.pages[self.page].filters.retain(|f| {
                                    f.table != c.axis_table()
                                        || Some(f.col) != c.x
                                        || f.op
                                            != if c.options.period == 0 {
                                                0
                                            } else {
                                                6 + c.options.period
                                            }
                                });
                                local_masks = Some(local.masks(self.page));
                            }
                            let (series, analysis) = self.book.analyse_page(
                                &c,
                                local_masks
                                    .as_deref()
                                    .unwrap_or_else(|| self.cache.as_ref().unwrap()),
                                Some(self.page),
                            );
                            self.series[i] = Some(series);
                            self.analyses[i] = analysis;
                        }
                        let v = self.series[i].as_ref().unwrap();
                        let mut b = Rect::from_min_max(body.min + vec2(0., 24.), body.max);
                        if c.options.mode == COMBO && c.design.style != 11 && b.height() > 94. {
                            if let Some(col) = c.options.detail {
                                let name = &self.book.tables[c.table].columns[col];
                                txt(
                                    &tp,
                                    b.left_top() + vec2(5., 0.),
                                    Align2::LEFT_TOP,
                                    if crate::locale::english() {
                                        format!(
                                            "Line · {} of {name}",
                                            AGG_LABELS_EN[c.options.agg2]
                                        )
                                    } else {
                                        format!("Linie · {} von {name}", AGGS[c.options.agg2])
                                    },
                                    11.,
                                    Color32::from_rgb(167, 82, 16),
                                );
                                b.min.y += 16.;
                            }
                        }
                        if b.is_positive() {
                            if let Some(key) = charts::draw_visual(
                                ui,
                                b,
                                &c,
                                v,
                                &self.analyses[i],
                                charts::VisualInput {
                                    id: if clean && !preview {
                                        usize::MAX
                                    } else {
                                        id.with((
                                            c.table,
                                            c.kind as usize,
                                            c.axis_table(),
                                            c.x,
                                            c.options.mode,
                                            c.options.period,
                                        ))
                                        .value() as usize
                                    },
                                    hovered: res.hovered()
                                        && (!ui.input(|s| s.pointer.primary_clicked())
                                            || res.clicked()),
                                },
                                &self.book.pages[self.page].filters,
                            ) {
                                if let Some(f) = c.axis_filter(key) {
                                    if action {
                                        navigate = Some((i, Some(f)));
                                    } else if (preview || (!clean && !toggle)) && !c.design.mute {
                                        filter = Some((i, f));
                                    }
                                }
                            }
                        }
                    }
                    if !clean {
                        if res.dnd_hover_payload::<Field>().is_some() {
                            border(&tp, frame, 2, accent());
                        }
                        if let Some(field) = res.dnd_release_payload::<Field>() {
                            dropped = Some((*field, i));
                        }
                        if on || res.hovered() {
                            border(&tp, frame, 0, if on { accent() } else { edge_color() });
                        }
                        if res.clicked() || res.drag_started() {
                            self.select_chart(i, toggle, res.drag_started());
                        }
                        let resize = if on && !c.design.locked {
                            let handle = Rect::from_center_size(
                                frame.right_bottom() - vec2(5., 5.),
                                Vec2::splat(11.),
                            );
                            fill(&tp, handle, accent());
                            Some(
                                ui.interact(handle.expand(3.), id.with("resize"), Sense::drag())
                                    .on_hover_cursor(CursorIcon::ResizeNwSe),
                            )
                        } else {
                            None
                        };
                        let resizing = resize.is_some_and(|h| h.dragged());
                        if res.dragged() || resizing {
                            self.drag_layout(ui, page, i, resizing);
                        }
                    }
                }
                if !clean {
                    if base.drag_started() {
                        self.designer.marquee = ui.input(|s| s.pointer.press_origin());
                    }
                    if let (Some(a), Some(b)) = (
                        self.designer.marquee,
                        ui.input(|s| s.pointer.interact_pos()),
                    ) {
                        let area = Rect::from_two_pos(a, b).intersect(page);
                        if area.is_positive() {
                            ui.painter()
                                .rect_filled(area, 1, accent().gamma_multiply(0.13));
                            border(ui.painter(), area, 1, accent());
                            if base.drag_stopped() {
                                self.pick_box(area, page);
                            }
                        }
                    }
                    if !ui.input(|i| i.pointer.primary_down()) {
                        self.designer.release();
                    }
                }
                if let Some((i, metric)) = new_metric {
                    self.book.pages[self.page].charts[i].options.measure = metric;
                    self.invalidate();
                    return;
                }
                if let Some((i, f)) = navigate {
                    let c = &self.book.pages[self.page].charts[i];
                    if let Some(target) = self
                        .book
                        .pages
                        .iter()
                        .position(|p| p.name == c.design.target_page)
                    {
                        if !preview && f.is_some() {
                            self.mark();
                        }
                        if let Some(f) = f {
                            self.book.pages[target].own_click(&f, None);
                            let filters = &mut self.book.pages[target].filters;
                            filters
                                .retain(|g| g.col != f.col || g.table != f.table || g.op != f.op);
                            filters.push(f);
                        }
                        if preview {
                            self.page = target;
                            self.selected = None;
                            self.invalidate();
                        } else {
                            self.switch_page(target);
                        }
                    } else {
                        self.message(crate::locale::tr(
                            "Zielseite fehlt.",
                            "Target page is missing.",
                        ));
                    }
                    return;
                }
                if clean && !preview {
                    return;
                }
                if let Some((field, target)) = dropped {
                    self.drop_field(field, Some(target), None);
                } else if let Some(field) = base.dnd_release_payload::<Field>() {
                    self.drop_field(*field, None, None);
                } else if let Some((i, f)) = filter {
                    if !preview
                        && !ui.input(|s| s.modifiers.shift || s.modifiers.ctrl)
                        && self.live_click(ui.ctx(), i, &f)
                    {
                        return;
                    }
                    if preview {
                        self.invalidate();
                    } else {
                        self.mark();
                    }
                    let p = &mut self.book.pages[self.page];
                    let c = &mut p.charts[i];
                    let sync = c.design.sync;
                    let detail = !preview && ui.input(|s| s.modifiers.shift);
                    let deeper = !preview
                        && !detail
                        && ui.input(|s| s.modifiers.ctrl)
                        && (1..4).contains(&c.options.period);
                    if deeper {
                        c.options.period += 1;
                    }
                    let filters = &mut p.filters;
                    if let Some(j) = filters
                        .iter()
                        .position(|g| *g == f)
                        .filter(|_| !detail && !deeper)
                    {
                        filters.remove(j);
                    } else {
                        filters.retain(|g| g.col != f.col || g.table != f.table || g.op != f.op);
                        filters.push(f.clone());
                    }
                    if !preview {
                        self.filters_open = !filters.is_empty();
                    }
                    if detail {
                        self.tab = c.table;
                        self.search_data.clear();
                        self.row = None;
                        self.show(5);
                    }
                    let add = self.book.pages[self.page].filters.contains(&f);
                    self.book.pages[self.page]
                        .own_click(&f, (add && !detail && !deeper).then_some(i));
                    if sync {
                        for (n, p) in self.book.pages.iter_mut().enumerate() {
                            if n == self.page {
                                continue;
                            }
                            p.own_click(&f, None);
                            p.filters
                                .retain(|g| g.col != f.col || g.table != f.table || g.op != f.op);
                            if add {
                                p.filters.push(f.clone());
                            }
                        }
                    }
                }
            });
    }
}
