use super::*;
#[path = "dax_business_tests.rs"]
mod business;
#[path = "dax_period_tests.rs"]
mod periods;
#[path = "dax_relationship_tests.rs"]
mod relationships;
#[path = "dax_virtual_tests.rs"]
mod virtual_rows;
fn sales() -> Book {
    let mut b = Book::default();
    b.add(crate::import::parse("Sales","Date;Region;Qty;Price;Cost\n2025-01-03;West;2;10;12\n2025-02-01;East;1;30;20\n2026-01-03;West;3;10;15\n2026-02-15;East;2;40;60\n2026-04-15;West;1;60;40").unwrap());
    b
}
fn chart(b: &Book, expr: &str) -> Chart {
    let mut c = Chart::new(Kind::Card, 0, Some(&b.tables[0]), 0);
    c.options.measure = expr.to_owned();
    c
}
fn value(b: &Book, expr: &str) -> f64 {
    let c = chart(b, expr);
    let (out, a) = b.analyse(&c, &b.masks(0));
    assert!(a.error.is_none(), "{expr} · {:?}", a.error);
    out[0].1
}
fn filter(col: usize, op: usize, term: &str) -> Filter {
    Filter {
        table: 0,
        col,
        op,
        term: term.into(),
    }
}
#[test]
fn currency_and_percentage_midpoints_match_column_rounding() {
    let b = sales();
    for (expr, target) in [
        ("ROUND(100*DIVIDE(97,160),2)", 60.63),
        ("ROUND(-100*DIVIDE(97,160),2)", -60.63),
        ("ROUND(1.005,2)", 1.01),
        ("ROUND(-1.005,2)", -1.01),
        ("ROUND(60.624999999,2)", 60.62),
        ("ROUND(-60.624999999,2)", -60.62),
    ] {
        assert_eq!(value(&b, expr), target);
    }
}
#[test]
fn row_iterators_conditional_and_bound_variables() {
    let b = sales();
    assert_eq!(value(&b, "SUMX(Sales, Sales[Qty] * Sales[Price])"), 220.);
    assert_eq!(value(&b, "AVERAGEX([Qty] * [Price])"), 44.);
    assert_eq!(value(&b, "MAXX('Sales'; [Qty]*[Price])"), 80.);
    assert_eq!(
        value(&b, "SUMX(FILTER(Sales; [Qty] > 1); [Qty]*[Price])"),
        130.
    );
    assert_eq!(
        value(
            &b,
            "COUNTROWS(FILTER(Sales; [Region] = \"West\" && [Qty]>=2))"
        ),
        2.
    );
    assert_eq!(value(&b,"VAR Revenue=SUMX(Sales, [Qty]*[Price]) VAR Expense=SUM([Cost]) RETURN IF(Revenue>Expense, Revenue-Expense, 0)"),73.);
    assert_eq!(value(&b, "ROUND(DIVIDE(0;0;1.234);2)"), 1.23);
    assert_eq!(value(&b, "SWITCH(TRUE();SUM([Qty])>5;1;2)"), 1.);
    assert_eq!(value(&b, "COALESCE(BLANK();SUM([Qty]))"), 9.);
}
#[test]
fn calculate_replaces_matching_filter_and_keeps_unrelated_context() {
    let mut b = sales();
    b.pages[0].filters = vec![filter(1, 0, "West"), filter(0, 7, "2026")];
    let rev = "SUMX(Sales,[Qty]*[Price])";
    assert_eq!(value(&b, rev), 90.);
    assert_eq!(
        value(&b, &format!("CALCULATE({rev}, [Region] = \"East\")")),
        80.
    );
    assert_eq!(
        value(&b, &format!("CALCULATE({rev},REMOVEFILTERS([Region]))")),
        170.
    );
    assert_eq!(value(&b, &format!("CALCULATE({rev},ALL(Sales))")), 220.);
    assert_eq!(
        value(&b, "CALCULATE(COUNTROWS(),KEEPFILTERS([Region]=\"East\"))"),
        0.
    );
    assert_eq!(
        value(
            &b,
            "IF(HASONEVALUE([Region]) && SELECTEDVALUE([Region])=\"West\";1;0)"
        ),
        1.
    );
}
#[test]
fn calculate_respects_group_from_related_dimension() {
    let mut b = sales();
    b.add(crate::import::parse("Market", "Area;Division\nWest;W\nEast;E").unwrap());
    b.links.push(Link {
        from: 1,
        key: 0,
        to: 0,
        foreign: 1,
        ..Default::default()
    });
    b.pages[0].filters = vec![filter(0, 7, "2026")];
    let mut c = chart(&b, "CALCULATE(SUMX([Qty]*[Price]),REMOVEFILTERS([Date]))");
    c.kind = Kind::Bar;
    c.x = Some(1);
    c.options.dimension = Some(1);
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("W".into(), 110.), ("E".into(), 110.)]
    );
}
#[test]
fn shared_measure_lifecycle_rename_cycles_and_persistence() {
    let mut b = sales();
    b.set_measure(0, "Revenue", "SUMX(Sales;[Qty]*[Price])")
        .unwrap();
    b.set_measure(0, "Margin", "[Revenue]-SUM([Cost])").unwrap();
    assert_eq!(value(&b, "[Margin]"), 73.);
    let visual = chart(&b, "[Margin]");
    b.pages[0].charts.push(visual);
    assert!(b.set_measure(0, "Revenue", "[Margin]+1").is_err());
    assert!(b.set_measure(0, "Qty", "SUM([Qty])").is_err());
    assert!(b.remove_measure(0, "Revenue").is_err());
    assert!(b.remove_measure(0, "Margin").is_err());
    b.rename_measure(0, "Revenue", "Net sales").unwrap();
    b.rename_measure(0, "Margin", "Profit").unwrap();
    assert_eq!(b.pages[0].charts[0].options.measure, "[Profit]");
    b.set_measure(0, "Net sales", "SUMX(Sales; [Qty]*[Price])*2")
        .unwrap();
    let saved = serde_json::to_vec(&b).unwrap();
    let mut reopened: Book = serde_json::from_slice(&saved).unwrap();
    reopened.validate().unwrap();
    assert_eq!(value(&reopened, "[Profit]"), 293.);
    reopened.pages[0].charts.clear();
    reopened.remove_measure(0, "Profit").unwrap();
    reopened.remove_measure(0, "Net sales").unwrap();
    assert!(reopened.measures.is_empty());
}
#[test]
fn renames_preserve_brackets_inside_literals_and_escaped_identifiers() {
    let mut b = sales();
    b.set_measure(0, "X", "CALCULATE(SUM('Sales'[Qty]);[Region]<>\"[Qty]\")")
        .unwrap();
    b.rename_measure_fields(0, "Qty", "Units]");
    Arc::make_mut(&mut b.tables[0]).columns[2] = "Units]".into();
    b.rename_measure_table(0, "Sales", "Retail Sales");
    Arc::make_mut(&mut b.tables[0]).name = "Retail Sales".into();
    b.validate().unwrap();
    assert_eq!(value(&b, "[X]"), 9.);
    assert!(b.measures[0].expression.contains("\"[Qty]\""));
    b.remove_column(0, 2);
    assert!(b.validate_measures().is_err());
    b.delete_table(0);
    assert!(b.measures.is_empty());
}
#[test]
fn year_to_date_and_prior_period_respect_calendar_and_mask() {
    let mut b = sales();
    b.set_measure(0, "Revenue", "SUMX(Sales; [Qty]*[Price])")
        .unwrap();
    b.pages[0].filters = vec![filter(0, 9, "2026-02")];
    assert_eq!(value(&b, "TOTALYTD([Revenue],[Date])"), 110.);
    assert_eq!(
        value(&b, "CALCULATE([Revenue];SAMEPERIODLASTYEAR([Date]))"),
        30.
    );
    assert_eq!(
        value(&b, "CALCULATE([Revenue],DATEADD([Date],-1,MONTH))"),
        30.
    );
    assert_eq!(value(&b, "CALCULATE([Revenue],PREVIOUSMONTH([Date]))"), 30.);
    b.pages[0].filters = vec![filter(0, 7, "2026")];
    assert_eq!(value(&b, "TOTALQTD([Revenue],[Date])"), 60.);
    let mut c = chart(&b, "TOTALYTD([Revenue],[Date])");
    c.kind = Kind::Line;
    c.x = Some(0);
    c.options.period = 3;
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [
            ("2026-01".into(), 30.),
            ("2026-02".into(), 110.),
            ("2026-04".into(), 170.)
        ]
    );
}
#[test]
fn matrix_and_card_apply_context_per_group_and_share_visual_total() {
    let mut b = sales();
    b.set_measure(0, "Revenue", "SUMX(Sales; [Qty]*[Price])")
        .unwrap();
    let mut c = chart(&b, "DIVIDE([Revenue], CALCULATE([Revenue],ALLSELECTED()))");
    c.kind = Kind::Ring;
    c.x = Some(1);
    let (v, a) = b.analyse(&c, &b.masks(0));
    assert_eq!(a.total, Some(1.));
    assert_eq!(v, [("West".into(), 0.5), ("East".into(), 0.5)]);
    c.options.mode = MATRIX;
    c.options.detail = Some(2);
    let (_, a) = b.analyse(&c, &b.masks(0));
    assert_eq!(a.matrix[0][0], Some(20. / 220.));
    assert_eq!(a.matrix[1][0], Some(80. / 220.));
}
#[test]
fn invalid_functions_context_and_cycles_are_rejected() {
    let mut b = sales();
    for expr in [
        "[Qty]",
        "UNSUPPORTED([Cost])",
        "[NoSuchMeasure]",
        "[Loop]",
        "SUMX(OtherTable;[Qty])",
        "CALCULATE(SUM([Qty]);DATEADD([Date];-1;HOUR))",
        "SUMX(FILTER(Sales),[Qty])",
        "VAR x=1",
        "SUM([Qty])+",
        "SUM([Qty]) / / 1",
        &"(".repeat(256),
    ] {
        assert!(b.set_measure(0, "Loop", expr).is_err(), "{expr}");
        assert!(b.measures.is_empty());
    }
    for version in [1, 2] {
        let mut data = serde_json::to_value(&b).unwrap();
        data.as_object_mut().unwrap().remove("measures");
        data["version"] = version.into();
        let old: Book = serde_json::from_value(data).unwrap();
        old.validate().unwrap();
        assert_eq!(value(&old, "SUM([Qty])"), 9.);
    }
}

#[test]
fn distinct_customer_count_handles_missing_keys_in_ordinary_and_related_contexts() {
    let mut b = Book::default();
    b.add(crate::import::parse("Orders", "Day;Customer\n1;A\n1;\n1;\n2;A\n2;B").unwrap());
    b.add(crate::import::parse("Days", "Day;Label\n1;January\n2;February").unwrap());
    b.links.push(Link {
        from: 1,
        key: 0,
        to: 0,
        foreign: 0,
        ..Default::default()
    });
    for expr in [
        "DISTINCTCOUNT([Customer])",
        "DISTINCTCOUNT(Orders[Customer])",
    ] {
        assert_eq!(value(&b, expr), 3.);
    }
    assert_eq!(value(&b, "DISTINCTCOUNTNOBLANK([Customer])"), 2.);
    b.pages[0].filters.push(Filter {
        table: 1,
        col: 1,
        op: 0,
        term: "January".into(),
    });
    assert_eq!(value(&b, "DISTINCTCOUNT([Customer])"), 2.);
    assert_eq!(value(&b, "DISTINCTCOUNT(Orders[Customer])"), 2.);
    assert_eq!(value(&b, "DISTINCTCOUNTNOBLANK([Customer])"), 1.);
    assert_eq!(
        value(
            &b,
            r#"ISBLANK(CALCULATE(DISTINCTCOUNT([Customer]), [Day] = 9))"#
        ),
        1.
    );
}

#[test]
fn int64_cached_model_filters_and_relationships_keep_adjacent_ids_separate() {
    let mut b = Book::default();
    let mut data="Id;Price\n9007199254740993;12\n9007199254740992;15\n-9223372036854775807;16\n-9223372036854775808;17\n".to_owned();
    data.push_str(&"5;0\n".repeat(1024));
    b.add(crate::import::parse("Orders", &data).unwrap());
    b.add(crate::import::parse("Lookup","Id;Name\n9007199254740993;A\n9007199254740992;B\n-9223372036854775807;C\n-9223372036854775808;D").unwrap());
    b.links.push(Link {
        from: 1,
        key: 0,
        to: 0,
        foreign: 0,
        both: true,
        ..Default::default()
    });
    for (id, pos) in [("9007199254740993", 0), ("-9223372036854775808", 3)] {
        for table in [0, 1] {
            b.pages[0].filters = vec![Filter {
                table,
                ..filter(0, 11, id)
            }];
            for mask in b.masks(0) {
                assert!(mask[pos]);
                assert_eq!(mask.iter().filter(|v| **v).count(), 1);
            }
        }
    }
}
