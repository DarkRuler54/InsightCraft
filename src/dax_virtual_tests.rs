use super::*;

fn book() -> Book {
    let mut b = sales();
    b.set_measure(0, "Revenue", "SUMX(Sales, [Qty]*[Price])")
        .unwrap();
    b
}
#[test]
fn virtual_measures_round_trip_recalculate_totals_and_follow_renames() {
    let mut b = book();
    b.set_measure(0,"Leader",r#"VAR g=SUMMARIZE(Sales,[Region],"Rank amount",[Revenue]) RETURN SUMX(TOPN(1,g,[Rank amount],DESC),[Rank amount])"#).unwrap();
    let mut c = chart(&b, "[Leader]");
    c.kind = Kind::Ring;
    c.x = Some(0);
    c.options.period = 1;
    b.pages[0].charts.push(c);
    b.rename_measure(0, "Revenue", "Net sales").unwrap();
    b.rename_measure_fields(0, "Region", "Territory");
    Arc::make_mut(&mut b.tables[0]).columns[1] = "Territory".into();
    let reopened: Book = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
    reopened.validate().unwrap();
    let (rows, details) =
        reopened.analyse_page(&reopened.pages[0].charts[0], &reopened.masks(0), Some(0));
    assert_eq!(rows, [("2025".into(), 30.), ("2026".into(), 90.)]);
    // Both regions tie at 110 across all years. The grand total must
    // recompute the boundary tie instead of adding 30 and 90.
    assert_eq!(details.total, Some(220.));
}
#[test]
fn virtual_grouping_follows_related_keys_and_respects_page_filters() {
    let mut b = book();
    b.add(crate::import::parse("Territories", "Area;Country\nEast;AT\nWest;DE").unwrap());
    b.links.push(Link {
        from: 1,
        key: 0,
        to: 0,
        foreign: 1,
        ..Default::default()
    });
    let expr = r#"MAXX(SUMMARIZE(Sales,Territories[Country],[Qty],"Amount",[Revenue]),[Amount])"#;
    assert_eq!(value(&b, expr), 80.);
    b.pages[0].filters.push(Filter {
        table: 1,
        col: 1,
        op: 0,
        term: "DE".into(),
    });
    assert_eq!(value(&b, expr), 60.);
    assert_eq!(
        value(
            &b,
            r#"SUMX(CALCULATETABLE(ADDCOLUMNS(Sales,"Gross",[Qty]*[Price]),Territories[Country]="AT"),[Gross])"#
        ),
        110.
    );
}
#[test]
fn allexcept_and_multicolumn_all_release_only_selected_fields() {
    let mut b = book();
    b.pages[0].filters = vec![
        filter(1, 0, "West"),
        filter(0, 7, "2026"),
        filter(2, 0, "3"),
    ];
    assert_eq!(
        value(&b, "CALCULATE([Revenue],ALLEXCEPT(Sales,[Region]))"),
        110.
    );
    assert_eq!(
        value(&b, "CALCULATE([Revenue],REMOVEFILTERS([Region],[Qty]))"),
        170.
    );
    assert_eq!(value(&b, "COUNTROWS(ALL([Region],[Qty]))"), 3.);
    assert_eq!(value(&b, "COUNTROWS(ALLSELECTED([Region],[Qty]))"), 1.);
}
#[test]
fn iterator_statistics_and_calendar_endpoints() {
    let b = book();
    assert_eq!(value(&b, "PERCENTILE.INC([Qty],0.5)"), 2.);
    assert_eq!(value(&b, "PERCENTILE.EXC([Qty],0.75)"), 2.5);
    assert_eq!(value(&b, "MEDIANX(Sales,[Qty]*[Price])"), 30.);
    assert_eq!(
        value(
            &b,
            r#"PERCENTILEX.INC(ADDCOLUMNS(Sales,"Gross",[Qty]*[Price]),[Gross],0.75)"#
        ),
        60.
    );
    assert_eq!(value(&b, "ROUND(VARX.P(Sales,[Qty]),2)"), 0.56);
    assert_eq!(value(&b, "ROUND(VARX.S(Sales,[Qty]),2)"), 0.7);
    assert_eq!(
        value(&b, "DATEDIFF(FIRSTDATE([Date]),LASTDATE([Date]),MONTH)"),
        15.
    );
    assert_eq!(value(&b, "MONTH(ENDOFQUARTER([Date]))"), 6.);
    assert_eq!(value(&b, "DAY(STARTOFMONTH([Date]))"), 1.);
    assert_eq!(
        value(
            &b,
            "CALCULATE([Revenue],DATESBETWEEN([Date],STARTOFYEAR([Date]),ENDOFYEAR([Date])))"
        ),
        220.
    );
}
#[test]
fn virtual_filter_and_calculation_scope_change_together() {
    let mut b = book();
    assert_eq!(
        value(&b, r#"CALCULATE(ISFILTERED([Region]),[Region]="West")"#),
        1.
    );
    b.pages[0].filters = vec![filter(1, 0, "West")];
    assert_eq!(
        value(
            &b,
            "CALCULATE(ISFILTERED([Region]),REMOVEFILTERS([Region]))"
        ),
        0.
    );
    assert_eq!(
        value(
            &b,
            r#"CALCULATE(SUM([Qty]),FILTER(ALL([Region]),[Region]="East"))"#
        ),
        3.
    );
    let invalid = chart(&b, "SUMX(SUMMARIZE(Sales,[Region]),[Qty])");
    assert!(b.analyse(&invalid, &b.masks(0)).1.error.is_some());
}
#[test]
fn virtual_tables_have_limits_on_width_and_lineage() {
    let mut b = book();
    let extras = (0..33)
        .map(|i| format!(r#""a{i}", {i}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert!(b
        .set_measure(0, "Wide", &format!("COUNTROWS(ADDCOLUMNS(Sales,{extras}))"))
        .is_err());
    let row = b.tables[0].rows[0].clone();
    Arc::make_mut(&mut b.tables[0]).rows = vec![row; 250_001];
    let c = chart(&b, "COUNTROWS(TOPN(1,Sales,[Qty]))");
    assert!(b.analyse(&c, &b.masks(0)).1.error.is_some());
    assert_eq!(value(&b, "SUM([Qty])"), 500_002.);
}
#[test]
fn computed_rows_and_nested_column_scopes() {
    let b = book();
    assert_eq!(
        value(
            &b,
            r#"SUMX(ADDCOLUMNS(Sales, "Gross", [Qty]*[Price]), [Gross]-[Cost])"#
        ),
        73.
    );
    assert_eq!(
        value(
            &b,
            r#"SUMX(SELECTCOLUMNS(Sales, "Gross", [Qty]*[Price], "Expense", [Cost]), [Gross]-[Expense])"#
        ),
        73.
    );
    assert_eq!(
        value(
            &b,
            r#"VAR factor=2 VAR a=ADDCOLUMNS(Sales,"Gross",[Qty]*[Price]) VAR b=ADDCOLUMNS(a,"Profit",([Gross]-[Cost])*factor) RETURN SUMX(b,[Profit])"#
        ),
        146.
    );
    assert_eq!(
        value(
            &b,
            r#"VAR a=ADDCOLUMNS(Sales,"Gross",[Qty]*[Price]) RETURN SUMX(FILTER(a,[Gross]>30),[Gross])"#
        ),
        140.
    );
    assert_eq!(
        value(
            &b,
            r#"SUMX(SELECTCOLUMNS(ADDCOLUMNS(Sales,"x",[Qty]),"x",[x]*10),[x])"#
        ),
        90.
    );
    assert_eq!(
        value(
            &b,
            r#"VAR a=ADDCOLUMNS(Sales,"Amt]",[Qty]*[Price]) RETURN MAXX(a,[Amt]]])"#
        ),
        80.
    );
}
#[test]
fn group_keys_retain_all_fact_rows_for_each_distinct_tuple() {
    let b = book();
    assert_eq!(
        value(&b, r#"COUNTROWS(SUMMARIZE(Sales,[Region],[Price]))"#),
        4.
    );
    assert_eq!(
        value(
            &b,
            r#"SUMX(SUMMARIZE(Sales,[Region],[Price],"Amount",[Revenue],"Expenses",SUM([Cost])),[Amount]-[Expenses])"#
        ),
        73.
    );
    assert_eq!(
        value(
            &b,
            r#"AVERAGEX(SUMMARIZECOLUMNS([Region],"Amount",[Revenue]),[Amount])"#
        ),
        110.
    );
    assert_eq!(
        value(
            &b,
            r#"SUMX(ADDCOLUMNS(VALUES([Region]),"Units",SUM([Qty])), [Units])"#
        ),
        9.
    );
    assert_eq!(
        value(
            &b,
            r#"SUMX(SUMMARIZE(Sales,[Region]),IF([Region]="West",[Revenue],0))"#
        ),
        110.
    );
    assert_eq!(value(&b, "COUNTROWS(DISTINCT([Qty]))"), 3.);
    assert_eq!(
        value(
            &b,
            r#"SUMX(SUMMARIZE(FILTER(Sales,[Qty]>1),[Region],"Gross",[Revenue]),[Gross])"#
        ),
        130.
    );
    assert_eq!(
        value(
            &b,
            r#"COUNTROWS(SUMMARIZECOLUMNS([Region],"Amount",BLANK()))"#
        ),
        0.
    );
}
#[test]
fn topn_includes_boundary_ties_and_respects_secondary_sort() {
    let b = book();
    assert_eq!(value(&b, "COUNTROWS(TOPN(2,Sales,[Qty],DESC))"), 3.);
    assert_eq!(
        value(&b, "SUMX(TOPN(2,Sales,[Qty],DESC,[Price],ASC),[Cost])"),
        27.
    );
    assert_eq!(value(&b, "COUNTROWS(TOPN(0,Sales,[Qty]))"), 0.);
    assert_eq!(value(&b, "COUNTROWS(TOPN(1,Sales,[Date],ASC))"), 1.);
    assert_eq!(
        value(
            &b,
            r#"VAR t=SUMMARIZE(Sales,[Region],"Amount",[Revenue],"Units",SUM([Qty])) RETURN SUMX(TOPN(1,t,[Amount],DESC,[Units],ASC),[Units])"#
        ),
        3.
    );
    assert_eq!(
        value(&b, r#"CALCULATE([Revenue], TOPN(2,Sales,[Price],DESC))"#),
        140.
    );
    assert_eq!(
        value(
            &b,
            r#"CALCULATE([Revenue],FILTER(ADDCOLUMNS(Sales,"G",[Price]*[Qty]),[G]>30))"#
        ),
        140.
    );
}
#[test]
fn calculatetable_respects_filters_and_a_materialized_variable() {
    let mut b = book();
    b.pages[0].filters = vec![filter(1, 0, "West"), filter(0, 7, "2026")];
    assert_eq!(
        value(
            &b,
            r#"SUMX(CALCULATETABLE(Sales, [Region]="East"),[Qty]*[Price])"#
        ),
        80.
    );
    assert_eq!(
        value(
            &b,
            r#"COUNTROWS(CALCULATETABLE(Sales, KEEPFILTERS([Region]="East")))"#
        ),
        0.
    );
    assert_eq!(
        value(
            &b,
            r#"VAR x=CALCULATETABLE(Sales,[Region]="East") RETURN CALCULATE(SUMX(x,[Qty]*[Price]),[Region]="West")"#
        ),
        80.
    );
    assert_eq!(
        value(
            &b,
            r#"VAR x=CALCULATETABLE(SUMMARIZE(Sales,[Region],"G",[Revenue]), REMOVEFILTERS([Region])) RETURN SUMX(x,[G])"#
        ),
        170.
    );
    assert_eq!(value(&b, "COUNTROWS(ALL([Region]))"), 2.);
    assert_eq!(value(&b, "COUNTROWS(ALLSELECTED([Region]))"), 1.);
}
#[test]
fn lookupvalue_exact_keys_alternate_and_duplicate_rules() {
    let mut b = book();
    b.add(
        crate::import::parse(
            "Fees",
            "Area;Country;Rate\nWest;DE;3\nWest;AT;4\nEast;DE;6\nEast;DE;6",
        )
        .unwrap(),
    );
    assert_eq!(
        value(
            &b,
            r#"SUMX(Sales, [Qty]*LOOKUPVALUE(Fees[Rate],Fees[Area],[Region],Fees[Country],"DE"))"#
        ),
        36.
    );
    assert_eq!(
        value(&b, r#"LOOKUPVALUE(Fees[Rate],Fees[Area],"East")"#),
        6.
    );
    assert_eq!(
        value(&b, r#"LOOKUPVALUE(Fees[Rate],Fees[Area],"West",55)"#),
        55.
    );
    assert_eq!(
        value(&b, r#"LOOKUPVALUE(Fees[Rate],Fees[Area],"North",70)"#),
        70.
    );
    let c = chart(&b, r#"LOOKUPVALUE(Fees[Rate],Fees[Area],"West")"#);
    assert!(b.analyse(&c, &b.masks(0)).1.error.is_some());
}
#[test]
fn scope_tests_distinguish_axis_from_page_filters() {
    let mut b = book();
    assert_eq!(value(&b, "ISFILTERED([Region])"), 0.);
    b.pages[0].filters = vec![filter(1, 0, "East")];
    assert_eq!(
        value(
            &b,
            "ISFILTERED([Region]) + HASONEFILTER([Region]) + ISCROSSFILTERED([Cost])"
        ),
        3.
    );
    assert_eq!(value(&b, "ISINSCOPE([Region])"), 0.);
    let mut c = chart(&b, "IF(ISINSCOPE([Region]),[Revenue],-1)");
    c.kind = Kind::Ring;
    c.x = Some(1);
    let (series, a) = b.analyse(&c, &b.masks(0));
    assert_eq!(series, [("East".into(), 110.)]);
    assert_eq!(a.total, Some(-1.));
}
#[test]
fn table_aliases_reject_invalid_arity_and_leaks() {
    let mut b = book();
    for expr in [
        "COUNTROWS(TOPN(2,Sales))",
        "COUNTROWS(TOPN(1,Sales,[Price],INVALID))",
        "COUNTROWS(SUMMARIZE(Sales))",
        "COUNTROWS(SUMMARIZECOLUMNS())",
        "COUNTROWS(ADDCOLUMNS(Sales))",
        "COUNTROWS(SELECTCOLUMNS(Sales,\"x\"))",
        "COUNTROWS(CALCULATETABLE())",
        "COUNTROWS(FILTER(Sales))",
        "COUNTROWS(TOPN(1,[Qty],[Price]))",
        "VAR v=Sales RETURN v",
        "SUMX(ADDCOLUMNS(Sales,\"X\",1,\"x\",2),[x])",
        "SUMX(ADDCOLUMNS(Sales,\"Temp\",1),[Temp])+[Temp]",
        "LOOKUPVALUE([Qty],[Region])",
        "COUNTROWS(TOPN(1,Sales,[Price],\"invalid\"))",
    ] {
        assert!(b.set_measure(0, "Check", expr).is_err(), "{expr}");
    }
}
