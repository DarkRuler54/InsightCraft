use crate::*;
pub const ACTIONS: [&str; 46] = [
    "Daten abrufen",
    "Excel-Arbeitsmappe",
    "Text oder CSV",
    "Daten eingeben",
    "Daten transformieren",
    "Aktualisieren",
    "Neues Visual",
    "Textfeld",
    "Neue Seite",
    "Beziehungen verwalten",
    "Neue Spalte",
    "PDF exportieren",
    "Bild exportieren",
    "Bericht öffnen",
    "Speichern",
    "Speichern unter",
    "Neuer Bericht",
    "Rückgängig",
    "Wiederherstellen",
    "Visual duplizieren",
    "Visual löschen",
    "Seite duplizieren",
    "Seite umbenennen",
    "Seite löschen",
    "Filter",
    "Visualisierungen",
    "Datenbereich",
    "An Seite anpassen",
    "Hilfe",
    "Datenschutz",
    "CSV exportieren",
    "Modellstruktur",
    "JSON-Datei",
    "Berichtsansicht",
    "Datenbank abfragen",
    "Abfrageschritte",
    "Quellen aktualisieren",
    "Bericht schützen",
    "Kopie oder Vorlage",
    "Excel exportieren",
    "Alle Seiten als PDF",
    "Einstellungen",
    "Wiederherstellung",
    "Power BI · Import/Export",
    "DirectQuery",
    "Als HTML speichern",
];
pub fn actions() -> &'static [&'static str; 46] {
    if !locale::english() {
        return &ACTIONS;
    }
    &[
        "Get data",
        "Excel workbook",
        "Text or CSV",
        "Enter data",
        "Transform data",
        "Refresh",
        "New visual",
        "Text box",
        "New page",
        "Manage relationships",
        "New column",
        "Export PDF",
        "Export image",
        "Open report",
        "Save",
        "Save as",
        "New report",
        "Undo",
        "Redo",
        "Duplicate visual",
        "Delete visual",
        "Duplicate page",
        "Rename page",
        "Delete page",
        "Filters",
        "Visualizations",
        "Data pane",
        "Fit to page",
        "Help",
        "Privacy",
        "Export CSV",
        "Model structure",
        "JSON file",
        "Report view",
        "Database query",
        "Query steps",
        "Refresh sources",
        "Protect report",
        "Copy or template",
        "Export Excel",
        "All pages as PDF",
        "Settings",
        "Recovery",
        "Power BI · Import/Export",
        "DirectQuery",
        "Save as HTML",
    ]
}
pub(crate) const GLYPHS: [char; 46] = [
    '\u{e896}', 'E', 'C', '\u{e70f}', '\u{e8b7}', '\u{e72c}', 'V', '\u{e8d2}', '\u{e8a5}',
    '\u{e8a4}', '\u{e8ef}', '\u{ea90}', '\u{eb9f}', '\u{e8e5}', '\u{e74e}', '\u{e792}', '\u{e710}',
    '\u{e7a7}', '\u{e7a6}', '\u{e8c8}', '\u{e74d}', '\u{e8c8}', '\u{e70f}', '\u{e74d}', '\u{e71c}',
    '\u{e9d2}', '\u{e80a}', '\u{e9a6}', '\u{e897}', '\u{e72e}', '\u{e896}', '\u{e943}', '\u{e943}',
    '\u{e9d2}', '\u{e8b7}', '\u{e9d2}', '\u{e72c}', '\u{e72e}', '\u{e8c8}', 'X', '\u{ea90}',
    '\u{e713}', '\u{e81c}', '\u{e8e5}', '\u{e945}', '\u{e774}',
];
const LABELS: [&str; 46] = [
    "Daten\nabrufen",
    "Excel-\nArbeitsmappe",
    "Text/\nCSV",
    "Daten\neingeben",
    "Daten trans-\nformieren",
    "Aktualisieren",
    "Neues\nVisual",
    "Textfeld",
    "Neue\nSeite",
    "Beziehungen\nverwalten",
    "Neue\nSpalte",
    "PDF\nexportieren",
    "Als PNG\nspeichern",
    "Öffnen",
    "Speichern",
    "Speichern\nunter",
    "Neuer\nBericht",
    "Rückgängig",
    "Wieder-\nherstellen",
    "Visual\nduplizieren",
    "Visual\nlöschen",
    "Seite\nduplizieren",
    "Seite\numbenennen",
    "Seite\nlöschen",
    "Filter",
    "Visuali-\nsierungen",
    "Daten",
    "An Seite\nanpassen",
    "Hilfe",
    "Datenschutz",
    "CSV\nexportieren",
    "Modell-\nstruktur",
    "JSON-\nDatei",
    "Bericht",
    "SQL-\nDatenbank",
    "Abfrage-\nschritte",
    "Quellen\naktualisieren",
    "Bericht\nschützen",
    "Kopie oder\nVorlage",
    "Excel\nexportieren",
    "Alle Seiten\nals PDF",
    "Einstellungen",
    "Wieder-\nherstellung",
    "Power BI\nImport/Export",
    "DirectQuery",
    "HTML-Export",
];
fn labels() -> &'static [&'static str; 46] {
    if !locale::english() {
        return &LABELS;
    }
    &[
        "Get\ndata",
        "Excel\nworkbook",
        "Text /\nCSV",
        "Enter\ndata",
        "Transform\ndata",
        "Refresh",
        "New\nvisual",
        "Text box",
        "New\npage",
        "Manage\nrelations",
        "New\ncolumn",
        "Export\nPDF",
        "Export\nPNG",
        "Open",
        "Save",
        "Save\nas",
        "New\nreport",
        "Undo",
        "Redo",
        "Duplicate\nvisual",
        "Delete\nvisual",
        "Duplicate\npage",
        "Rename\npage",
        "Delete\npage",
        "Filters",
        "Visuals",
        "Data",
        "Fit to\npage",
        "Help",
        "Privacy",
        "Export\nCSV",
        "Model\nstructure",
        "JSON\nfile",
        "Report",
        "SQL\ndatabase",
        "Query\nsteps",
        "Refresh\nsources",
        "Protect\nreport",
        "Copy or\ntemplate",
        "Export\nExcel",
        "All pages\nas PDF",
        "Settings",
        "Recovery",
        "Power BI\nImport/Export",
        "DirectQuery",
        "HTML export",
    ]
}
const WIDTHS: [f32; 46] = [
    68., 94., 55., 74., 86., 83., 67., 60., 58., 92., 62., 83., 78., 65., 72., 82., 65., 82., 80.,
    86., 65., 87., 94., 67., 60., 90., 66., 86., 60., 91., 86., 71., 65., 70., 82., 82., 96., 82.,
    86., 83., 86., 94., 94., 96., 88., 89.,
];
impl Studio {
    pub fn act(&mut self, a: usize) {
        self.dialog = Dialog::None;
        match a {
            0 => self.dialog = Dialog::Sources,
            1 => self.pick(0, false),
            2 => self.pick(1, false),
            3 => {
                self.err.clear();
                self.name.clear();
                self.paste.clear();
                self.dialog = Dialog::Paste
            }
            4 => self.show(5),
            5 if self.book.bindings.iter().any(Option::is_some) => self.tools(36),
            5 => self.pick(3, !self.book.tables.is_empty()),
            6 => self.add_chart(Kind::Column, false),
            7 => self.add_chart(Kind::Text, false),
            8 => self.add_page(false),
            9 => self.show(4),
            10 => self.show(6),
            11 | 12 => self.export_page(a == 11),
            13 => self.request(Pending::Open(None)),
            14 | 15 => {
                self.save(a == 15);
            }
            16 => self.request(Pending::New),
            17 | 18 => self.undo(a == 18),
            19 => self.duplicate_chart(),
            20 => self.remove_chart(),
            21 => self.add_page(true),
            22 => {
                self.name = self.book.pages[self.page].name.clone();
                self.dialog = Dialog::Rename
            }
            23 => {
                if self.book.pages.len() > 1 {
                    self.dialog = Dialog::DeletePage
                } else {
                    self.message(crate::locale::tr(
                        "Ein Bericht benötigt mindestens eine Seite.",
                        "A report needs at least one page.",
                    ))
                }
            }
            24 => {
                self.show(2);
                self.filters_open = !self.filters_open;
            }
            25 => {
                self.show(2);
                self.hide_vis = !self.hide_vis
            }
            26 => {
                self.show(2);
                self.hide_data = !self.hide_data
            }
            27 => {
                self.show(2);
                self.zoom = 0.
            }
            28 => self.dialog = Dialog::Help,
            29 => self.dialog = Dialog::Privacy,
            30 => self.export_csv(),
            31 => self.show(7),
            32 => self.pick(2, false),
            34..=45 => self.tools(a),
            _ => self.show(2),
        }
    }
    fn ribbon_bar(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        fill(&p, r, paper());
        line(&p, r.left_bottom(), r.right_bottom(), edge_color());
        let groups: &[(&str, &[usize])] = match self.ribbon {
            1 => &[
                (crate::locale::tr("Seiten", "Pages"), &[8, 21, 22, 23]),
                (crate::locale::tr("Elemente", "Elements"), &[6, 7, 19, 20]),
                (crate::locale::tr("Daten", "Data"), &[1, 2, 3, 32]),
            ],
            2 => &[
                (
                    crate::locale::tr("Datenmodell", "Data model"),
                    &[9, 31, 4, 35],
                ),
                (crate::locale::tr("Berechnungen", "Calculations"), &[10]),
                (crate::locale::tr("Daten", "Data"), &[5, 3, 30]),
                (crate::locale::tr("Ansicht", "View"), &[33]),
            ],
            3 => &[
                (crate::locale::tr("Bereiche", "Panes"), &[24, 25, 26]),
                (crate::locale::tr("Seitenansicht", "Page view"), &[27, 33]),
                (crate::locale::tr("Seite", "Page"), &[8, 21, 22, 23]),
                (crate::locale::tr("Exportieren", "Export"), &[11, 12]),
            ],
            4 => &[("InsightCraft", &[28, 29, 41, 42])],
            5 => &[
                (
                    crate::locale::tr("Datenquellen", "Sources"),
                    &[34, 44, 35, 36, 43],
                ),
                (crate::locale::tr("Bericht", "Report"), &[37, 45, 38, 42]),
                (crate::locale::tr("Exportieren", "Export"), &[39, 30, 40]),
                (crate::locale::tr("Optionen", "Options"), &[41]),
            ],
            _ => &[
                (crate::locale::tr("Datei", "File"), &[13, 14]),
                (crate::locale::tr("Daten", "Data"), &[0, 1, 2, 3]),
                (crate::locale::tr("Abfragen", "Queries"), &[4, 5]),
                (crate::locale::tr("Einfügen", "Insert"), &[6, 7, 8]),
                (crate::locale::tr("Modellierung", "Modeling"), &[9, 10]),
                (crate::locale::tr("Exportieren", "Export"), &[11, 12, 30]),
            ],
        };
        let mut x = r.left() + 7.;
        let y = r.top();
        let compact = r.width() < 1210.;
        for (name, items) in groups {
            let start = x;
            for &i in *items {
                if compact && self.ribbon != 5 && (i == 13 || i == 14 || i == 12 || i == 30) {
                    continue;
                }
                let w = WIDTHS[i];
                if x + w > r.right() - 3. {
                    break;
                }
                let btn = rect(x, y + 3., w, 69.);
                let response = hit(ui, btn, ("ribbon", i));
                let c = pos2(btn.center().x, btn.top() + 17.);
                match i {
                    1 | 2 | 39 => sheet(&p, c, 31., usize::from(i == 2)),
                    6 => symbol(&p, Kind::Column, Rect::from_center_size(c, vec2(27., 27.))),
                    0 => {
                        glyph(&p, c - vec2(2., 2.), '\u{e8b7}', 24., accent());
                        p.circle_filled(c + vec2(8., 7.), 6., accent());
                        glyph(&p, c + vec2(8., 7.), '\u{e710}', 8., paper());
                    }
                    3 | 4 | 10 => {
                        symbol(&p, Kind::Table, Rect::from_center_size(c, vec2(27., 27.)));
                        p.circle_filled(
                            c + vec2(8., 7.),
                            6.,
                            if i == 4 { AMBER } else { accent() },
                        );
                        glyph(
                            &p,
                            c + vec2(8., 7.),
                            if i == 4 { '\u{e70f}' } else { '\u{e710}' },
                            8.,
                            paper(),
                        );
                    }
                    8 => {
                        glyph(&p, c, '\u{e7c3}', 23., muted());
                        p.circle_filled(c + vec2(8., 7.), 6., accent());
                        glyph(&p, c + vec2(8., 7.), '\u{e710}', 8., paper());
                    }
                    9 => model_icon(&p, c, 23.),
                    11 | 40 => {
                        glyph(&p, c, '\u{e7c3}', 24., muted());
                        p.rect_filled(
                            Rect::from_center_size(c + vec2(-2., 4.), vec2(23., 12.)),
                            2,
                            Color32::from_rgb(193, 64, 55),
                        );
                        bold(
                            &p,
                            c + vec2(-2., 4.),
                            Align2::CENTER_CENTER,
                            "PDF",
                            9.,
                            paper(),
                        );
                    }
                    _ => glyph(
                        &p,
                        c,
                        GLYPHS[i],
                        23.,
                        match i {
                            5 | 12 | 14 | 25 => BLUE,
                            13 => AMBER,
                            20 | 23 => crate::ui::error_text(),
                            7 => muted(),
                            _ => accent(),
                        },
                    ),
                }
                for (ln, label) in labels()[i].lines().enumerate() {
                    txt(
                        &p,
                        pos2(c.x, btn.top() + 32. + ln as f32 * 16.),
                        Align2::CENTER_TOP,
                        label,
                        12.6,
                        ink(),
                    );
                }
                if response.on_hover_text(actions()[i]).clicked() {
                    self.act(i);
                }
                x += w;
            }
            if x > start {
                txt(
                    &p,
                    pos2((start + x) / 2., r.bottom() - 12.),
                    Align2::CENTER_CENTER,
                    name,
                    11.8,
                    muted(),
                );
                x += 6.;
                line(&p, pos2(x, y + 9.), pos2(x, r.bottom() - 8.), edge_color());
                x += 7.;
            }
        }
    }
    pub fn chrome(&mut self, ui: &mut Ui, r: Rect) -> Rect {
        let p = ui.painter().clone();
        let w = r.width();
        let h = r.height();
        let ctx = ui.ctx().clone();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let title = rect(0., 0., w, 38.);
        fill(
            &p,
            title,
            if locale::dark() {
                Color32::from_rgb(17, 24, 32)
            } else {
                Color32::from_rgb(238, 242, 242)
            },
        );
        let drag = ui.interact(title, ui.id().with("titleDrag"), Sense::click_and_drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized))
        }
        let logo = rect(11., 7., 24., 24.);
        p.rect_filled(logo, 6, accent());
        for (i, c) in [
            Color32::from_rgb(85, 201, 187),
            Color32::from_rgb(158, 236, 215),
            paper(),
        ]
        .iter()
        .enumerate()
        {
            p.rect_filled(
                rect(
                    16. + i as f32 * 5.,
                    20. - 4. * i as f32,
                    3.8,
                    6. + 4. * i as f32,
                ),
                1,
                *c,
            );
        }
        for (j, a) in [14, 17, 18].into_iter().enumerate() {
            let b = rect(44. + 31. * j as f32, 4., 30., 30.);
            let en = match a {
                17 => !self.history.is_empty(),
                18 => !self.redo.is_empty(),
                _ => true,
            };
            if en
                && hit(ui, b, ("quick", j))
                    .on_hover_text(actions()[a])
                    .clicked()
            {
                self.act(a)
            }
            glyph(
                &p,
                b.center(),
                GLYPHS[a],
                15.,
                if en { ink() } else { Color32::from_gray(162) },
            );
        }
        line(&p, pos2(143., 10.), pos2(143., 28.), edge_color());
        let sb = Rect::from_center_size(
            pos2(w * 0.54, 19.),
            vec2(
                (w * 0.27).min(392.).min((w * 0.46 - 325.).max(60.) * 2.),
                27.,
            ),
        );
        let tp = p.with_clip_rect(rect(153., 0., sb.left() - 164., 38.));
        bold(
            &tp,
            pos2(157., 18.),
            Align2::LEFT_CENTER,
            format!(
                "{}{}   –   InsightCraft",
                self.title(),
                if self.dirty { " *" } else { "" }
            ),
            13.4,
            ink(),
        );
        p.rect_filled(sb, 5, paper());
        border(&p, sb, 5, edge_color());
        glyph(
            &p,
            sb.left_center() + vec2(16., 0.),
            '\u{e721}',
            14.,
            muted(),
        );
        txt(
            &p,
            sb.left_center() + vec2(33., -1.),
            Align2::LEFT_CENTER,
            crate::locale::tr("Suchen", "Search"),
            13.,
            muted(),
        );
        txt(
            &p,
            sb.right_center() - vec2(13., 0.),
            Align2::RIGHT_CENTER,
            crate::locale::tr("Strg+K", "Ctrl+K"),
            11.6,
            muted(),
        );
        if hit(ui, sb, "searchBtn").clicked() {
            self.cmd.clear();
            self.dialog = Dialog::Commands;
        }
        if ib(
            ui,
            rect(w - 316., 4., 30., 30.),
            '\u{e713}',
            crate::locale::tr("Einstellungen", "Settings"),
        ) {
            self.act(41)
        }
        if ib(
            ui,
            rect(w - 283., 4., 30., 30.),
            '\u{e72e}',
            crate::locale::tr("Datenschutz", "Privacy"),
        ) {
            self.act(29)
        }
        txt(
            &p,
            pos2(w - 251., 18.),
            Align2::LEFT_CENTER,
            if !self.hub.password.is_empty() {
                crate::locale::tr("Geschützt", "Protected")
            } else if self.direct.uses_odbc()
                || self
                    .book
                    .bindings
                    .iter()
                    .flatten()
                    .any(workspace::Source::is_remote)
            {
                "ODBC"
            } else {
                crate::locale::tr("Lokal", "Local")
            },
            13.,
            accent(),
        );
        if ib(
            ui,
            rect(w - 191., 4., 30., 30.),
            '\u{e897}',
            crate::locale::tr("Hilfe (F1)", "Help (F1)"),
        ) {
            self.act(28)
        }
        for (j, ch) in [
            '\u{e921}',
            if maximized { '\u{e923}' } else { '\u{e922}' },
            '\u{e8bb}',
        ]
        .iter()
        .enumerate()
        {
            let b = rect(w - 138. + 46. * j as f32, 0., 46., 38.);
            let res = zone(ui, b, ("win", j));
            if res.hovered() {
                fill(
                    &p,
                    b,
                    if j == 2 {
                        Color32::from_rgb(202, 48, 54)
                    } else {
                        edge_color()
                    },
                );
            }
            glyph(
                &p,
                b.center(),
                *ch,
                11.,
                if j == 2 && res.hovered() {
                    paper()
                } else {
                    ink()
                },
            );
            if res.clicked() {
                ctx.send_viewport_cmd(match j {
                    0 => ViewportCommand::Minimized(true),
                    1 => ViewportCommand::Maximized(!maximized),
                    _ => ViewportCommand::Close,
                })
            }
        }
        let mut x = 0.;
        fill(&p, rect(0., 38., w, 34.), surface_color());
        for (i, (label, width)) in [
            (crate::locale::tr("Datei", "File"), 68.),
            (crate::locale::tr("Start", "Home"), 65.),
            (crate::locale::tr("Einfügen", "Insert"), 87.),
            (crate::locale::tr("Modellierung", "Modeling"), 115.),
            (crate::locale::tr("Ansicht", "View"), 80.),
            (crate::locale::tr("Hilfe", "Help"), 60.),
            (crate::locale::tr("Daten & Ausgabe", "Data & export"), 153.),
        ]
        .into_iter()
        .enumerate()
        {
            let b = rect(x, 38., width, 34.);
            let active = i == self.ribbon + 1;
            if i == 0 {
                fill(&p, b, accent());
            }
            if active {
                fill(&p, b, paper());
                p.rect_filled(rect(x + 13., 69., width - 26., 3.), 1, accent());
            }
            if hit(ui, b, ("tab", i)).clicked() {
                if i == 0 {
                    self.open_backstage();
                } else {
                    self.ribbon = i - 1;
                    self.hide_ribbon = false;
                }
            }
            bold(
                &p,
                b.center(),
                Align2::CENTER_CENTER,
                label,
                14.,
                if i == 0 {
                    paper()
                } else if active {
                    accent()
                } else {
                    ink()
                },
            );
            x += width;
        }
        if ib(
            ui,
            rect(w - 35., 41., 27., 26.),
            if self.hide_ribbon {
                '\u{e70d}'
            } else {
                '\u{e70e}'
            },
            crate::locale::tr("Menüband umschalten", "Toggle ribbon"),
        ) {
            self.hide_ribbon = !self.hide_ribbon;
        }
        if !self.hide_ribbon {
            self.ribbon_bar(ui, rect(0., 72., w, 95.));
        }
        let y = if self.hide_ribbon { 72. } else { 167. };
        let bottom = h - 25.;
        fill(&p, rect(0., y, 45., bottom - y), surface_color());
        line(&p, pos2(44., y), pos2(44., bottom), edge_color());
        for (i, (v, name)) in [
            (2, crate::locale::tr("Berichtsansicht", "Report view")),
            (5, crate::locale::tr("Tabellenansicht", "Table view")),
            (4, crate::locale::tr("Modellansicht", "Model view")),
            (6, crate::locale::tr("Berechnungen", "Calculations")),
            (7, crate::locale::tr("Modellstruktur", "Model structure")),
            (8, crate::locale::tr("Abfrageschritte", "Query steps")),
            (9, "DirectQuery"),
        ]
        .iter()
        .enumerate()
        {
            let b = rect(0., y + 3. + i as f32 * 46., 44., 45.);
            let on = self.view == *v;
            if on {
                fill(&p, b, tint());
                fill(&p, rect(0., b.top() + 4., 4., 37.), accent());
            }
            if hit(ui, b, ("view", i)).on_hover_text(*name).clicked() {
                self.show(*v)
            }
            let c = if on { accent() } else { muted() };
            match v {
                2 => {
                    for (j, dy) in [10., 17., 13.].into_iter().enumerate() {
                        fill(
                            &p,
                            rect(15. + j as f32 * 5.5, b.center().y + 8. - dy, 3.7, dy),
                            c,
                        )
                    }
                    line(
                        &p,
                        b.center() + vec2(-10., 9.),
                        b.center() + vec2(10., 9.),
                        c,
                    );
                }
                4 => model_icon(&p, b.center(), 19.),
                6 => bold(&p, b.center(), Align2::CENTER_CENTER, "ƒx", 17., c),
                _ => glyph(
                    &p,
                    b.center(),
                    if *v == 5 {
                        '\u{e80a}'
                    } else if *v == 9 {
                        '\u{e945}'
                    } else if *v == 8 {
                        '\u{e8a1}'
                    } else {
                        '\u{e943}'
                    },
                    18.,
                    c,
                ),
            }
        }
        fill(&p, rect(0., bottom, w, 25.), surface_color());
        line(&p, pos2(0., bottom), pos2(w, bottom), edge_color());
        let sy = bottom + 12.;
        let desc = if self.view == 2 {
            if crate::locale::english() {
                format!("Page {} of {}", self.page + 1, self.book.pages.len())
            } else {
                format!("Seite {} von {}", self.page + 1, self.book.pages.len())
            }
        } else {
            if crate::locale::english() {
                format!("{} tables", self.book.tables.len())
            } else {
                format!("{} Tabellen", self.book.tables.len())
            }
        };
        txt(&p, pos2(12., sy), Align2::LEFT_CENTER, desc, 12., muted());
        txt(
            &p.with_clip_rect(rect(134., bottom, w - 500., 25.)),
            pos2(135., sy),
            Align2::LEFT_CENTER,
            &self.status,
            12.,
            accent(),
        );
        if self.view == 2 {
            let mut z = if self.zoom == 0. {
                self.canvas.map_or(1., |r| {
                    r.width() / self.book.pages[self.page].dimensions().0
                })
            } else {
                self.zoom
            };
            if ib(
                ui,
                rect(w - 268., bottom + 1., 23., 23.),
                '\u{e738}',
                crate::locale::tr("Verkleinern", "Zoom out"),
            ) {
                z -= 0.1;
                self.zoom = z.clamp(0.1, 2.);
            }
            let mut bar = child(ui, rect(w - 243., bottom, 125., 25.), "zoom");
            bar.spacing_mut().slider_width = 120.;
            bar.spacing_mut().interact_size.y = 22.;
            let slider = bar.add(Slider::new(&mut z, 0.1..=2.).show_value(false));
            if slider.changed() && (slider.dragged() || slider.has_focus() || slider.clicked()) {
                self.zoom = z;
            }
            if ib(
                ui,
                rect(w - 117., bottom + 1., 23., 23.),
                '\u{e710}',
                crate::locale::tr("Vergrößern", "Zoom in"),
            ) {
                self.zoom = (z + 0.1).clamp(0.1, 2.)
            }
            txt(
                &p,
                pos2(w - 67., sy),
                Align2::CENTER_CENTER,
                format!("{:.0} %", z * 100.),
                12.,
                muted(),
            );
            if ib(
                ui,
                rect(w - 35., bottom + 1., 24., 23.),
                '\u{e9a6}',
                crate::locale::tr("An Seite anpassen", "Fit to page"),
            ) {
                self.zoom = 0.;
            }
        }
        rect(45., y + 1., w - 45., bottom - y - 1.)
    }
}
pub fn model_icon(p: &Painter, c: Pos2, s: f32) {
    let a = c - vec2(s * 0.26, s * 0.22);
    let b = c + vec2(s * 0.26, s * 0.22);
    line(p, a, pos2(a.x, b.y), ink());
    line(p, pos2(a.x, b.y), b, ink());
    for (v, col) in [(a, BLUE), (b, accent())] {
        let r = Rect::from_center_size(v, vec2(s * 0.55, s * 0.51));
        fill(p, r, paper());
        border(p, r, 1, col);
        fill(p, rect(r.left(), r.top(), r.width(), 3.), col);
    }
}
