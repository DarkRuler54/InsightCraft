//! Window-independent pointer and keyboard tests using egui's actual widgets.
use crate::*;

struct Session {
    app: Studio,
    ctx: Context,
    size: Vec2,
    time: f64,
    dpi: f32,
    labels: Vec<(String, Pos2)>,
}
impl Session {
    fn start(w: f32, h: f32) -> Self {
        let ctx = Context::default();
        ui::style(&ctx);
        let mut s = Self {
            app: Studio::new(None),
            ctx,
            size: vec2(w, h),
            time: 0.,
            dpi: 1.,
            labels: Vec::new(),
        };
        s.settle();
        s
    }
    fn input(&mut self, events: Vec<Event>) {
        self.time += 0.08;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                self.size / self.ctx.zoom_factor(),
            )),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(self.dpi);
        let output = self.ctx.run(input, |ctx| self.app.draw(ctx));
        self.labels.clear();
        for shape in &output.shapes {
            if let Shape::Text(txt) = &shape.shape {
                let pt = txt.pos + txt.galley.size() / 2.;
                if shape.clip_rect.contains(pt) {
                    self.labels.push((txt.galley.text().to_string(), pt))
                }
            }
        }
        let meshes = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        assert!(!meshes.is_empty());
        for p in meshes {
            if let epaint::Primitive::Mesh(m) = p.primitive {
                assert!(m.vertices.iter().all(|v| v.pos.is_finite()));
            }
        }
    }
    fn settle(&mut self) {
        for _ in 0..4 {
            self.input(vec![])
        }
    }
    fn press(&mut self, p: Pos2, down: bool) {
        self.input(vec![
            Event::PointerMoved(p),
            Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed: down,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    fn click(&mut self, p: Pos2) {
        self.input(vec![Event::PointerMoved(p)]);
        self.press(p, true);
        self.press(p, false);
        self.settle();
    }
    fn find(&self, text: &str) -> Pos2 {
        self.labels
            .iter()
            .rev()
            .find(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("Missing {text} in {:?}", self.labels))
            .1
    }
    fn named(&mut self, text: &str) {
        self.click(self.find(text))
    }
    fn key(&mut self, key: Key, mods: Modifiers) {
        for pressed in [true, false] {
            self.input(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: mods,
            }]);
        }
        self.settle();
    }
    fn import(&mut self) {
        self.app
            .book
            .add(import::parse("Test", "Ort;Wert\nA;10\nB;5\nA;5").unwrap());
        self.app.invalidate();
        self.settle();
    }
}
#[test]
fn empty_state_pointer_to_paste_preview_load_and_chart() {
    let mut s = Session::start(1440., 900.);
    assert!(s.app.book.tables.is_empty() && !s.app.dirty);
    s.click(pos2(591., 508.));
    assert!(s.app.dialog == Dialog::Paste);
    s.app.paste = "Spalte;Menge\nA;3\nB;4".into();
    s.settle();
    s.named("Vorschau");
    assert!(s.app.dialog == Dialog::Preview);
    s.named("Laden");
    assert!(s.app.dialog == Dialog::None);
    s.named("Diagramm erstellen");
    assert_eq!(s.app.book.pages[0].charts.len(), 1);
    assert_eq!(s.app.series[0].as_ref().unwrap()[0], ("A".into(), 3.));
    s.key(Key::D, Modifiers::CTRL);
    assert_eq!(s.app.book.pages[0].charts.len(), 2);
    s.key(Key::Delete, Modifiers::NONE);
    assert_eq!(s.app.book.pages[0].charts.len(), 1);
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.book.pages[0].charts.len(), 2);
    s.key(Key::N, Modifiers::CTRL);
    assert!(s.app.dialog == Dialog::Confirm);
    s.named("Abbrechen");
    assert_eq!(s.app.book.pages[0].charts.len(), 2);
    s.key(Key::N, Modifiers::CTRL);
    s.named("Verwerfen");
    assert_eq!(s.app.book.tables.len(), 0);
}
#[test]
fn command_palette_navigation_and_cancel() {
    let mut s = Session::start(1190., 750.);
    s.key(Key::K, Modifiers::CTRL);
    assert!(s.app.dialog == Dialog::Commands);
    s.input(vec![Event::Text("Modellstr".into())]);
    s.settle();
    s.named("Modellstruktur");
    assert_eq!(s.app.view, 7);
    for (i, v) in [2, 5, 4, 6, 7].into_iter().enumerate() {
        s.click(pos2(21., 193. + 46. * i as f32));
        assert_eq!(s.app.view, v);
    }
    s.key(Key::F1, Modifiers::NONE);
    assert!(s.app.dialog == Dialog::Help);
    s.key(Key::Escape, Modifiers::NONE);
    assert!(s.app.dialog == Dialog::None);
}
#[test]
fn visual_can_be_dragged_resized_undone_and_replaced() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.named("Diagramm erstellen");
    let ra = s.app.canvas.unwrap();
    let first = s.app.book.pages[0].charts[0].bounds;
    let at = ra.min + vec2(0.13, 0.06) * ra.size();
    s.press(at, true);
    s.input(vec![Event::PointerMoved(at + vec2(44., 26.))]);
    s.press(at + vec2(44., 26.), false);
    s.settle();
    let moved = s.app.book.pages[0].charts[0].bounds;
    assert!(moved[0] > first[0] && moved[1] > first[1]);
    let end = ra.min + vec2(moved[0] + moved[2], moved[1] + moved[3]) * ra.size() - vec2(5., 5.);
    s.press(end, true);
    s.input(vec![Event::PointerMoved(end + vec2(60., 40.))]);
    s.press(end + vec2(60., 40.), false);
    s.settle();
    assert!(s.app.book.pages[0].charts[0].bounds[2] > moved[2]);
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.book.pages[0].charts[0].bounds, moved);
    assert_eq!(s.app.selected, Some(0));
    s.click(pos2(1148., 280.));
    assert_eq!(s.app.book.pages[0].charts[0].kind, Kind::Line);
    s.click(pos2(245., 855.));
    assert_eq!(s.app.page, 1);
    s.named("Seite 1");
    assert_eq!(s.app.page, 0);
}
#[test]
fn narrow_and_wide_workspaces_render_every_view() {
    for (w, h) in [(935., 630.), (1280., 720.), (1920., 1080.)] {
        let mut s = Session::start(w, h);
        assert!(s
            .app
            .canvas
            .is_some_and(|r| r.width() > 393. && r.max.x <= w && r.max.y <= h));
        s.import();
        s.app.add_chart(Kind::Bar, false);
        for v in [2, 5, 4, 6, 7] {
            s.app.show(v);
            s.settle();
        }
        s.app.show(2);
        s.app.filters_open = true;
        s.settle();
        s.app.hide_vis = true;
        s.app.hide_data = true;
        s.app.hide_ribbon = true;
        s.settle();
        assert!(
            s.app.canvas.unwrap().height() > 280.,
            "Width {w}, canvas {:?} zoom {}",
            s.app.canvas,
            s.app.zoom
        );
        s.app.fullscreen = true;
        s.settle();
        assert!(s.app.canvas.unwrap().width() >= w * 0.95);
    }
}
#[test]
fn two_tables_add_calculated_column_through_widgets() {
    let mut s = Session::start(1280., 800.);
    s.import();
    s.app
        .book
        .add(import::parse("Info", "Ort;Region\nA;West\nB;Ost").unwrap());
    s.app.show(4);
    s.app.link.to = 1;
    s.settle();
    s.named("Beziehung erstellen");
    assert_eq!(s.app.book.links.len(), 1);
    s.app.show(6);
    s.app.expression = "[Wert] * 2".into();
    s.app.new_col = "Doppelt".into();
    s.settle();
    s.named("Spalte berechnen");
    assert_eq!(s.app.view, 5);
    assert_eq!(s.app.book.tables[0].rows[0][2], "20");
    s.app.book.validate().unwrap();
}

#[test]
fn minimum_size_supports_adaptive_zoom_and_presentation() {
    let mut s = Session::start(600., 400.);
    s.settle();
    assert!(s.ctx.zoom_factor() < 0.7);
    assert!(s.app.canvas.unwrap().height() > 210.);
    assert_eq!(s.app.zoom, 0.);
    s.import();
    s.app.add_chart(Kind::Bar, false);
    s.key(Key::F11, Modifiers::NONE);
    assert!(s.app.fullscreen);
    s.key(Key::Escape, Modifiers::NONE);
    assert!(!s.app.fullscreen);
    s.size = vec2(1440., 900.);
    s.settle();
    s.settle();
    assert!((s.ctx.zoom_factor() - 1.).abs() < 0.01);
    assert!(s.app.canvas.unwrap().width() > 895.);
}
#[test]
fn data_entry_cancel_and_malformed_input_leave_book_empty() {
    let mut s = Session::start(1280., 760.);
    s.app.act(3);
    s.app.paste = "A;B\n\"unvollständig;2".into();
    s.settle();
    s.named("Vorschau");
    assert!(s.app.dialog == Dialog::Paste && !s.app.err.is_empty());
    s.named("Abbrechen");
    assert!(s.app.book.tables.is_empty() && !s.app.dirty && s.app.paste.is_empty());
    s.app.act(3);
    s.app.paste = "Feld;Betrag\nOrt;2".into();
    s.settle();
    s.named("Vorschau");
    s.key(Key::Escape, Modifiers::NONE);
    assert!(
        s.app.book.tables.is_empty()
            && !s.app.dirty
            && s.app.preview_path.is_none()
            && s.app.preview.is_empty()
    );
}
#[test]
fn chart_category_pointer_and_filter_clear_return_totals() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Table, false);
    s.app.add_chart(Kind::Card, false);
    s.settle();
    let total = |s: &Session| s.app.series[1].as_ref().unwrap()[0].1;
    assert_eq!(total(&s), 20.);
    let pt = s.find("B");
    s.click(pt);
    assert_eq!(s.app.book.pages[0].filters.len(), 1);
    assert!(s.app.filters_open);
    assert_eq!(total(&s), 5.);
    s.named("Alle Filter löschen");
    assert_eq!(total(&s), 20.);
}
#[test]
fn keyboard_search_and_canceling_window_close() {
    let mut s = Session::start(1280., 720.);
    s.import();
    s.app.add_chart(Kind::Column, false);
    s.settle();
    s.app.request(Pending::Close);
    s.settle();
    s.key(Key::Escape, Modifiers::NONE);
    assert!(!s.app.allow_close && s.app.dirty);
    s.key(Key::K, Modifiers::CTRL);
    s.input(vec![Event::Text("datenschutz".into())]);
    s.key(Key::Enter, Modifiers::NONE);
    assert!(s.app.dialog == Dialog::Privacy);
    s.key(Key::Escape, Modifiers::NONE);
    assert!(s.app.dialog == Dialog::None);
}
#[test]
fn large_table_and_cross_filter_hold_exact_counts() {
    let mut app = Studio::new(None);
    let rows = (0..100_000)
        .map(|i| vec![(i % 100).to_string(), (i % 8).to_string()])
        .collect();
    app.book.add(Table {
        name: "Testlauf".into(),
        columns: vec!["Gruppe".into(), "Betrag".into()],
        rows,
    });
    app.add_chart(Kind::Column, false);
    let c = &mut app.book.pages[0].charts[0];
    c.x = Some(0);
    c.y = Some(1);
    c.agg = 0;
    let mask = app.book.masks(0);
    let v = app.book.series(&app.book.pages[0].charts[0], &mask);
    assert_eq!(v.len(), 100);
    assert_eq!(v.iter().map(|(_, x)| *x).sum::<f64>(), 350000.);
    app.book.pages[0].filters.push(Filter {
        table: 0,
        col: 1,
        op: 2,
        term: "5".into(),
    });
    assert_eq!(app.book.masks(0)[0].iter().filter(|v| **v).count(), 25_000);
}

#[test]
fn bilingual_and_dark_tools_keep_content_and_export_scopes() {
    for (w, h) in [(600., 400.), (1440., 900.)] {
        let mut s = Session::start(w, h);
        s.app.hub.settings.dark = true;
        s.app.hub.settings.english = true;
        s.import();
        s.settle();
        s.named("Data & export");
        assert_eq!(s.app.ribbon, 5);
        assert!(s.ctx.style().visuals.dark_mode);
        s.named("Excel");
        assert!(s.app.hub.panel == workspace::Panel::Export && s.app.hub.sheet);
        s.find("Entire table including hidden rows");
        s.key(Key::Escape, Modifiers::NONE);
        assert!(s.app.hub.panel == workspace::Panel::None);
        s.app.add_chart(Kind::Bar, false);
        s.app.show(2);
        for id in [34, 35, 36, 37, 38, 39, 41] {
            s.app.act(id);
            s.settle();
            if id == 35 {
                assert_eq!(s.app.view, 8);
                s.app.show(2)
            } else {
                assert!(s.app.hub.panel != workspace::Panel::None);
            }
            s.key(Key::Escape, Modifiers::NONE);
        }
        s.app.hub.settings.english = false;
        s.app.hub.settings.dark = false;
        s.settle();
        s.find("Daten & Ausgabe");
        assert_eq!(s.app.book.tables[0].rows[0][0], "A");
        assert!(!s.ctx.style().visuals.dark_mode);
    }
}
#[test]
fn average_ring_and_card_render_the_same_grand_total() {
    let mut s = Session::start(1920., 1080.);
    s.app
        .book
        .add(import::parse("Test", "Gruppe;Umsatz\nA;10\nA;30\nB;50").unwrap());
    for kind in [Kind::Ring, Kind::Card] {
        s.app.add_chart(kind, false);
        s.app.book.pages[0].charts.last_mut().unwrap().agg = 1;
    }
    s.settle();
    let page = s.app.canvas.unwrap();
    let numbers = s
        .labels
        .iter()
        .filter(|(label, p)| page.contains(*p) && label == "30")
        .count();
    assert_eq!(numbers, 2, "{:?}", s.labels);
    assert!(!s.labels.iter().any(|(t, p)| page.contains(*p) && t == "70"));
}
#[test]
fn changing_settings_then_cancel_reverts_preferences() {
    for (w, h) in [(600., 400.), (1280., 800.)] {
        let mut s = Session::start(w, h);
        s.app.act(41);
        s.settle();
        s.named("English");
        s.named("Dark mode");
        s.named("Automatic recovery in your local profile");
        s.named("Keep five earlier versions per file in the local profile");
        let preview = &s.app.hub.settings;
        assert!(preview.english && !preview.recovery && preview.dark && !preview.versions);
        s.key(Key::Escape, Modifiers::NONE);
        let saved = &s.app.hub.settings;
        assert!(saved.recovery && saved.versions && !saved.dark && !saved.english);
        assert!(!s.ctx.style().visuals.dark_mode);
    }
}

#[test]
fn file_dropdown_closes_without_triggering_underlying_widgets() {
    for (w, h) in [(600., 400.), (1440., 900.)] {
        let mut s = Session::start(w, h);
        s.click(pos2(28., 53.));
        assert!(s.app.dialog == Dialog::File);
        let save = s.find("Speichern unter");
        assert!(save.x < 335. && save.y < 240.);
        s.click(pos2(154., 55.));
        assert!(s.app.dialog == Dialog::None && s.app.ribbon == 0);
        s.click(pos2(28., 53.));
        s.named("Daten abrufen");
        assert!(s.app.dialog == Dialog::Sources);
        s.key(Key::Escape, Modifiers::NONE);
        s.key(Key::F, Modifiers::ALT);
        assert!(s.app.dialog == Dialog::File);
        s.key(Key::Escape, Modifiers::NONE);
        assert!(s.app.dialog == Dialog::None);
    }
}

#[test]
fn desktop_import_web_and_live_dialog_paths_are_reachable() {
    for size in [vec2(600., 400.), vec2(1440., 900.)] {
        let mut s = Session::start(size.x, size.y);
        s.import();
        s.click(pos2(32., 53.));
        s.named("Power BI · Import/Export");
        assert!(s.app.hub.panel == workspace::Panel::PowerBi);
        s.find("Struktur importieren …");
        s.find("Projektordner wählen …");
        assert!(!s.app.hub.consent);
        s.key(Key::Escape, Modifiers::NONE);
        s.click(pos2(32., 53.));
        s.named("Als HTML speichern");
        assert!(s.app.hub.panel == workspace::Panel::Web);
        s.named("Daten für eine Zielgruppe einschränken");
        s.find("Exakter Wert, z. B. Nord");
        s.key(Key::Escape, Modifiers::NONE);
        s.named("Daten & Ausgabe");
        s.named("DirectQuery");
        assert!(s.app.hub.panel == workspace::Panel::Database && s.app.hub.direct);
        s.key(Key::Escape, Modifiers::NONE);
        assert!(s.app.hub.panel == workspace::Panel::None);
        assert_eq!(s.app.book.tables.len(), 1);
    }
}

#[path = "report_interaction_tests.rs"]
mod report_interaction_tests;

#[test]
fn local_drop_many_choose_clear_cancel_and_reload() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("multi-ui-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for i in 1..=4 {
        fs::write(
            dir.join(format!("Q{i}.csv")),
            format!("Region;Wert\nBerlin;{i}"),
        )
        .unwrap();
    }
    for (width, height) in [(600., 400.), (1366., 768.)] {
        let mut s = Session::start(width, height);
        let files = (1..=4)
            .map(|i| dir.join(format!("Q{i}.csv")))
            .collect::<Vec<_>>();
        let drop_files = |s: &mut Session| {
            s.time += 0.08;
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    s.size / s.ctx.zoom_factor(),
                )),
                dropped_files: files
                    .iter()
                    .map(|p| DroppedFile {
                        path: Some(p.clone()),
                        ..Default::default()
                    })
                    .collect(),
                time: Some(s.time),
                ..Default::default()
            };
            let _ = s.ctx.run(raw, |ctx| s.app.draw(ctx));
            s.settle();
        };
        drop_files(&mut s);
        s.find("4 von 4 Tabellen");
        s.named("Auswahl aufheben");
        assert_eq!(s.app.chosen, vec![false; 4]);
        s.named("Alle auswählen");
        s.key(Key::Escape, Modifiers::NONE);
        assert!(!s.app.dirty && s.app.preview_paths.is_empty());
        drop_files(&mut s);
        s.named("Laden");
        assert_eq!(s.app.book.tables.len(), 4);
        s.app.act(5);
        s.settle();
        assert!(s.app.hub.panel == workspace::Panel::Refresh);
        s.find("Alle aktualisieren (4)");
        s.key(Key::Escape, Modifiers::NONE);
        s.key(Key::Z, Modifiers::CTRL);
        assert!(s.app.book.tables.is_empty());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn preview_quality_switch_and_import_keep_original_cells() {
    for (w, h) in [(600., 400.), (1366., 768.)] {
        let mut s = Session::start(w, h);
        s.app.dialog = Dialog::Paste;
        s.app.paste = "Region;Menge\nA;20\nB;5\nC;Tippfehler".into();
        s.settle();
        s.named("Vorschau");
        s.named("Datenqualität");
        s.find("Gemischt · Zeile 3");
        s.named("Datenqualität");
        s.find("Tippfehler");
        s.named("Laden");
        assert!(s.app.quality.is_none());
        assert_eq!(s.app.book.tables[0].rows[2][1], "Tippfehler");
    }
}

#[test]
fn viewer_is_transient_and_uses_navigation_keys() {
    for (w, h) in [(600., 400.), (1366., 768.), (1920., 1080.)] {
        let mut s = Session::start(w, h);
        s.app.book = serde_json::from_str(include_str!("../docs/training.icraft")).unwrap();
        s.app.invalidate();
        s.settle();
        let data = workspace::encode(&s.app.book, "").unwrap();
        s.app.start_viewer();
        s.settle();
        s.find("InsightCraft Viewer");
        s.key(Key::PageDown, Modifiers::NONE);
        assert_eq!(s.app.page, 1);
        s.key(Key::PageUp, Modifiers::NONE);
        assert_eq!(s.app.page, 0);
        s.app.book.pages[0].filters.push(Filter {
            table: 1,
            col: 1,
            term: "Nord".into(),
            ..Default::default()
        });
        s.app.invalidate();
        s.settle();
        s.named("Zurücksetzen");
        assert!(s.app.book.pages[0].filters.is_empty());
        s.key(Key::F11, Modifiers::NONE);
        assert!(s.app.fullscreen);
        s.key(Key::Escape, Modifiers::NONE);
        assert!(s.app.viewer && !s.app.fullscreen);
        s.key(Key::S, Modifiers::CTRL);
        s.key(Key::Delete, Modifiers::NONE);
        s.named("Zurück");
        assert!(!s.app.viewer && !s.app.dirty);
        assert_eq!(data, workspace::encode(&s.app.book, "").unwrap());
    }
}
#[test]
fn file_menu_scrolls_to_all_local_actions_on_small_screens() {
    for english in [false, true] {
        let mut s = Session::start(600., 400.);
        s.dpi = 2.;
        s.app.hub.settings.english = english;
        s.settle();
        s.key(Key::F, Modifiers::ALT);
        assert!(s.app.dialog == Dialog::File);
        s.input(vec![
            Event::PointerMoved(pos2(110., 200.)),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., -960.),
                modifiers: Modifiers::NONE,
            },
        ]);
        s.settle();
        s.named(if english {
            "Getting started and offline guide"
        } else {
            "Einstieg und Offline-Handbuch"
        });
        assert!(s.app.hub.panel == workspace::Panel::LocalTools);
        assert_eq!(s.app.local_tools.tab, 5);
    }
}
#[test]
fn local_studio_print_preview_and_diagnostics_are_reachable() {
    let mut s = Session::start(1440., 900.);
    s.app.book = serde_json::from_str(include_str!("../docs/training.icraft")).unwrap();
    s.app.invalidate();
    s.settle();
    s.key(Key::F, Modifiers::ALT);
    s.named("Druckstudio · PDF, SVG, PNG, PowerPoint");
    assert!(s.app.hub.panel == workspace::Panel::LocalTools);
    s.named("Vorschau der aktuellen Seite");
    s.named("Aufträge");
    s.named("Laufzeit pro Visual messen");
    assert!(s.app.local_tools.text.contains("Umsatz"));
    s.named("Daten");
    s.find("Power BI · Vorabprüfung");
    s.named("Handbuch");
    s.named("Weiter");
    s.key(Key::Escape, Modifiers::NONE);
    assert!(s.app.hub.panel == workspace::Panel::None);
}

#[test]
fn standalone_viewer_page_menu_consumes_escape_before_the_window() {
    let mut s = Session::start(600., 400.);
    s.dpi = 2.;
    s.app.viewer_only = true;
    s.app.viewer = true;
    s.app.open_viewer(Some(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/training.icraft"),
    ));
    s.settle();
    let first = s.app.book.pages[0].name.clone();
    s.named(&first);
    assert!(s.ctx.memory(|m| m.any_popup_open()));
    s.key(Key::Escape, Modifiers::NONE);
    assert!(!s.ctx.memory(|m| m.any_popup_open()));
    assert!(!s.app.allow_close && s.app.viewer);
    s.key(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(s.app.page, 1);
    s.key(Key::Escape, Modifiers::NONE);
    assert!(s.app.allow_close && !s.app.dirty);
}

#[test]
fn standalone_viewer_long_page_keeps_toolbar_reachable() {
    let mut s = Session::start(600., 400.);
    s.dpi = 1.5;
    s.app.viewer_only = true;
    s.app.viewer = true;
    s.app.book.pages[0].name = "A".repeat(155);
    s.settle();
    s.find("PDF");
    s.find("F11");
    s.named("Schließen");
    assert!(s.app.allow_close);
}

#[test]
fn local_backup_and_jobs_at_high_dpi() {
    let mut s = Session::start(600., 400.);
    s.dpi = 2.;
    s.app.hub.settings.english = true;
    s.settle();
    s.key(Key::F1, Modifiers::NONE);
    s.named("Example and offline guide …");
    s.named("Backup");
    s.find("Versions of a different or damaged file …");
    s.find("Repair copy");
    s.find("Check and recover a copy …");
    s.named("Jobs");
    s.named("Remember and enable refresh");
    s.find("Save first.");
    assert!(!s.app.hub.auto);
    s.named("Backup");
    assert!(s.app.hub.private_error.is_empty());
    s.key(Key::Escape, Modifiers::NONE);
    assert!(s.app.hub.panel == workspace::Panel::None);
}

#[test]
fn exercise_preserves_unsaved_changes_or_opens_without_import_warning() {
    let mut s = Session::start(600., 400.);
    s.import();
    s.app.dirty = true;
    for button in ["Abbrechen", "Verwerfen"] {
        s.key(Key::F1, Modifiers::NONE);
        s.named("Beispiel und Offline-Handbuch …");
        s.named("Übungsbericht öffnen");
        assert!(s.app.dialog == Dialog::Confirm);
        s.named(button);
        if button == "Abbrechen" {
            assert_eq!(s.app.book.tables[0].name, "Test");
            assert!(s.app.dirty);
        }
    }
    assert_eq!(s.app.book.tables.len(), 2);
    assert!(s.app.dialog == Dialog::None && s.app.err.is_empty());
    assert!(s.app.path.is_none() && s.app.dirty);
}

#[test]
fn long_error_keeps_dismiss_button_reachable() {
    let mut s = Session::start(600., 400.);
    s.app
        .message(&"Fehler beim Einlesen der Daten.\n".repeat(120));
    s.settle();
    s.named("OK");
    assert!(s.app.dialog == Dialog::None);
}

#[test]
fn patch171_dropped_adapter_source_is_visible_until_dismissed() {
    let mut session = Session::start(1024., 720.);
    let name = format!("Quartal März-{}.pdf", std::process::id());
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(&name);
    fs::write(&path, b"Test file, no Python needed").unwrap();
    session.app.read_selection(vec![path.clone()]);
    session.settle();
    session.find(&name);
    session.find("Lokale python.exe auswählen …");
    assert!(session.app.hub.job.is_none());
    session.named("Auswahl entfernen");
    assert!(session.app.hub.adapter_source.is_none());
    session.key(Key::Escape, Modifiers::NONE);
    session.app.read_selection(vec![path.clone()]);
    session.settle();
    session.named("Aufträge");
    assert!(session.app.hub.adapter_source.is_none());
    session.key(Key::Escape, Modifiers::NONE);
    session.app.read_selection(vec![path.clone()]);
    session.settle();
    session.key(Key::Escape, Modifiers::NONE);
    assert!(session.app.hub.adapter_source.is_none());
    fs::remove_file(path).unwrap();
}

#[test]
fn patch171_cancel_background_export_discards_late_result() {
    let mut session = Session::start(1024., 720.);
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let (done, finish) = std::sync::mpsc::channel::<()>();
    session.app.run_worker(&session.ctx, move || {
        wait.recv_timeout(std::time::Duration::from_secs(8))
            .unwrap();
        done.send(()).unwrap();
        Err("Stale export".into())
    });
    session.settle();
    session.named("Abbrechen");
    assert!(session.app.hub.job.is_none());
    release.send(()).unwrap();
    finish
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    session.settle();
    assert!(session.app.hub.panel == workspace::Panel::None && session.app.dialog == Dialog::None);
}
