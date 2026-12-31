//! End-to-end calculations on a fact table, chained dimensions and calendar.
use super::*;
fn model() -> Book {
    let mut b = sales();
    b.add(
        crate::import::parse(
            "Regions",
            "Region;Rate;Country;Price\nWest;2;DE;9\nEast;3;AT;11",
        )
        .unwrap(),
    );
    b.add(crate::import::parse("Tax Rules", "Key;Factor\nDE;7\nAT;5").unwrap());
    b.add(crate::import::parse("Dates","Day;Year\n2025-01-03;2025\n2025-02-01;2025\n2026-01-03;2026\n2026-02-15;2026\n2026-04-15;2026").unwrap());
    b.links = vec![
        Link {
            from: 1,
            key: 0,
            to: 0,
            foreign: 1,
            ..Default::default()
        },
        Link {
            from: 2,
            key: 0,
            to: 1,
            foreign: 2,
            ..Default::default()
        },
        Link {
            from: 3,
            key: 0,
            to: 0,
            foreign: 0,
            ..Default::default()
        },
    ];
    b.set_measure(0, "Revenue", "SUMX(Sales, [Qty]*[Price])")
        .unwrap();
    b
}
#[test]
fn large_relatedtable_counts_stay_within_evaluation_budget() {
    let mut b = Book::default();
    b.add(Table {
        name: "Stores".into(),
        columns: vec!["Key".into()],
        rows: (0..1_000).map(|i| vec![i.to_string()]).collect(),
    });
    b.add(Table {
        name: "Receipts".into(),
        columns: vec!["Store".into(), "Qty".into()],
        rows: (0..100_000)
            .map(|i| vec![(i % 1_000).to_string(), "2".into()])
            .collect(),
    });
    b.links.push(Link {
        from: 0,
        key: 0,
        to: 1,
        foreign: 0,
        ..Default::default()
    });
    // A per-store scan of the whole receipt table would exhaust 32M steps.
    assert_eq!(
        value(&b, "SUMX(Stores,COUNTROWS(RELATEDTABLE(Receipts)))"),
        100_000.
    );
    assert_eq!(
        value(
            &b,
            "SUMX(Stores,SUMX(RELATEDTABLE(Receipts),Receipts[Qty]))"
        ),
        200_000.
    );
    b.pages[0].filters.push(filter(0, 0, "55"));
    assert_eq!(
        value(&b, "SUMX(Stores,COUNTROWS(RELATEDTABLE(Receipts)))"),
        100.
    );
}
#[test]
fn inline_validation_distinguishes_removed_visual_and_broken_dependency() {
    let mut b = model();
    let mut discarded = Chart::new(Kind::Card, 1, Some(&b.tables[1]), 0);
    discarded.options.measure = "SUM([Rate])".into();
    let broken = chart(&b, "SUM([unfinished");
    let dependent = chart(&b, "SUMX(Sales,[Qty]*RELATED(Regions[Rate]))");
    b.pages[0].charts = vec![discarded, broken, dependent];
    let mut next = b.clone();
    next.links.remove(0);
    assert!(next.validate_inline_change(&b, None).is_err());
    let mut next = b.clone();
    next.delete_table(1);
    assert!(next.validate_inline_change(&b, Some(1)).is_err());
    let mut next = b.clone();
    next.remove_column(1, 1);
    assert!(next.validate_inline_change(&b, None).is_err());
    b.pages[0].charts.pop();
    let mut next = b.clone();
    next.delete_table(1);
    next.validate_inline_change(&b, Some(1)).unwrap();
    let mut next = b.clone();
    next.links.clear();
    next.validate_inline_change(&b, None).unwrap();
}
#[test]
fn interval_boundaries_and_date_construction_are_calendar_aware() {
    let b = model();
    assert_eq!(value(&b, "DAY(EOMONTH(DATE(2024,1,1),1))"), 29.);
    assert_eq!(value(&b, "DAY(EDATE(DATE(2025,1,31),1))"), 28.);
    assert_eq!(
        value(
            &b,
            "CALCULATE([Revenue],DATESBETWEEN(Dates[Day],DATE(2026,1,3),DATE(2026,2,15)))"
        ),
        110.
    );
    assert_eq!(
        value(
            &b,
            "CALCULATE([Revenue],DATESINPERIOD(Dates[Day],MAX(Dates[Day]),-3,MONTH))"
        ),
        140.
    );
    assert_eq!(
        value(
            &b,
            "CALCULATE([Revenue],DATESINPERIOD([Date],MIN([Date]),1,YEAR))"
        ),
        50.
    );
    assert_eq!(
        value(&b, "CALCULATE([Revenue],[Date]>=DATE(2026,2,1))"),
        140.
    );
    assert_eq!(
        value(
            &b,
            "CALCULATE([Revenue],DATESBETWEEN(Dates[Day],BLANK(),DATE(2025,2,1)))"
        ),
        50.
    );
}
#[test]
fn nested_remote_measure_retains_the_original_fact_category() {
    let mut b = model();
    b.set_measure(1, "Sold", "Sales[Revenue]").unwrap();
    let mut c = chart(&b, "Regions[Sold]");
    c.kind = Kind::Line;
    c.x = Some(0);
    c.options.period = 1;
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("2025".into(), 50.), ("2026".into(), 170.)]
    );
}
#[test]
fn dimension_measures_project_to_facts_and_intersect_sibling_dates() {
    let mut b = model();
    b.set_measure(1, "New sales", "CALCULATE(Sales[Revenue],Dates[Year]=2026)")
        .unwrap();
    b.set_measure(1, "Counts", "SUMX(Regions, COUNTROWS(RELATEDTABLE(Sales)))")
        .unwrap();
    let mut c = Chart::new(Kind::Table, 1, Some(&b.tables[1]), 0);
    c.x = Some(2);
    c.options.measure = "[New sales]".into();
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("DE".into(), 90.), ("AT".into(), 80.)]
    );
    c.options.measure = "[Counts]".into();
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("DE".into(), 3.), ("AT".into(), 2.)]
    );
    c.kind = Kind::Card;
    assert_eq!(b.series(&c, &b.masks(0))[0].1, 5.);
    c.options.measure = "SUMX(Regions,CALCULATE(SUM(Sales[Qty])))".into();
    assert_eq!(b.series(&c, &b.masks(0))[0].1, 9.);
    assert_eq!(value(&b, "COUNTROWS(VALUES(Regions[Country]))"), 2.);
    assert_eq!(value(&b, "SUMX(VALUES(Regions[Country]),[Revenue])"), 220.);
    assert_eq!(value(&b, "AVERAGEX(VALUES([Region]),SUM([Qty]))"), 4.5);
    assert_eq!(value(&b, "SUMX(VALUES([Qty]),[Qty])"), 6.);
    assert!(b
        .set_measure(0, "Bad", "COUNTROWS(RELATEDTABLE(Regions))")
        .is_err());
}
#[test]
fn related_row_and_multi_hop_filter_follow_key_changes() {
    let mut b = model();
    b.set_measure(0, "Taxes", "SUMX(Sales,[Qty]*RELATED('Tax Rules'[Factor]))")
        .unwrap();
    assert_eq!(value(&b, "[Taxes]"), 57.);
    assert_eq!(value(&b, "SUMX(Sales, [Qty]*RELATED(Regions[Rate]))"), 21.);
    assert_eq!(
        value(&b, "CALCULATE([Revenue], 'Tax Rules'[Key]=\"DE\")"),
        110.
    );
    assert_eq!(
        value(&b, "CALCULATE([Revenue], FILTER(Regions, Regions[Rate]>2))"),
        110.
    );
    let mut c = chart(&b, "[Taxes]");
    c.kind = Kind::Ring;
    c.options.dimension = Some(1);
    c.x = Some(2);
    let (a, t) = b.analyse(&c, &b.masks(0));
    assert_eq!(a, [("DE".into(), 42.), ("AT".into(), 15.)]);
    assert_eq!(t.total, Some(57.));
    Arc::make_mut(&mut b.tables[2]).rows[0][1] = "8".into();
    assert_eq!(value(&b, "[Taxes]"), 63.);
    Arc::make_mut(&mut b.tables[0]).rows[0][1] = "Missing".into();
    assert_eq!(value(&b, "[Taxes]"), 47.);
    assert_eq!(
        value(&b, "SUMX(Sales,IF(ISBLANK(RELATED(Regions[Rate])),1,0))"),
        1.
    );
}
#[test]
fn remote_calculate_replaces_foreign_field_only_and_respects_keepfilters() {
    let mut b = model();
    b.pages[0].filters = vec![
        Filter {
            table: 1,
            col: 2,
            op: 0,
            term: "DE".into(),
        },
        filter(0, 7, "2026"),
    ];
    assert_eq!(value(&b, "[Revenue]"), 90.);
    assert_eq!(
        value(&b, "CALCULATE([Revenue],Regions[Country]=\"AT\")"),
        80.
    );
    assert_eq!(
        value(&b, "CALCULATE([Revenue],REMOVEFILTERS(Regions))"),
        170.
    );
    assert_eq!(
        value(
            &b,
            "CALCULATE(COUNTROWS(),KEEPFILTERS(Regions[Country]=\"AT\"))"
        ),
        0.
    );
    b.pages[0].filters = vec![filter(0, 7, "2026")];
    let mut c = chart(
        &b,
        "DIVIDE([Revenue],CALCULATE([Revenue],ALLSELECTED(Regions[Country])))",
    );
    c.kind = Kind::Table;
    c.options.dimension = Some(1);
    c.x = Some(2);
    let actual = b.result_table_page(&c, &b.masks(0), Some(0)).unwrap();
    assert_eq!(actual.rows.len(), 2);
    assert!((number(&actual.rows[0][1]).unwrap() - 90. / 170.).abs() < 1e-6);
}
#[test]
fn remote_calendar_and_interval_arithmetic() {
    let mut b = model();
    b.pages[0].filters = vec![Filter {
        table: 3,
        col: 0,
        op: 9,
        term: "2026-02".into(),
    }];
    assert_eq!(value(&b, "TOTALYTD([Revenue],Dates[Day])"), 110.);
    assert_eq!(
        value(&b, "CALCULATE([Revenue],SAMEPERIODLASTYEAR(Dates[Day]))"),
        30.
    );
    assert_eq!(
        value(&b, "CALCULATE([Revenue],NEXTQUARTER(Dates[Day]))"),
        60.
    );
    assert_eq!(
        value(&b, "CALCULATE([Revenue],PREVIOUSYEAR(Dates[Day]))"),
        50.
    );
    assert_eq!(value(&b, "DATEDIFF(\"2024-02-28\",\"2024-03-01\",DAY)"), 2.);
    assert_eq!(
        value(&b, "DATEDIFF(\"2025-12-31\",\"2026-01-01\",QUARTER)"),
        1.
    );
    assert_eq!(value(&b, "WEEKDAY(\"2026-01-05\",2)"), 1.);
    assert_eq!(value(&b, "WEEKNUM(\"2026-01-05\",2)"), 2.);
    assert_eq!(value(&b, "QUARTER(\"15.04.2026\")"), 2.);
}
#[test]
fn remote_measure_aggregate_and_dependency_rewrites() {
    let mut b = model();
    b.set_measure(1, "Fees", "SUM(Regions[Price])").unwrap();
    b.set_measure(0, "Total", "[Revenue]+Regions[Fees]+SUM(Regions[Rate])")
        .unwrap();
    assert_eq!(value(&b, "[Total]"), 245.);
    assert_eq!(value(&b, "COUNTROWS(Regions)"), 2.);
    assert_eq!(value(&b, "SUMX(Regions,Regions[Rate]*Regions[Price])"), 51.);
    b.set_measure(1, "Sold", "Sales[Revenue]").unwrap();
    let mut c = Chart::new(Kind::Table, 1, Some(&b.tables[1]), 0);
    c.x = Some(2);
    c.options.measure = "[Sold]".into();
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("DE".into(), 110.), ("AT".into(), 110.)]
    );
    assert!(b.set_measure(1, "Fees", "Sales[Total]").is_err());
    assert!(b.remove_measure(1, "Fees").is_err());
    b.rename_measure(1, "Fees", "Delivery").unwrap();
    b.rename_measure_fields(1, "Price", "Tariff");
    Arc::make_mut(&mut b.tables[1]).columns[3] = "Tariff".into();
    b.rename_measure_table(1, "Regions", "Sales' areas");
    Arc::make_mut(&mut b.tables[1]).name = "Sales' areas".into();
    b.validate().unwrap();
    assert_eq!(b.measures[0].expression, "SUMX(Sales, [Qty]*[Price])");
    assert_eq!(value(&b, "[Total]"), 245.);
    let restored: Book = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(value(&restored, "[Total]"), 245.);
    b.links.remove(0);
    assert!(b.validate_measures().is_err());
}
#[test]
fn duplicate_ambiguous_missing_and_invalid_relationships_are_rejected() {
    let mut b = model();
    assert!(b.set_measure(0, "X", "RELATED(Regions[Rate])").is_err());
    assert!(b
        .set_measure(0, "X", "SUMX(Sales,RELATED(Sales[Qty]))")
        .is_err());
    let mut c = chart(&b, "SUMX(Sales,RELATED(Regions[Rate]))");
    Arc::make_mut(&mut b.tables[1]).rows[1][0] = "West".into();
    assert!(b.analyse(&c, &b.masks(0)).1.error.is_some());
    b.links.push(b.links[0].clone());
    assert!(b.set_measure(0, "X", &c.options.measure).is_err());
    c.options.measure = "SUM(Regions[Rate])".into();
    assert!(b.analyse(&c, &b.masks(0)).1.error.is_some());
    b.links.clear();
    assert!(b.set_measure(0, "X", &c.options.measure).is_err());
}
#[test]
fn ranking_handles_ties_sort_direction_and_keep_page_filter() {
    let mut b = model();
    let mut c = chart(&b, "RANKX(ALL(Regions[Country]),SUM([Qty]),,DESC,DENSE)");
    c.kind = Kind::Table;
    c.x = Some(2);
    c.options.dimension = Some(1);
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("DE".into(), 1.), ("AT".into(), 2.)]
    );
    c.options.measure = "RANKX(ALLSELECTED(Regions[Country]),SUM([Qty]),,ASC,SKIP)".into();
    assert_eq!(
        b.series(&c, &b.masks(0)),
        [("DE".into(), 2.), ("AT".into(), 1.)]
    );
    b.pages[0].filters.push(Filter {
        table: 1,
        col: 2,
        op: 0,
        term: "DE".into(),
    });
    assert_eq!(b.series(&c, &b.masks(0)), [("DE".into(), 1.)]);
    b.pages[0].filters.clear();
    assert_eq!(
        value(&b, "RANKX(ALL([Region]),[Revenue],99,DESC,DENSE)"),
        2.
    );
    assert_eq!(value(&b, "RANKX(ALL([Region]),[Revenue],99,DESC,SKIP)"), 3.);
}
#[test]
fn supplemental_business_math_and_text_filters() {
    let b = model();
    assert_eq!(value(&b, "ROUNDUP(-2.31,1)+ROUNDDOWN(2.49,1)"), 0.);
    assert_eq!(value(&b, "PRODUCT([Qty])"), 12.);
    assert_eq!(value(&b, "PRODUCTX(Sales,[Qty]+1)"), 144.);
    assert_eq!(
        value(&b, "COUNTBLANK([Qty])+DISTINCTCOUNTNOBLANK([Qty])"),
        3.
    );
    assert_eq!(value(&b, "ROUND(VAR.P([Qty]),3)"), 0.56);
    assert_eq!(value(&b, "MOD(-5,3)+SIGN(-1)"), 0.);
    assert_eq!(
        value(
            &b,
            "CALCULATE(COUNTROWS(),CONTAINSSTRING(Regions[Region],\"we\"))"
        ),
        3.
    );
}

fn orders() -> Book {
    let mut b = Book::default();
    b.add(
        crate::import::parse(
            "Orders",
            "Start;End;Qty;Channel\nA;B;11;x\nA;D;10;y\nB;C;20;x\nC;A;4;y",
        )
        .unwrap(),
    );
    b.add(crate::import::parse("Days", "Day;Name\nA;Alpha\nB;Beta\nC;Gamma\nD;Delta").unwrap());
    b.links = vec![
        Link {
            from: 1,
            to: 0,
            ..Default::default()
        },
        Link {
            from: 1,
            to: 0,
            foreign: 1,
            inactive: true,
            ..Default::default()
        },
    ];
    b
}
#[test]
fn role_playing_dimension_handles_an_empty_order_month() {
    let mut b = orders();
    let expr = "CALCULATE(SUM(Orders[Qty]), USERELATIONSHIP(Orders[End],Days[Day]))";
    b.set_measure(0, "Shipped", expr).unwrap();
    let mut c = chart(&b, "[Shipped]");
    c.kind = Kind::Column;
    c.options.dimension = Some(1);
    c.x = Some(1);
    let mut result = b.series(&c, &b.masks(0));
    result.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        result,
        vec![
            ("Alpha".into(), 4.),
            ("Beta".into(), 11.),
            ("Delta".into(), 10.),
            ("Gamma".into(), 20.)
        ]
    );
    b.pages[0].filters.push(Filter {
        table: 1,
        ..filter(0, 0, "D")
    });
    assert_eq!(value(&b, expr), 10.);
    assert_eq!(
        value(
            &b,
            "COUNTROWS(CALCULATETABLE(Orders,USERELATIONSHIP(Days[Day], Orders[End])))"
        ),
        1.
    );
    assert_eq!(b.masks(0)[0], vec![false; 4]);
    let saved = serde_json::to_string(&b).unwrap();
    let loaded: Book = serde_json::from_str(&saved).unwrap();
    loaded.validate().unwrap();
    assert_eq!(value(&loaded, "[Shipped]"), 10.);
}
#[test]
fn calculation_temporarily_changes_filter_direction_and_keeps_other_filters() {
    let mut b = orders();
    b.pages[0].filters.push(Filter {
        table: 1,
        ..filter(0, 0, "A")
    });
    b.pages[0].filters.push(filter(3, 0, "x"));
    assert_eq!(value(&b, "SUM([Qty])"), 11.);
    assert_eq!(
        value(
            &b,
            "CALCULATE(SUM([Qty]),CROSSFILTER(Days[Day],Orders[Start],None))"
        ),
        31.
    );
    assert_eq!(value(&b,"VAR x=SUM([Qty]) RETURN x + CALCULATE(SUM([Qty]), USERELATIONSHIP(Orders[End], Days[Day]))"),11.);
    assert_eq!(value(&b, "SUM([Qty])"), 11.);
    b.pages[0].filters.remove(0);
    let mut c = Chart::new(Kind::Card, 1, Some(&b.tables[1]), 0);
    c.options.measure =
        "CALCULATE(COUNTROWS(Days),CROSSFILTER(Orders[Start], Days[Day], Both))".into();
    assert_eq!(b.series(&c, &b.masks(0))[0].1, 2.);
    assert_eq!(b.masks(0)[1], vec![true; 4]);
    b.links[0].both = true;
    assert_eq!(b.masks(0)[1], vec![true, true, false, false]);
    c.options.measure =
        "CALCULATE(COUNTROWS(Days),CROSSFILTER(Orders[Start], Days[Day], OneWay))".into();
    assert_eq!(b.series(&c, &b.masks(0))[0].1, 4.);
}
#[test]
fn missing_ambiguous_or_invalid_relationship_modifiers_are_refused() {
    let mut b = orders();
    for expr in [
        "CALCULATE(SUM([Qty]),USERELATIONSHIP([Start],Days[Name]))",
        "CALCULATE(SUM([Qty]),USERELATIONSHIP([Start]))",
        "CALCULATE(SUM([Qty]),CROSSFILTER([Start],Days[Day],1))",
        "CALCULATE(SUM([Qty]),USERELATIONSHIP([End],Days[Day]),USERELATIONSHIP([Start],Days[Day]))",
        "CROSSFILTER([Start], Days[Day], Both)",
    ] {
        assert!(b.set_measure(0, "Invalid", expr).is_err(), "{expr}");
    }
    b.validate_routes().unwrap();
    b.links[0].both = true;
    b.validate_routes().unwrap();
    b.links[1].inactive = false;
    assert!(b.validate_routes().is_err());
}
#[test]
fn many_to_many_distinct_labels_and_nonduplicating_totals() {
    let mut b = orders();
    b.links[0].many = true;
    Arc::make_mut(&mut b.tables[1]).rows.extend([
        vec!["A".into(), "Beta".into()],
        vec!["A".into(), "Alpha".into()],
    ]);
    let mut c = chart(&b, "SUM([Qty])");
    c.kind = Kind::Table;
    c.options.dimension = Some(1);
    c.x = Some(1);
    c.options.mode = MATRIX;
    c.options.detail = Some(3);
    let (result, a) = b.analyse(&c, &b.masks(0));
    assert_eq!(a.error, None);
    assert_eq!(
        result,
        vec![
            ("Alpha".into(), 21.),
            ("Beta".into(), 41.),
            ("Gamma".into(), 4.)
        ]
    );
    assert_eq!(a.total, Some(45.));
    b.pages[0]
        .filters
        .push(c.axis_filter("Beta".into()).unwrap());
    assert_eq!(b.masks(0)[0], vec![true, true, true, false]);
    assert_eq!(b.analyse(&c, &b.masks(0)).1.total, Some(41.));
}
#[test]
fn date_table_retains_original_join_key_and_fiscal_boundaries() {
    let mut b = Book::default();
    b.add(
        crate::import::parse(
            "Receipts",
            "Day;Amount\n29.02.2024;42\n01.04.2024;20\n31.12.2024;3",
        )
        .unwrap(),
    );
    let t = b.calendar_table(0, 0, 4).unwrap();
    assert_eq!(t.rows.len(), 366);
    assert_eq!(t.rows[59][0], "29.02.2024");
    assert_eq!(t.rows[90][8..], ["2024", "2024 Q4", "2024-12"]);
    assert_eq!(t.rows[91][8..], ["2025", "2025 Q1", "2025-01"]);
    assert_eq!(t.rows[365][6], "2025-W01");
    b.add(t);
    b.links.push(Link {
        from: 1,
        ..Default::default()
    });
    b.pages[0].filters.push(Filter {
        table: 1,
        ..filter(8, 0, "2025")
    });
    assert_eq!(value(&b, "SUM([Amount])"), 23.);
    Arc::make_mut(&mut b.tables[0])
        .rows
        .push(vec!["2024-02-29".into(), "0".into()]);
    assert!(b.calendar_table(0, 0, 4).is_err());
}
#[test]
fn calculated_table_materializes_group_keys_values_and_dates() {
    let mut b = orders();
    b.pages[0].filters.push(filter(0, 0, "A"));
    let t = b
        .dax_table(
            0,
            "Groups",
            r#"SUMMARIZE(Orders,[Start],"Total",SUM([Qty]))"#,
        )
        .unwrap();
    assert_eq!(t.columns, ["Start", "Total"]);
    assert_eq!(t.rows, vec![["A", "21"], ["B", "20"], ["C", "4"]]);
    let t = b
        .dax_table(0, "Days", "CALENDAR(DATE(2024,2,28),DATE(2024,3,1))")
        .unwrap();
    assert_eq!(t.rows, vec![["2024-02-28"], ["2024-02-29"], ["2024-03-01"]]);
    assert!(b.dax_table(0, "X", "GENERATESERIES(1,10000000)").is_err());
    assert!(b.dax_table(0, "X", "SUM([Qty])").is_err());
}

#[test]
fn disconnected_parameter_changes_scenarios_without_filtering_facts() {
    let mut b = orders();
    b.add(crate::import::parse("Factors", "P\n1\n1.25\n1.5").unwrap());
    let expr = "SUM([Qty]) * SELECTEDVALUE(Factors[P], 1)";
    assert_eq!(value(&b, expr), 45.);
    b.pages[0].filters.push(Filter {
        table: 2,
        ..filter(0, 0, "1.25")
    });
    assert_eq!(value(&b, expr), 56.25);
    assert_eq!(value(&b, "IF(HASONEVALUE(Factors[P]), 1, 0)"), 1.);
    b.pages[0].filters.push(filter(3, 0, "x"));
    assert_eq!(value(&b, expr), 38.75);
    b.pages[0].filters[0].term = "0".into();
    assert_eq!(value(&b, expr), 31.);
}
