//! Regression coverage for real report controls, pointer events and visible values.
use super::*;

fn field(s: &Session, label: &str) -> Pos2 {
    s.labels
        .iter()
        .find(|(t, p)| t == label && p.x > 1240.)
        .unwrap_or_else(|| panic!("Missing field {label}: {:?}", s.labels))
        .1
}
fn drag(s: &mut Session, label: &str, to: Pos2) {
    let source = field(s, label);
    let at = s
        .labels
        .iter()
        .find(|(t, p)| t == "≡" && (p.y - source.y).abs() < 2.)
        .unwrap()
        .1;
    s.input(vec![Event::PointerMoved(at)]);
    s.press(at, true);
    s.input(vec![Event::PointerMoved(at - vec2(16., 0.))]);
    s.input(vec![Event::PointerMoved(to)]);
    s.press(to, false);
    s.settle();
}

#[test]
fn covered_chart_does_not_filter_under_text() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Table, false);
    s.settle();
    let at = s.find("B");
    s.app.add_chart(Kind::Text, false);
    let p = &mut s.app.book.pages[0];
    p.charts[1].bounds = p.charts[0].bounds;
    p.charts[1].title = "Panel".into();
    s.settle();
    s.click(at);
    assert_eq!(s.app.selected, Some(1));
    assert!(s.app.book.pages[0].filters.is_empty());
    s.app.remove_chart();
    s.settle();
    s.click(at);
    assert_eq!(s.app.book.pages[0].filters[0].term, "B");
}

#[test]
fn field_checkbox_on_card_changes_the_metric_instead_of_hidden_axis() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Card, false);
    s.settle();
    s.click(field(&s, "Ort"));
    assert_eq!(s.app.book.pages[0].charts[0].y, Some(0));
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 3.);
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 20.);
    s.key(Key::Y, Modifiers::CTRL);
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 3.);
}

#[test]
fn dragged_category_and_checked_category_have_identical_bindings() {
    let mut s = Session::start(1440., 900.);
    s.import();
    let pos = s.app.canvas.unwrap().center() + vec2(120., 120.);
    drag(&mut s, "Ort", pos);
    assert_eq!(s.app.book.pages[0].charts.len(), 1);
    let dragged = s.app.series[0].clone().unwrap();
    s.app.remove_chart();
    s.settle();
    s.click(field(&s, "Ort"));
    assert_eq!(dragged, s.app.series[0].clone().unwrap());
    assert_eq!(dragged, [("A".into(), 15.), ("B".into(), 5.)]);
}

#[test]
fn table_page_navigation_filters_exact_row_and_clears_after_reduction() {
    let mut s = Session::start(1440., 900.);
    s.app.book.add(Table {
        name: "Sales".into(),
        columns: vec!["City".into(), "Value".into()],
        rows: (1..=35)
            .map(|i| vec![format!("City-{i:02}"), i.to_string()])
            .collect(),
    });
    s.app.add_chart(Kind::Table, false);
    s.settle();
    s.find("City-01");
    s.named("›");
    assert!(!s.labels.iter().any(|(t, _)| t == "City-01"));
    let city = s
        .labels
        .iter()
        .find(|(t, _)| t.starts_with("City-"))
        .unwrap()
        .0
        .clone();
    s.named(&city);
    assert_eq!(s.app.book.pages[0].filters[0].term, city);
    s.named("Alle Filter löschen");
    s.find("City-01");
}

#[test]
fn invalid_filter_does_not_hide_report() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Card, false);
    s.app.filters_open = true;
    s.app.filter = Filter {
        op: 2,
        col: 1,
        term: "12A".into(),
        ..Default::default()
    };
    s.settle();
    s.named("Filter hinzufügen");
    assert!(s.app.book.pages[0].filters.is_empty());
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 20.);
}

#[test]
fn dragged_numeric_legend_preserves_metric_and_filters_across_pages() {
    let mut s = Session::start(1440., 900.);
    s.app
        .book
        .add(import::parse("Vertrieb", "Monat;Umsatz;ID\nJan;22;1\nJan;42;2\nFeb;50;2").unwrap());
    s.app.add_chart(Kind::Column, false);
    s.app.book.pages[0].charts[0].options.mode = STACKED;
    s.settle();
    let area = s.app.canvas.unwrap();
    drag(&mut s, "Σ  ID", area.min + area.size() * vec2(0.25, 0.2));
    let c = &s.app.book.pages[0].charts[0];
    assert_eq!((c.x, c.y, c.options.detail), (Some(0), Some(1), Some(2)));
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 64.);
    s.app.add_page(true);
    s.settle();
    let area = s.app.canvas.unwrap();
    s.click(area.min + area.size() * vec2(0.25, 0.06));
    s.click(field(&s, "Σ  ID"));
    assert!(s.app.book.pages[1].charts[0].options.detail.is_none());
    assert_eq!(s.app.book.pages[0].charts[0].options.detail, Some(2));
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.book.pages[1].charts[0].options.detail, Some(2));
    s.key(Key::Delete, Modifiers::NONE);
    assert!(s.app.book.pages[1].charts.is_empty());
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.series[0].as_ref().unwrap()[1].1, 50.);
}

#[test]
fn slicer_checkbox_uses_only_visible_axis() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Table, false);
    s.app.book.pages[0].charts[0].options.mode = SLICER;
    s.settle();
    s.click(field(&s, "Σ  Wert"));
    assert_eq!(s.app.book.pages[0].charts[0].x, Some(1));
    assert_eq!(s.app.series[0].as_ref().unwrap()[0], ("10".to_owned(), 1.));
    s.named("5");
    assert_eq!(s.app.book.pages[0].filters[0].col, 1);
    assert_eq!(s.app.book.masks(0)[0], [false, true, true]);
    s.key(Key::Z, Modifiers::CTRL);
    assert!(s.app.book.pages[0].filters.is_empty());
}

#[test]
fn invalid_calendar_filters_retain_context_and_duplicate_filters_are_ignored() {
    let mut s = Session::start(1440., 900.);
    s.app
        .book
        .add(import::parse("Monate", "Datum;Zahl\n2024-02-29;7\n2025-03-01;42").unwrap());
    s.app.add_chart(Kind::Card, false);
    s.app.filters_open = true;
    for (op, term) in [
        (7, "24"),
        (8, "2024 Q9"),
        (9, "2024-13"),
        (10, "2025-02-29"),
    ] {
        s.app.filter = Filter {
            op,
            term: term.into(),
            ..Default::default()
        };
        s.settle();
        s.named("Filter hinzufügen");
        assert!(s.app.dialog == Dialog::Error && s.app.book.pages[0].filters.is_empty());
        s.key(Key::Escape, Modifiers::NONE);
    }
    for _ in 0..2 {
        s.app.filter = Filter {
            op: 8,
            term: "2024 Q1".into(),
            ..Default::default()
        };
        s.settle();
        s.named("Filter hinzufügen");
        assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 7.);
        assert_eq!(s.app.book.pages[0].filters.len(), 1);
    }
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 49.);
}

#[test]
fn local_bookmarks_remain_bound_after_deleting_unrelated_fields_and_tables() {
    let mut s = Session::start(1440., 900.);
    s.app
        .book
        .add(import::parse("Other", "N;K\nunused;0").unwrap());
    s.app
        .book
        .add(import::parse("Dimension", "Unused;City;Code\nx;Dortmund;1\ny;Essen;2").unwrap());
    s.app
        .book
        .add(import::parse("Values", "Key;Price\n1;10\n2;25").unwrap());
    s.app.book.links.push(model::Link {
        from: 1,
        key: 2,
        to: 2,
        foreign: 0,
        ..Default::default()
    });
    s.app.tab = 2;
    s.app.add_chart(Kind::Table, false);
    let p = &mut s.app.book.pages[0];
    let c = &mut p.charts[0];
    c.x = Some(1);
    c.y = Some(1);
    c.options.dimension = Some(1);
    p.filters = vec![Filter {
        table: 1,
        col: 1,
        term: "Essen".into(),
        op: 0,
    }];
    s.app.filters_open = true;
    s.app.bookmark_name = "Ruhrgebiet".into();
    s.settle();
    s.named("Filterauswahl speichern");
    s.named("Alle Filter löschen");
    s.app.add_page(true);
    s.app.mark();
    s.app.book.remove_column(1, 0);
    s.app.book.delete_table(0);
    let encoded = workspace::encode(&s.app.book, "").unwrap();
    s.app.book = serde_json::from_slice(&encoded).unwrap();
    s.app.book.validate().unwrap();
    s.settle();
    s.named("Ruhrgebiet");
    assert_eq!(
        s.app.series[0].as_ref().unwrap(),
        &[("Essen".to_owned(), 25.)]
    );
    assert!(s.app.book.pages[0].filters.is_empty());
    s.app.transfer_filters(0);
    s.settle();
    assert_eq!(
        s.app.series[0].as_ref().unwrap(),
        &[("Essen".to_owned(), 25.)]
    );
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.series[0].as_ref().unwrap().len(), 2);
    assert_eq!(s.app.book.pages[1].filters.len(), 1);
}

#[test]
fn oversized_multibyte_formula_cannot_make_report_unsaveable() {
    let mut s = Session::start(1440., 1240.);
    s.import();
    s.app.add_chart(Kind::Card, false);
    let formula = "SUM([Wert])";
    s.app.book.pages[0].charts[0].options.measure = formula.into();
    s.settle();
    let at = s
        .labels
        .iter()
        .find(|(t, p)| t == formula && p.x > 1000.)
        .unwrap()
        .1;
    s.click(at);
    s.input(vec![Event::Paste("ü".repeat(2200))]);
    s.settle();
    assert!(s.app.dialog == Dialog::Error);
    assert_eq!(s.app.book.pages[0].charts[0].options.measure, formula);
    s.app.book.validate().unwrap();
    workspace::encode(&s.app.book, "").unwrap();
}

#[test]
fn different_visuals_page_back_and_forth_without_changing_filters() {
    let mut s = Session::start(1440., 900.);
    s.app.book.add(Table {
        name: "Orders".into(),
        columns: vec!["Site".into(), "Value".into(), "Cost".into()],
        rows: (1..=1000)
            .map(|i| vec![format!("P{i}"), i.to_string(), (i * 2).to_string()])
            .collect(),
    });
    for (kind, mode) in [
        (Kind::Bar, 0),
        (Kind::Funnel, 0),
        (Kind::Line, 0),
        (Kind::Area, 0),
        (Kind::Column, 0),
        (Kind::Column, COMBO),
        (Kind::Table, SLICER),
    ] {
        s.app.add_chart(kind, true);
        let c = &mut s.app.book.pages[0].charts[0];
        c.options.mode = mode;
        if mode == COMBO {
            c.options.detail = Some(2);
        }
        s.settle();
        let first = s
            .labels
            .iter()
            .find(|(t, _)| t.contains("1 / "))
            .unwrap()
            .0
            .clone();
        s.named("›");
        assert!(s
            .labels
            .iter()
            .any(|(t, _)| t == &first.replace("1 / ", "2 / ")));
        s.named("‹");
        s.find(&first);
        assert!(s.app.book.pages[0].filters.is_empty());
    }
}

#[test]
fn canvas_marquee_group_drag_and_history_work_on_actual_widgets() {
    let mut s = Session::start(1440., 900.);
    s.import();
    for _ in 0..2 {
        s.app.add_chart(Kind::Column, false);
    }
    s.app.book.pages[0].charts[0].bounds = [0.1, 0.2, 0.25, 0.32];
    s.app.book.pages[0].charts[1].bounds = [0.5, 0.2, 0.25, 0.32];
    s.settle();
    let page = s.app.canvas.unwrap();
    let point = |x, y| page.min + page.size() * vec2(x, y);
    let sweep = |s: &mut Session, a: Pos2, b: Pos2| {
        s.input(vec![Event::PointerMoved(a)]);
        s.press(a, true);
        s.input(vec![Event::PointerMoved(a.lerp(b, 0.3))]);
        s.input(vec![Event::PointerMoved(b)]);
        s.press(b, false);
        s.settle();
    };
    sweep(&mut s, point(0.02, 0.08), point(0.9, 0.7));
    assert!(s.app.on_canvas(0) && s.app.on_canvas(1));
    s.key(Key::G, Modifiers::CTRL);
    let g = s.app.book.pages[0].charts[0].design.group;
    assert_ne!(g, 0);
    assert_eq!(s.app.book.pages[0].charts[1].design.group, g);
    sweep(&mut s, point(0.15, 0.22), point(0.22, 0.37));
    for (i, c) in s.app.book.pages[0].charts.iter().enumerate() {
        assert!(
            (c.bounds[0] - 0.17 - i as f32 * 0.4).abs() < 0.004,
            "{:?}",
            c.bounds
        );
        assert!((c.bounds[1] - 0.35).abs() < 0.004);
    }
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.book.pages[0].charts[0].bounds[0], 0.1);
    s.key(Key::A, Modifiers::CTRL);
    s.key(Key::G, Modifiers::CTRL | Modifiers::SHIFT);
    assert_eq!(s.app.book.pages[0].charts[1].design.group, 0);
    s.key(Key::L, Modifiers::CTRL);
    s.find("Gruppieren");
    s.named("Gruppieren");
    assert_ne!(s.app.book.pages[0].charts[1].design.group, 0);
}

#[test]
fn canvas_click_filter_sync_and_viewer_reset_do_not_write_report() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Table, false);
    s.app.book.pages[0].charts[0].design.sync = true;
    s.app.add_page(true);
    s.app.switch_page(0);
    s.settle();
    s.named("B");
    assert!(s
        .app
        .book
        .pages
        .iter()
        .all(|p| p.filters.len() == 1 && p.filters[0].term == "B"));
    s.key(Key::Z, Modifiers::CTRL);
    assert!(s.app.book.pages.iter().all(|p| p.filters.is_empty()));
    s.app.dirty = false;
    let count = s.app.history.len();
    s.app.start_viewer();
    s.settle();
    s.named("A");
    assert!(s
        .app
        .book
        .pages
        .iter()
        .all(|p| p.filters.len() == 1 && p.filters[0].term == "A"));
    assert!(!s.app.dirty);
    assert_eq!(s.app.history.len(), count);
    s.key(Key::Escape, Modifiers::NONE);
    assert!(s.app.book.pages.iter().all(|p| p.filters.is_empty()));
}
#[test]
fn viewer_drillthrough_and_page_buttons_navigate_by_name() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Table, false);
    s.app.add_page(false);
    s.app.add_chart(Kind::Text, false);
    s.app.book.pages[0].name = "Overview".into();
    s.app.book.pages[1].name = "Detail".into();
    s.app.book.pages[0].charts[0].design.target_page = "Detail".into();
    s.app.book.pages[1].charts[0].design.target_page = "Overview".into();
    s.app.book.pages[1].charts[0].title = "Back {page} {filter}".into();
    s.app.switch_page(0);
    s.app.start_viewer();
    s.settle();
    s.named("B");
    assert_eq!(s.app.page, 1);
    s.named("Back Detail B");
    assert_eq!(s.app.page, 0);
    s.key(Key::Escape, Modifiers::NONE);
    assert!(s.app.book.pages[1].filters.is_empty());
}
#[test]
fn canvas_heat_map_selects_correct_key_and_hidden_layer_does_not_intercept() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Column, false);
    s.app.book.pages[0].charts[0].design.style = 3;
    s.app.add_chart(Kind::Text, false);
    let page = &mut s.app.book.pages[0];
    page.charts[1].bounds = page.charts[0].bounds;
    page.charts[1].title = "Hidden".into();
    page.charts[1].design.hidden = true;
    s.settle();
    assert!(!s
        .labels
        .iter()
        .any(|(t, p)| t == "Hidden" && s.app.canvas.unwrap().contains(*p)));
    s.named("B");
    assert_eq!(s.app.book.pages[0].filters[0].term, "B");
}

#[test]
fn scenario_slicer_changes_card_on_real_click_and_undo() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Card, false);
    s.app.add_scenario(0).unwrap();
    s.settle();
    let at = s.find("10");
    s.click(at);
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 22.);
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 20.);
}
#[test]
fn viewer_switches_metric_temporarily_and_keeps_number_format() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app
        .book
        .set_measure(0, "Bestwert", "MAX([Wert])")
        .unwrap();
    s.app.add_chart(Kind::Card, false);
    let design = &mut s.app.book.pages[0].charts[0].design;
    design.switch_metric = true;
    design.format = 2;
    design.decimals = 2;
    s.app.start_viewer();
    s.settle();
    s.find("20,00 €");
    s.named("Σ");
    s.named("Bestwert");
    s.find("10,00 €");
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 10.);
    s.key(Key::Escape, Modifiers::NONE);
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 20.);
    s.find("20,00 €");
}

#[test]
fn filter_search_selects_original_case_and_handles_empty_results() {
    let mut s = Session::start(1440., 900.);
    s.app
        .book
        .add(import::parse("T", "Ort;Wert\nMünchen;7\nKöln;5\nBerlin;3").unwrap());
    s.app.add_chart(Kind::Card, false);
    s.app.filters_open = true;
    s.app.filter.term = "no such city".into();
    s.settle();
    s.named("Werte suchen");
    s.find("Keine Treffer");
    s.app.filter.term = "Ün".into();
    s.settle();
    s.named("München");
    s.named("Filter hinzufügen");
    assert_eq!(s.app.book.pages[0].filters[0].term, "München");
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 7.);
}

#[test]
fn gallery_settings_and_histogram_are_reachable_in_de_and_en() {
    for (english, w, h) in [(false, 1366., 768.), (true, 600., 400.)] {
        let mut s = Session::start(w, h);
        s.app.hub.settings.english = english;
        s.import();
        s.named(if english {
            "More charts"
        } else {
            "Weitere Diagramme"
        });
        s.named(if english { "Histogram" } else { "Histogramm" });
        assert_eq!(s.app.book.pages[0].charts[0].design.style, 1);

        s.key(Key::L, Modifiers::CTRL);
        s.find(if english {
            "Layout and layers"
        } else {
            "Layout und Ebenen"
        });
    }
}

#[test]
fn filter_targets_respect_manual_filters_and_persist_after_reordering() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Table, false);
    s.app.add_chart(Kind::Card, false);
    s.app.add_chart(Kind::Card, false);
    s.app.book.pages[0].set_target(0, 1, false);
    s.app.book.pages[0].charts[1].title = "{table} · {metric}".into();
    s.app.book.pages[0].charts.swap(1, 2);
    s.settle();
    s.find("Test · Wert");
    s.named("B");
    assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 5.);
    assert_eq!(s.app.series[2].as_ref().unwrap()[0].1, 20.);
    let b: Book = serde_json::from_slice(&serde_json::to_vec(&s.app.book).unwrap()).unwrap();
    let rows = |m: &[Vec<bool>]| {
        b.result_table_page(&b.pages[0].charts[2], m, Some(0))
            .unwrap()
            .rows[0][1]
            .clone()
    };
    assert_eq!(rows(&b.masks(0)), "20");
    assert_eq!(rows(&[vec![true, false, false]]), "10");
    s.named("Alle Filter löschen");
    s.app.filters_open = true;
    s.app.filter.term = "B".into();
    s.settle();
    s.named("Filter hinzufügen");
    assert_eq!(s.app.series[2].as_ref().unwrap()[0].1, 5.);
}

#[test]
fn offline_map_layers_use_local_points_and_preserve_geographic_values() {
    let mut s = Session::start(1440., 900.);
    s.app
        .book
        .add(import::parse("Orte", "Lon;Lat\n8.6;49.1\n11.7;48.1\n8.6;49.1").unwrap());
    s.app.add_chart(Kind::Scatter, false);
    let c = &mut s.app.book.pages[0].charts[0];
    c.options.mode = GEO;
    c.x = Some(0);
    c.y = Some(1);
    for mode in 0..6 {
        for layer in 0..3 {
            let style = &mut s.app.book.pages[0].charts[0].design.map;
            style.view = mode;
            style.layer = layer;
            style.night = mode % 2 == 1;
            style.no_grid = mode == 3;
            style.no_land = mode == 4;
            style.radius = 12;
            s.input(vec![]);
            assert_eq!(
                s.app.analyses[0].coords,
                [(8.6, 49.1), (11.7, 48.1), (8.6, 49.1)]
            );
            s.app.book.validate().unwrap();
        }
    }
    s.app.book.pages[0].charts[0].design.map.radius = 255;
    assert!(s.app.book.validate().is_err());
}

#[test]
fn replacing_a_clicked_axis_never_exempts_unrelated_manual_filters() {
    for drag_axis in [false, true] {
        let mut s = Session::start(1440., 900.);
        s.app.book.add(
            import::parse("Sales", "Ort;Umsatz;Region\nA;10;Nord\nA;5;Süd\nB;8;Nord").unwrap(),
        );
        s.app.add_chart(Kind::Table, false);
        s.app.add_chart(Kind::Card, false);
        s.app.book.pages[0].set_target(0, 1, false);
        s.app.filters_open = true;
        s.app.filter.col = 2;
        s.app.filter.term = "Nord".into();
        s.settle();
        s.named("Filter hinzufügen");
        s.named("A");
        assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 18.);
        assert_eq!(s.app.book.pages[0].charts[0].design.click_op, Some(0));
        if drag_axis {
            let at = s.find("A");
            drag(&mut s, "Region", at);
        } else {
            s.click(field(&s, "Region"));
        }
        assert_eq!(s.app.book.pages[0].charts[0].x, Some(2));
        assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 10.);
        assert_eq!(s.app.book.pages[0].charts[0].design.click_op, None);
        s.key(Key::Z, Modifiers::CTRL);
        assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 18.);
    }
}

#[test]
fn undoing_ungroup_restores_grouped_selection_for_keyboard_actions() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Table, false);
    s.app.add_chart(Kind::Card, false);
    s.key(Key::A, Modifiers::CTRL);
    s.key(Key::G, Modifiers::CTRL);
    s.key(Key::G, Modifiers::CTRL | Modifiers::SHIFT);
    s.key(Key::Z, Modifiers::CTRL);
    assert_ne!(s.app.book.pages[0].charts[0].design.group, 0);
    assert!(s.app.on_canvas(0) && s.app.on_canvas(1));
    s.key(Key::D, Modifiers::CTRL);
    assert_eq!(s.app.book.pages[0].charts.len(), 4);
    s.key(Key::Delete, Modifiers::NONE);
    assert_eq!(s.app.book.pages[0].charts.len(), 2);
}

#[test]
fn duplicating_and_deleting_a_comparison_card_preserves_interactions() {
    let mut s = Session::start(1440., 900.);
    s.import();
    s.app.add_chart(Kind::Table, false);
    s.app.add_chart(Kind::Card, false);
    s.app.book.pages[0].set_target(0, 1, false);
    s.settle();
    s.named("B");
    s.app.select_chart(1, false, false);
    s.key(Key::D, Modifiers::CTRL);
    assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 20.);
    assert_eq!(s.app.series[2].as_ref().unwrap()[0].1, 20.);
    let charts = &s.app.book.pages[0].charts;
    assert_ne!(charts[1].design.visual_id, charts[2].design.visual_id);
    assert_eq!(charts[0].design.skip.len(), 2);
    s.key(Key::Delete, Modifiers::NONE);
    assert_eq!(s.app.book.pages[0].charts[0].design.skip.len(), 1);
    s.app.select_chart(1, false, false);
    s.key(Key::Delete, Modifiers::NONE);
    assert!(s.app.book.pages[0].charts[0].design.skip.is_empty());
    assert_eq!(s.app.book.pages[0].charts[0].design.click_op, None);
}

#[test]
fn page_transfer_and_bookmarks_preserve_unchanged_visual_selections() {
    let mut s = Session::start(1440., 1100.);
    s.app
        .book
        .add(import::parse("Sales", "Ort;Umsatz;Region\nA;10;Nord\nA;5;Süd\nB;8;Nord").unwrap());
    s.app.add_chart(Kind::Table, false);
    s.app.add_chart(Kind::Card, false);
    s.app.book.pages[0].set_target(0, 1, false);
    s.app.book.pages[0].name = "Overview".into();
    s.settle();
    s.named("A");
    assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 23.);
    s.app.bookmark_name = "Local".into();
    s.named("Filterauswahl speichern");
    s.app.add_page(false);
    s.app.filters_open = true;
    s.app.filter.col = 2;
    s.app.filter.term = "Nord".into();
    s.settle();
    s.named("Filter hinzufügen");
    s.named("Mit Filtern zu …");
    s.named("Overview");
    assert_eq!(s.app.page, 0);
    assert_eq!(s.app.book.pages[0].filters.len(), 2);
    assert_eq!(s.app.series[0].as_ref().unwrap()[0].1, 10.);
    assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 18.);
    s.named("Local");
    assert_eq!(s.app.book.pages[0].filters.len(), 1);
    assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 23.);
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 18.);
    s.key(Key::Z, Modifiers::CTRL);
    assert_eq!(s.app.series[1].as_ref().unwrap()[0].1, 23.);
}
