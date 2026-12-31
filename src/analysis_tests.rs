use super::*;
fn report(kind: Kind) -> (Book, Chart) {
    let mut b = Book::default();
    b.add(crate::import::parse("Absatz","Ort;Wert;Kosten;Tag;Typ\nA;10;5;2026-02-28;X\nA;30;20;01.01.2026;Y\nB;50;45;2025-11-20;X").unwrap());
    let c = Chart::new(kind, 0, Some(&b.tables[0]), 0);
    (b, c)
}
#[test]
fn ring_grand_total_uses_filtered_records() {
    let (mut b, mut c) = report(Kind::Ring);
    c.agg = 1;
    let (data, view) = b.analyse(&c, &b.masks(0));
    assert_eq!(data, [("A".into(), 20.), ("B".into(), 50.)]);
    assert_eq!(view.total, Some(30.));
    b.pages[0].filters.push(c.axis_filter("A".into()).unwrap());
    assert_eq!(b.analyse(&c, &b.masks(0)).1.total, Some(20.));
}
#[test]
fn dynamic_measures_recalculate_ratios_not_averages() {
    let (mut b, mut c) = report(Kind::Ring);
    c.options.measure = "DIVIDE(SUM([Wert]) - SUM([Kosten]); SUM([Wert])) * 100".into();
    let (data, view) = b.analyse(&c, &b.masks(0));
    assert_eq!(data, [("A".into(), 37.5), ("B".into(), 10.)]);
    assert!((view.total.unwrap() - 100. * 20. / 90.).abs() < 1e-10);
    b.pages[0].filters.push(Filter {
        table: 0,
        col: 1,
        op: 2,
        term: "20".into(),
    });
    assert_eq!(b.analyse(&c, &b.masks(0)).1.total, Some(18.75));
}
#[test]
fn bounded_measures_and_non_numeric_rows() {
    let (b, mut c) = report(Kind::Card);
    for (expr, value) in [
        ("AVERAGE([Wert])", 30.),
        ("MEDIAN([Wert])", 30.),
        ("COUNTROWS()", 3.),
        ("COUNT([Ort])", 0.),
        ("DISTINCTCOUNT([Ort])", 2.),
        ("MAX([Wert])-MIN([Wert])", 40.),
        ("SUM([Wert]) / 3 * 2", 60.),
        ("VAR([Wert])", 400.),
        ("STDEV([Wert])", 20.),
        ("COUNTA([Ort])", 3.),
        ("=SUM([Wert]) + 0.5", 90.5),
    ] {
        c.options.measure = expr.into();
        assert_eq!(
            b.series(&c, &b.masks(0)),
            [("Gesamt".into(), value)],
            "{expr}"
        );
    }
    for expr in [
        "COUNTROWS([Wert])",
        "SUM([Fehlt])",
        "MIN(",
        "DIVIDE(12;0)",
        "1/0",
        "UNKNOWN([Tag])",
        &"(".repeat(256),
    ] {
        c.options.measure = expr.into();
        assert!(b.analyse(&c, &b.masks(0)).1.error.is_some(), "{expr}");
    }
}
#[test]
fn axis_follows_directed_relationships_and_reports_bad_keys() {
    let (mut b, mut c) = report(Kind::Column);
    b.add(crate::import::parse("Orte", "Ort;Region\nA;K\nB;M").unwrap());
    b.add(crate::import::parse("Gebiete", "Region;Name\nK;Küste\nM;Mitte").unwrap());
    b.links = vec![
        Link {
            from: 2,
            key: 0,
            to: 1,
            foreign: 1,
            ..Default::default()
        },
        Link {
            from: 1,
            key: 0,
            to: 0,
            foreign: 0,
            ..Default::default()
        },
    ];
    c.options.dimension = Some(2);
    c.x = Some(1);
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("Küste".into(), 40.), ("Mitte".into(), 50.)]
    );
    b.pages[0]
        .filters
        .push(c.axis_filter("Küste".into()).unwrap());
    assert_eq!(b.masks(0)[0], [true, true, false]);
    assert_eq!(b.series(&c, &b.masks(0)), [("Küste".into(), 40.)]);
    b.pages[0].filters.clear();
    b.links.push(Link {
        from: 2,
        key: 0,
        to: 0,
        foreign: 0,
        ..Default::default()
    });
    assert!(b.analyse(&c, &b.masks(0)).1.error.is_some());
    b.links.pop();
    Arc::make_mut(&mut b.tables[2])
        .rows
        .push(vec!["K".into(), "Konflikt".into()]);
    assert!(b.analyse(&c, &b.masks(0)).1.error.is_some());
}
#[test]
fn date_hierarchy_filters_exact_quarters_and_days() {
    let (mut b, mut c) = report(Kind::Line);
    c.x = Some(3);
    c.options.period = 2;
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("2025 Q4".into(), 50.), ("2026 Q1".into(), 40.)]
    );
    b.pages[0]
        .filters
        .push(c.axis_filter("2026 Q1".into()).unwrap());
    c.options.period = 3;
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("2026-01".into(), 30.), ("2026-02".into(), 10.)]
    );
    assert_eq!(date_label("29.02.2024", 4).as_deref(), Some("2024-02-29"));
    assert!(date_label("2025-02-29", 1).is_none());
    assert!(date_label("2026-00-01", 2).is_none());
}
#[test]
fn matrix_and_secondary_line_preserve_sort_and_missing_cells() {
    let (b, mut c) = report(Kind::Table);
    c.options.mode = MATRIX;
    c.options.detail = Some(4);
    c.order = 1;
    let t = b.result_table(&c, &b.masks(0)).unwrap();
    assert_eq!(t.columns, ["Ort", "X", "Y", "Gesamt"]);
    assert_eq!(t.rows[0], ["B", "50", "", "50"]);
    assert_eq!(t.rows[1], ["A", "10", "30", "40"]);
    c.options.mode = COMBO;
    c.options.detail = Some(2);
    let t = b.result_table(&c, &b.masks(0)).unwrap();
    assert_eq!(t.rows[0], ["B", "50", "45"]);
    assert_eq!(t.rows[1], ["A", "40", "25"]);
}
#[test]
fn scatter_and_geo_preserve_duplicate_coordinates() {
    let (b, mut c) = report(Kind::Scatter);
    let mut b = b;
    b.add(crate::import::parse("Orte", "Lon;Lat\n9,2;50\n9,2;51").unwrap());
    c.table = 1;
    c.x = Some(0);
    c.y = Some(1);
    c.options.raw_points = true;
    assert_eq!(b.series(&c, &b.masks(0)).len(), 2);
    c.options.mode = GEO;
    assert_eq!(
        b.analyse(&c, &b.masks(0)).1.coords,
        [(9.2, 50.), (9.2, 51.)]
    );
    Arc::make_mut(&mut b.tables[1]).rows[0][1] = "91".into();
    assert!(b.result_table(&c, &b.masks(0)).is_err());
}
#[test]
fn measure_renaming_and_missing_value_do_not_switch_to_count() {
    let (mut b, mut c) = report(Kind::Column);
    c.options.measure = "SUM([Wert])".into();
    b.pages[0].charts.push(c);
    b.rename_measure_fields(0, "Wert", "W]ert");
    Arc::make_mut(&mut b.tables[0]).columns[1] = "W]ert".into();
    let c = &b.pages[0].charts[0];
    assert_eq!(c.options.measure, "SUM([W]]ert])");
    assert_eq!(b.series(c, &b.masks(0))[0].1, 40.);
    b.pages[0].charts[0].options.measure.clear();
    b.remove_column(0, 1);
    assert!(b
        .analyse(&b.pages[0].charts[0], &b.masks(0))
        .1
        .error
        .is_some());
    b.validate().unwrap();
}
#[test]
fn subsequent_charts_are_on_canvas_and_not_exact_duplicates() {
    let (mut b, _) = report(Kind::Column);
    let p = &mut b.pages[0];
    for i in 0..15 {
        let mut c = Chart::new(Kind::Column, 0, Some(&b.tables[0]), i);
        c.place(&p.charts);
        assert!(p.charts.iter().all(|other| other.bounds != c.bounds));
        p.charts.push(c);
    }
    b.validate().unwrap();
}
#[test]
fn old_report_defaults_and_new_options_round_trip() {
    let (mut b, c) = report(Kind::Column);
    b.pages[0].charts.push(c);
    let mut doc = serde_json::to_value(&b).unwrap();
    doc["version"] = 1.into();
    doc["pages"][0]["charts"][0]
        .as_object_mut()
        .unwrap()
        .remove("options");
    doc.as_object_mut().unwrap().remove("queries");
    let mut old: Book = serde_json::from_value(doc).unwrap();
    old.validate().unwrap();
    old.version = 2;
    old.pages[0].charts[0].options.measure = "SUM([Kosten])".into();
    let new: Book = serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap();
    new.validate().unwrap();
    assert_eq!(new.series(&new.pages[0].charts[0], &new.masks(0))[0].1, 25.);
}

#[test]
fn zero_negative_and_missing_values_are_not_replaced_by_row_counts() {
    let (mut b, mut c) = report(Kind::Ring);
    let data = &mut Arc::make_mut(&mut b.tables[0]).rows;
    data[0][1].clear();
    data[1][1] = "-10".into();
    data[2][1] = "0".into();
    c.agg = 1;
    assert_eq!(b.analyse(&c, &b.masks(0)).1.total, Some(-5.));
    c.options.measure = "DIVIDE(SUM([Kosten]);SUM([Wert]))".into();
    assert_eq!(b.analyse(&c, &b.masks(0)).1.total, Some(-7.));
    c.options.measure = "SUM([Kosten])/0".into();
    let (s, a) = b.analyse(&c, &b.masks(0));
    assert!(s.is_empty() && a.total.is_none() && a.error.is_some());
}

#[test]
fn text_and_number_filter_modes_preserve_identifier_semantics() {
    let mut f = Filter {
        term: "1".into(),
        ..Default::default()
    };
    assert!(!f.matches("001"));
    f.op = 11;
    assert!(f.matches("001") && f.matches("1,00") && f.matches("1.0"));
    assert!(!f.matches("abc"));
    f.op = 12;
    assert!(f.matches("1,001"));
    assert!(!f.matches("1,0"));
}

mod real_widgets {
    use super::*;
    use eframe::egui::{self, *};
    struct Canvas {
        app: crate::Studio,
        ctx: Context,
        labels: Vec<(String, Pos2)>,
    }
    impl Canvas {
        fn new() -> Self {
            let ctx = Context::default();
            crate::ui::style(&ctx);
            let mut app = crate::Studio::new(None);
            app.book = report(Kind::Table).0;
            let mut page = Self {
                app,
                ctx,
                labels: vec![],
            };
            page.settle();
            page
        }
        fn draw(&mut self, events: Vec<Event>, modifiers: Modifiers) {
            let out = self.ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600., 1000.))),
                    events,
                    modifiers,
                    ..Default::default()
                },
                |ctx| self.app.draw(ctx),
            );
            self.labels.clear();
            for shape in &out.shapes {
                if let Shape::Text(t) = &shape.shape {
                    let at = t.pos + t.galley.size() / 2.;
                    if shape.clip_rect.contains(at) {
                        self.labels.push((t.galley.text().to_owned(), at));
                    }
                }
            }
            for mesh in self.ctx.tessellate(out.shapes, out.pixels_per_point) {
                if let epaint::Primitive::Mesh(m) = mesh.primitive {
                    if let Some(i) = m.vertices.iter().position(|v| !v.pos.is_finite()) {
                        panic!(
                            "Non-finite visual geometry, mode {:?}, vertices {:?}",
                            self.app.book.pages[0]
                                .charts
                                .first()
                                .map(|c| c.options.mode),
                            &m.vertices[i.saturating_sub(3)..(i + 4).min(m.vertices.len())]
                        );
                    }
                }
            }
        }
        fn settle(&mut self) {
            for _ in 0..4 {
                self.draw(vec![], Modifiers::NONE);
            }
        }
        fn pos(&self, label: &str) -> Pos2 {
            self.labels
                .iter()
                .find(|(t, _)| t == label)
                .unwrap_or_else(|| panic!("{label} fehlt in {:?}", self.labels))
                .1
        }
        fn click(&mut self, label: &str, m: Modifiers) {
            let at = self.pos(label);
            self.draw(vec![Event::PointerMoved(at)], m);
            for pressed in [true, false] {
                self.draw(
                    vec![Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: m,
                    }],
                    m,
                );
            }
            self.settle();
        }
    }
    #[test]
    fn user_creates_calendar_through_the_model_view() {
        let mut s = Canvas::new();
        s.app.book.tables[0] = Arc::new(
            crate::import::parse("Shop", "Datum;Ort;Wert\n29.02.2024;A;1\n30.03.2024;B;3").unwrap(),
        );
        s.app.show(4);
        s.settle();
        s.click("Kalender und berechnete Tabellen", Modifiers::NONE);
        for _ in 0..4 {
            s.settle();
        }
        s.click("Kalender verknüpfen", Modifiers::NONE);
        assert_eq!(s.app.book.tables.len(), 2);
        assert_eq!(s.app.book.tables[1].rows.len(), 366);
        assert_eq!(s.app.book.links.len(), 1);
        s.app.undo(false);
        s.settle();
        assert_eq!(s.app.book.tables.len(), 1);
        assert!(s.app.book.links.is_empty());
    }
    #[test]
    fn user_selects_key_suggestion_and_changes_filter_direction() {
        let mut s = Canvas::new();
        s.app
            .book
            .add(crate::import::parse("Orte", "Ort;Region\nA;West\nB;Ost").unwrap());
        s.app.link.from = 1;
        s.app.link.to = 0;
        s.app.link.foreign = 1;
        s.app.show(4);
        s.settle();
        s.click("Passende Spalten vorschlagen", Modifiers::NONE);
        assert_eq!(s.app.link.foreign, 0);
        s.click("Beide Filterrichtungen", Modifiers::NONE);
        assert!(s.app.link.both);
        s.click("Beziehung erstellen", Modifiers::NONE);
        assert!(s.app.book.links[0].both);
        s.click("Inaktiv", Modifiers::NONE);
        s.click("Beziehung aktualisieren", Modifiers::NONE);
        assert!(s.app.book.links[0].inactive);
    }
    #[test]
    fn user_can_reopen_m_draft_from_the_report() {
        let mut s = Canvas::new();
        s.app.show(8);
        s.settle();
        s.click("M-Editor", Modifiers::NONE);
        s.click("Parameter und Quelltext im Bericht", Modifiers::NONE);
        for _ in 0..4 {
            s.settle();
        }
        s.click("Entwurf merken", Modifiers::NONE);
        let saved = serde_json::to_value(&s.app.book).unwrap();
        assert!(saved["queries"][0]["draft"]
            .as_str()
            .unwrap()
            .contains("CurrentTable"));
        s.click("Gespeicherte Skripte entfernen", Modifiers::NONE);
        assert!(serde_json::to_value(&s.app.book).unwrap()["queries"][0]["draft"].is_null());
    }
    #[test]
    fn model_measure_editor_inserts_a_related_measure() {
        let mut s = Canvas::new();
        s.app
            .book
            .add(crate::import::parse("Kurse", "Faktor;Ort\n2;A\n3;B").unwrap());
        s.app.book.links.push(crate::model::Link {
            from: 1,
            key: 1,
            to: 0,
            foreign: 0,
            ..Default::default()
        });
        s.app
            .book
            .set_measure(1, "Faktoren", "SUM([Faktor])")
            .unwrap();
        s.app.add_chart(Kind::Card, false);
        s.settle();
        s.click("Modellkennzahlen", Modifiers::NONE);
        s.click("z. B. Deckungsbeitrag", Modifiers::NONE);
        s.draw(vec![Event::Text("Verknüpft".into())], Modifiers::NONE);
        s.settle();
        s.click("optional", Modifiers::NONE);
        s.draw(vec![Event::Text("Vertrieb".into())], Modifiers::NONE);
        s.settle();
        s.click("Verknüpfte Tabellen", Modifiers::NONE);
        for _ in 0..4 {
            s.settle();
        }
        s.pos("RELATED");
        s.click("[Faktoren]", Modifiers::NONE);
        s.click("Prüfen", Modifiers::NONE);
        s.pos("Seitenwert · 5");
        s.click("Speichern und verwenden", Modifiers::NONE);
        assert_eq!(s.app.book.measures[1].expression, "'Kurse'[Faktoren]");
        assert_eq!(s.app.book.measures[1].folder, "Vertrieb");
        assert_eq!(
            s.app.book.formula_references(1, "Faktoren"),
            ["Absatz · [Verknüpft]"]
        );
        assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 5.);
    }
    #[test]
    fn measure_editor_inserts_and_applies_top_groups() {
        let mut s = Canvas::new();
        s.app.add_chart(Kind::Card, false);
        s.settle();
        s.click("Modellkennzahlen", Modifiers::NONE);
        s.click("z. B. Deckungsbeitrag", Modifiers::NONE);
        s.draw(vec![Event::Text("Spitze".into())], Modifiers::NONE);
        s.settle();
        s.click("Virtuelle Tabellen", Modifiers::NONE);
        for _ in 0..4 {
            s.settle();
        }
        s.click("Top-N-Summe", Modifiers::NONE);
        s.click("Prüfen", Modifiers::NONE);
        s.pos("Seitenwert · 50");
        s.click("Speichern und verwenden", Modifiers::NONE);
        assert!(s.app.book.measures[0]
            .expression
            .contains("SUMMARIZE('Absatz', [Ort]"));
        assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 50.);
    }
    #[test]
    fn model_measure_editor_previews_applies_and_undoes() {
        let mut s = Canvas::new();
        s.app.add_chart(Kind::Card, false);
        s.settle();
        s.click("Modellkennzahlen", Modifiers::NONE);
        s.click("z. B. Deckungsbeitrag", Modifiers::NONE);
        s.draw(vec![Event::Text("Umsatz".into())], Modifiers::NONE);
        s.settle();
        s.click("SUM", Modifiers::NONE);
        s.click("Prüfen", Modifiers::NONE);
        s.pos("Seitenwert · 90");
        s.click("Speichern und verwenden", Modifiers::NONE);
        assert_eq!(s.app.book.measures[0].name, "Umsatz");
        assert_eq!(s.app.book.pages[0].charts[0].options.measure, "[Umsatz]");
        s.app.undo(false);
        assert!(s.app.book.measures.is_empty());
    }
    #[test]
    fn slicer_click_keeps_other_choices_visible_and_restores_totals() {
        let mut s = Canvas::new();
        s.click("Datenschnitt", Modifiers::NONE);
        assert_eq!(s.app.book.pages[0].charts[0].options.mode, SLICER);
        s.app.add_chart(Kind::Card, false);
        s.settle();
        s.click("B", Modifiers::NONE);
        assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 50.);
        s.click("A", Modifiers::NONE);
        assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 40.);
        s.click("A", Modifiers::NONE);
        assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 90.);
    }
    #[test]
    fn date_drill_and_shift_click_open_filtered_rows() {
        let mut s = Canvas::new();
        s.app.add_chart(Kind::Table, false);
        let c = &mut s.app.book.pages[0].charts[0];
        c.x = Some(3);
        c.options.period = 1;
        s.settle();
        s.click("2026", Modifiers::CTRL);
        assert_eq!(s.app.book.pages[0].charts[0].options.period, 2);
        assert_eq!(
            s.app.series[0].as_ref().unwrap(),
            &[("2026 Q1".into(), 40.)]
        );
        s.click("Zur Jahresübersicht", Modifiers::NONE);
        assert!(s.app.book.pages[0].filters.is_empty());
        assert_eq!(s.app.series[0].as_ref().unwrap().len(), 2);
        s.click("2025", Modifiers::SHIFT);
        assert_eq!(s.app.view, 5);
        assert_eq!(s.app.book.masks(0)[0], [false, false, true]);
        s.click("Zum Bericht", Modifiers::NONE);
        s.click("Alle Filter löschen", Modifiers::NONE);
        assert!(s.app.book.pages[0].filters.is_empty());
    }
    #[test]
    fn advanced_visual_selector_and_gauge_target_are_reachable() {
        let mut s = Canvas::new();
        s.click("Gestapelt", Modifiers::NONE);
        assert_eq!(s.app.book.pages[0].charts[0].options.mode, STACKED);
        assert_eq!(s.app.analyses[0].matrix.len(), 2);
        let detail = s.app.book.pages[0].charts[0].options.detail;
        s.click("100 %", Modifiers::NONE);
        assert_eq!(s.app.book.pages[0].charts[0].options.mode, STACKED_PERCENT);
        assert_eq!(s.app.book.pages[0].charts[0].options.detail, detail);
        s.click("Wasserfall", Modifiers::NONE);
        assert_eq!(s.app.book.pages[0].charts[0].options.mode, WATERFALL);
        s.click("Tacho", Modifiers::NONE);
        assert_eq!(s.app.analyses[0].total, Some(90.));
        assert_eq!(s.app.book.pages[0].charts[0].options.target, None);
        assert!(s.labels.iter().all(|(s, _)| !s.starts_with("Ziel ")));
        s.click("Zielwert", Modifiers::NONE);
        assert_eq!(s.app.book.pages[0].charts[0].options.target, Some(100.));
        s.click("100.0", Modifiers::NONE);
        s.draw(vec![Event::Text("85,25".into())], Modifiers::NONE);
        s.settle();
        s.click("KPI", Modifiers::NONE);
        assert_eq!(s.app.book.pages[0].charts[0].options.mode, KPI);
        assert_eq!(s.app.book.pages[0].charts[0].options.target, Some(85.25));
        assert_eq!(s.app.series[0].as_ref().unwrap().last().unwrap().1, 50.);
        s.app.undo(false);
        s.settle();
        assert_eq!(s.app.book.pages[0].charts[0].options.mode, GAUGE);
        let saved: Book =
            serde_json::from_slice(&serde_json::to_vec(&s.app.book).unwrap()).unwrap();
        assert_eq!(saved.pages[0].charts[0].options.target, Some(85.25));
        s.click("Zielwert", Modifiers::NONE);
        assert_eq!(s.app.book.pages[0].charts[0].options.target, None);
        assert!(s.labels.iter().all(|(s, _)| !s.starts_with("Ziel ")));
    }
    #[test]
    fn extra_visuals_are_exposed_and_render_real_data() {
        let mut s = Canvas::new();
        s.click("Matrix", Modifiers::NONE);
        assert_eq!(s.app.analyses[0].matrix.len(), 2);
        s.click("Kombi", Modifiers::NONE);
        assert_eq!(s.app.analyses[0].line, [Some(25.), Some(45.)]);
        s.click("Karte", Modifiers::NONE);
        assert_eq!(s.app.analyses[0].coords.len(), 3);
        s.app.book.validate().unwrap();
    }
    #[test]
    fn dragging_a_field_creates_chart_on_empty_report() {
        let mut s = Canvas::new();
        let source = s.pos("≡");
        let target = s.app.canvas.unwrap().center() - vec2(60., 60.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        s.draw(vec![Event::PointerMoved(source)], Modifiers::NONE);
        s.draw(vec![button(source, true)], Modifiers::NONE);
        for i in 1..=6 {
            s.draw(
                vec![Event::PointerMoved(
                    source + (target - source) * (i as f32 / 6.),
                )],
                Modifiers::NONE,
            );
        }
        s.draw(vec![button(target, false)], Modifiers::NONE);
        s.settle();
        assert_eq!(s.app.book.pages[0].charts.len(), 1);
        assert_eq!(s.app.series[0].as_ref().unwrap()[0], ("A".into(), 40.));
    }
}

#[test]
fn dashboard_quarter_million_rows_reuses_typed_columns_and_invalidates_edits() {
    clear_column_cache();
    let mut b = Book::default();
    let rows = (0..250_000)
        .map(|i| {
            vec![
                (i % 100).to_string(),
                (i % 10).to_string(),
                "1,50".into(),
                (i % 3).to_string(),
            ]
        })
        .collect();
    b.add(Table {
        name: "Fakten".into(),
        columns: vec![
            "Gruppe".into(),
            "Menge".into(),
            "Preis".into(),
            "Region".into(),
        ],
        rows,
    });
    let mut c = Chart::new(Kind::Card, 0, Some(&b.tables[0]), 0);
    c.options.measure = "(SUM([Menge])+SUM([Preis]))/COUNTROWS()".into();
    let start = std::time::Instant::now();
    assert_eq!(b.series(&c, &b.masks(0))[0].1, 6.);
    let first = start.elapsed();
    assert_eq!(column_cache::size(), (2, 500_000));
    let original = column_cache::column(&b.tables[0], 1).unwrap();
    b.pages[0].filters.push(Filter {
        table: 0,
        col: 1,
        op: 2,
        term: "4".into(),
    });
    let start = std::time::Instant::now();
    for _ in 0..5 {
        let masks = b.masks(0);
        assert_eq!(b.series(&c, &masks)[0].1, 8.5);
    }
    let warm = start.elapsed() / 5;
    assert!(Arc::ptr_eq(
        &original,
        &column_cache::column(&b.tables[0], 1).unwrap()
    ));
    c.kind = Kind::Column;
    c.x = Some(0);
    let start = std::time::Instant::now();
    let s = b.series(&c, &b.masks(0));
    assert_eq!(s.len(), 50);
    assert_eq!(s[0], ("5".into(), 6.5));
    eprintln!("250k x 4: cold card {first:?}, warm filtered card {warm:?}, warm grouped filtered visual {:?}",start.elapsed());
    Arc::make_mut(&mut b.tables[0]).rows[5][1] = "".into();
    let masks = b.masks(0);
    assert!(!masks[0][5]);
    let current = column_cache::column(&b.tables[0], 1).unwrap();
    assert!(!Arc::ptr_eq(&current, &original));
    assert!(current[5].is_nan());
    assert_eq!(column_cache::size(), (1, 250_000));
    clear_column_cache();
    assert_eq!(column_cache::size(), (0, 0));
}

#[test]
fn wide_table_cache_evicts_old_columns_and_releases_dropped_tables() {
    clear_column_cache();
    let t = Arc::new(Table {
        name: "Breit".into(),
        columns: (0..34).map(|i| i.to_string()).collect(),
        rows: vec![vec!["123,4".into(); 34]; 1024],
    });
    let weak = Arc::downgrade(&t);
    let initial = column_cache::column(&t, 0).unwrap();
    for i in 1..34 {
        assert_eq!(column_cache::column(&t, i).unwrap()[0], 123.4);
    }
    assert_eq!(column_cache::size(), (32, 32 * 1024));
    assert!(!Arc::ptr_eq(
        &initial,
        &column_cache::column(&t, 0).unwrap()
    ));
    drop(t);
    assert!(weak.upgrade().is_none());
    clear_column_cache();
}

#[test]
fn cached_filter_masks_match_unbuffered_parsing_including_blanks() {
    clear_column_cache();
    let rows = (0..1_024)
        .map(|i| {
            let value = [
                "1,25",
                "1.25",
                "125%",
                "12,5",
                "1.250,00 €",
                "1.25 $",
                "",
                "NaN",
                "Nord",
                "-12,5",
            ][i % 10];
            vec![i.to_string(), value.to_owned()]
        })
        .collect();
    let mut book = Book::default();
    book.add(Table {
        name: "Zahlen".into(),
        columns: vec!["Nr".into(), "Betrag".into()],
        rows,
    });
    for op in [2, 3, 11, 12] {
        let filter = Filter {
            table: 0,
            col: 1,
            op,
            term: "1,25".into(),
        };
        let raw: Vec<_> = book.tables[0]
            .rows
            .iter()
            .map(|r| filter.matches(&r[1]))
            .collect();
        book.pages[0].filters = vec![filter];
        assert_eq!(book.masks(0)[0], raw);
    }
    book.pages[0].filters.clear();
    let mut c = Chart::new(Kind::Column, 0, Some(&book.tables[0]), 0);
    c.x = Some(0);
    c.options.measure = "COUNT([Betrag])".into();
    let series = book.series(&c, &book.masks(0));
    assert_eq!(series.len(), 1024);
    assert_eq!(series[0], ("0".into(), 1.));
    assert_eq!(series[6], ("6".into(), 0.));
    assert_eq!(series[7], ("7".into(), 0.));
    assert_eq!(series[1023], ("1023".into(), 1.));
    clear_column_cache();
}

#[test]
fn explicit_grid_has_no_overlapping_visuals() {
    let (mut b, c) = report(Kind::Bar);
    for count in [2, 3, 5, 9, 16, 50, 80] {
        b.pages[0].charts = vec![c.clone(); count];
        b.pages[0].arrange();
        b.validate().unwrap();
        for (i, c) in b.pages[0].charts.iter().enumerate() {
            let [x, y, w, h] = c.bounds;
            for other in &b.pages[0].charts[..i] {
                let [a, b, u, v] = other.bounds;
                assert!(x + w <= a || a + u <= x || y + h <= b || b + v <= y);
            }
        }
    }
}

#[test]
fn blank_context_measures_export_no_rows_but_bad_formulas_still_fail() {
    for kind in [Kind::Card, Kind::Bar] {
        let (b, mut c) = report(kind);
        c.options.measure = "IF(1=0, SUM([Wert]), BLANK())".into();
        assert!(b.result_table(&c, &b.masks(0)).unwrap().rows.is_empty());
        c.options.measure = "SUM([Missing])".into();
        assert!(b.result_table(&c, &b.masks(0)).is_err());
    }
}

#[test]
fn advanced_columns_preserve_sparse_cells_and_use_segment_totals() {
    let (b, mut c) = report(Kind::Column);
    c.options.detail = Some(4);
    c.options.measure = "AVERAGE([Wert])".into();
    for mode in [STACKED, STACKED_PERCENT] {
        c.options.mode = mode;
        let (data, view) = b.analyse(&c, &b.masks(0));
        assert_eq!(view.error, None);
        assert_eq!(view.headers, ["X", "Y"]);
        assert_eq!(data, [("A".into(), 40.), ("B".into(), 50.)]);
        assert_eq!(
            view.matrix,
            [vec![Some(10.), Some(30.)], vec![Some(50.), None]]
        );
        let t = b.result_table(&c, &b.masks(0)).unwrap();
        assert_eq!(t.rows[0], ["A", "10", "30", "40"]);
        assert_eq!(t.rows[1], ["B", "50", "", "50"]);
        c.order = 1;
        let t = b.result_table(&c, &b.masks(0)).unwrap();
        assert_eq!(t.rows[0], ["B", "50", "", "50"]);
        c.order = 0;
    }
    c.options.mode = MATRIX;
    assert_eq!(b.result_table(&c, &b.masks(0)).unwrap().rows[0][3], "20");
}

#[test]
fn advanced_stack_tracks_filters_and_validates_legend_and_signs() {
    let (mut b, mut c) = report(Kind::Column);
    c.options.mode = STACKED;
    c.options.measure = "SUM([Wert]) - 20".into();
    assert!(b.analyse(&c, &b.masks(0)).1.error.is_some());
    c.options.detail = Some(4);
    let (values, m) = b.analyse(&c, &b.masks(0));
    assert_eq!(values[0].1, 0.);
    assert_eq!(m.matrix[0], [Some(-10.), Some(10.)]);
    c.options.mode = STACKED_PERCENT;
    assert!(b.analyse(&c, &b.masks(0)).1.error.is_some());
    b.pages[0].filters.push(c.axis_filter("B".into()).unwrap());
    let t = b.result_table(&c, &b.masks(0)).unwrap();
    assert_eq!(t.rows[0], ["B", "30", "30"]);
    b.pages[0].filters.clear();
    c.options.measure.clear();
    let t = Arc::make_mut(&mut b.tables[0]);
    for i in 0..11 {
        let mut row = t.rows[0].clone();
        row[4] = format!("Serie {i}");
        t.rows.push(row);
    }
    assert!(b.analyse(&c, &b.masks(0)).1.error.is_some());
    c.options.mode = MATRIX;
    assert_eq!(b.analyse(&c, &b.masks(0)).1.headers.len(), 13);
}

#[test]
fn advanced_gauge_uses_card_filter_context_and_persists_optional_target() {
    let (mut b, mut c) = report(Kind::Card);
    let legacy: ChartOptions = serde_json::from_str("{}").unwrap();
    assert_eq!(legacy.target, None);
    b.pages[0].filters.push(c.axis_filter("A".into()).unwrap());
    c.options.mode = GAUGE;
    c.options.target = Some(-21.75);
    assert!(c.axis_filter("Gesamt".into()).is_none());
    c.x = None;
    c.agg = 1;
    let (data, view) = b.analyse(&c, &b.masks(0));
    assert_eq!(view.total, Some(20.));
    assert_eq!(data.len(), 1);
    b.pages[0].charts.push(c);
    b.validate().unwrap();
    let mut other: Book = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
    assert_eq!(other.pages[0].charts[0].options.target, Some(-21.75));
    other.pages[0].charts[0].options.target = Some(f64::INFINITY);
    assert!(other.validate().is_err());
}

#[test]
fn advanced_kpi_keeps_chronological_periods_even_after_visual_conversion() {
    let (mut b, mut c) = report(Kind::Line);
    c.x = Some(3);
    c.options.mode = KPI;
    c.options.period = 3;
    c.order = 2;
    let data = b.series(&c, &b.masks(0));
    assert_eq!(
        data,
        [
            ("2025-11".into(), 50.),
            ("2026-01".into(), 30.),
            ("2026-02".into(), 10.)
        ]
    );
    b.pages[0]
        .filters
        .push(c.axis_filter(data[2].0.clone()).unwrap());
    assert_eq!(b.series(&c, &b.masks(0)), data[2..]);
}

#[test]
fn advanced_waterfall_sorts_signed_changes_and_rejects_running_overflow() {
    let (b, mut c) = report(Kind::Column);
    c.options.mode = WATERFALL;
    c.options.measure = "SUM([Wert])-45".into();
    c.order = 1;
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("B".into(), 5.), ("A".into(), -5.)]
    );
    c.options.measure = "MAX([Wert])".into();
    let mut b = Book::default();
    b.add(Table {
        name: "Test".into(),
        columns: vec!["Ort".into(), "Wert".into()],
        rows: vec![
            vec!["A".into(), "1e308".into()],
            vec!["B".into(), "1e308".into()],
        ],
    });
    assert_eq!(
        b.analyse(&c, &b.masks(0)).1.error.as_deref(),
        Some(crate::locale::tr(
            "Zahlenbereich überschritten",
            "Numeric overflow"
        ))
    );
}
