use super::*;

fn invalid(b: &Book, expr: &str) {
    let c = chart(b, expr);
    assert!(b.analyse(&c, &b.masks(0)).1.error.is_some(), "{expr}");
}

#[test]
fn sets_preserve_duplicate_counts_and_compare_values_by_position() {
    let b = sales();
    assert_eq!(
        value(
            &b,
            r#"COUNTROWS(UNION(VALUES([Region]),VALUES([Region]),VALUES([Region])))"#
        ),
        6.
    );
    assert_eq!(
        value(
            &b,
            r#"COUNTROWS(DISTINCT(UNION(VALUES([Region]),VALUES([Region]))))"#
        ),
        2.
    );
    assert_eq!(
        value(
            &b,
            r#"COUNTROWS(DISTINCT(SELECTCOLUMNS(Sales,"R",[Region])))"#
        ),
        2.
    );
    assert_eq!(
        value(
            &b,
            r#"COUNTROWS(INTERSECT(SELECTCOLUMNS(Sales,"R",[Region]),VALUES([Region])))"#
        ),
        5.
    );
    assert_eq!(
        value(
            &b,
            r#"COUNTROWS(INTERSECT(VALUES([Region]),SELECTCOLUMNS(Sales,"R",[Region])))"#
        ),
        2.
    );
    assert_eq!(
        value(
            &b,
            r#"SUMX(EXCEPT(Sales,FILTER(Sales,[Region]="West")),[Qty])"#
        ),
        3.
    );
    assert_eq!(
        value(
            &b,
            r#"VAR u=UNION(SELECTCOLUMNS(Sales,"Amount",[Qty]),SELECTCOLUMNS(Sales,"Price2",[Price])) RETURN SUMX(u,[Amount])"#
        ),
        159.
    );
    assert_eq!(
        value(
            &b,
            r#"CALCULATE(SUM([Qty]),EXCEPT(VALUES([Region]),FILTER(VALUES([Region]),[Region]="West")))"#
        ),
        3.
    );
}
#[test]
fn unrelated_projections_combine_without_leaking_row_numbers() {
    let mut b = sales();
    b.add(crate::import::parse("Additions", "Price;Zone\n1;North\n4;West\n5;South").unwrap());
    assert_eq!(
        value(
            &b,
            r#"SUMX(UNION(SELECTCOLUMNS(Sales,"Cost",[Qty]),SELECTCOLUMNS(Additions,"Extra",Additions[Price])),[Cost])"#
        ),
        19.
    );
    assert_eq!(
        value(
            &b,
            "COUNTROWS(INTERSECT(VALUES([Region]),VALUES(Additions[Zone])))"
        ),
        1.
    );
    assert_eq!(
        value(
            &b,
            "COUNTROWS(EXCEPT(VALUES([Region]),VALUES(Additions[Zone])))"
        ),
        1.
    );
    invalid(&b, "COUNTROWS(UNION(Sales,Additions))");
}
#[test]
fn membership_works_for_literals_table_variables_and_tuples() {
    let mut b = sales();
    assert_eq!(value(&b, r#"SUMX(FILTER(Sales,[Qty] IN {1,2}),[Qty])"#), 6.);
    assert_eq!(
        value(
            &b,
            r#"VAR choices=VALUES([Region]) RETURN IF("East" IN choices,1,0)"#
        ),
        1.
    );
    assert_eq!(
        value(
            &b,
            r#"CONTAINSROW(SUMMARIZE(Sales,[Region],[Price]),"East",40)"#
        ),
        1.
    );
    assert_eq!(
        value(
            &b,
            r#"CONTAINSROW(SUMMARIZE(Sales,[Region],[Price]),"East",60)"#
        ),
        0.
    );
    b.pages[0].filters.push(filter(1, 0, "West"));
    assert_eq!(
        value(&b, r#"CALCULATE(SUM([Qty]),[Region] IN {"East","North"})"#),
        3.
    );
    assert_eq!(
        value(
            &b,
            r#"CALCULATE(COUNTROWS(),KEEPFILTERS([Region] IN {"East","North"}))"#
        ),
        0.
    );
}
#[test]
fn virtual_relationship_obeys_disconnected_slicer_and_tuple_pairing() {
    let mut b = sales();
    b.add(
        crate::import::parse(
            "Selection",
            "Location;Units;Allowed\nWest;2;Y\nEast;1;N\nWest;3;N\nEast;1;N",
        )
        .unwrap(),
    );
    let tuple="CALCULATE(SUM([Qty]),TREATAS(SUMMARIZE(Selection,Selection[Location],Selection[Units]),[Region],[Qty]))";
    assert_eq!(value(&b, tuple), 6.);
    b.pages[0].filters.push(Filter {
        table: 1,
        col: 2,
        op: 0,
        term: "Y".into(),
    });
    b.pages[0].filters.push(filter(1, 0, "East"));
    assert_eq!(value(&b, tuple), 2.);
    assert_eq!(
        value(
            &b,
            "CALCULATE(SUM([Qty]),TREATAS(VALUES(Selection[Location]),Sales[Region]))"
        ),
        6.
    );
    assert_eq!(value(&b, "SUM([Qty])"), 3.);
}
#[test]
fn rankx_supports_computed_rows_and_uses_explicit_scalar_context() {
    let b = sales();
    assert_eq!(
        value(
            &b,
            r#"VAR stat=SUMMARIZE(Sales,[Region],"Units",SUM([Qty])) RETURN RANKX(stat,[Units],SUM([Qty])/2,DESC,DENSE)"#
        ),
        2.
    );
    assert_eq!(
        value(
            &b,
            r#"RANKX(SELECTCOLUMNS(Sales,"Value",[Qty]),[Value],3,1,SKIP)"#
        ),
        5.
    );
    assert_eq!(
        value(
            &b,
            r#"RANKX(SELECTCOLUMNS(Sales,"Value",[Qty]),[Value],3,ASC,DENSE)"#
        ),
        3.
    );
    assert_eq!(
        value(&b, r#"RANKX(TOPN(2,Sales,[Qty]),[Qty],1,DESC,SKIP)"#),
        4.
    );
}
#[test]
fn text_composition_unicode_and_no_alias_leakage() {
    let b = sales();
    assert_eq!(
        value(
            &b,
            r#"IF(EXACT(UPPER(TRIM("  grüße   für   " & "dich ")), "GRÜSSE FÜR DICH"),10,0)"#
        ),
        10.
    );
    assert_eq!(
        value(
            &b,
            r#"LEN(CONCATENATEX(VALUES([Region]),LOWER([Region])," · "))"#
        ),
        11.
    );
    assert_eq!(
        value(&b, r#"VALUE(LEFT("123abc",3))+VALUE(RIGHT("abc321",3))"#),
        444.
    );
    assert_eq!(value(&b, r#"VALUE(MID("€451 k",2,3))"#), 451.);
    assert_eq!(value(&b, r#"UNICODE(UNICHAR(8364))"#), 8364.);
    assert_eq!(
        value(
            &b,
            r#"EXACT(REPLACE("Hallo",2,1,"e"),SUBSTITUTE("Hella","a","o"))"#
        ),
        1.
    );
    assert_eq!(
        value(&b, r#"EXACT(SUBSTITUTE("aaab","a","X",2),"aXab")"#),
        1.
    );
    assert_eq!(
        value(&b, r#"COUNTROWS(FILTER(Sales,UPPER([Region])="west"))"#),
        3.
    );
    assert_eq!(value(&b, r#"IFERROR(VALUE("bad"),55)"#), 55.);
}
#[test]
fn wildcard_matching_uses_character_positions_and_honors_escape() {
    let b = sales();
    assert_eq!(value(&b, r#"SEARCH("Ä?b*Z","💸 xä2beyz",2,-1)"#), 4.);
    assert_eq!(value(&b, r#"CONTAINSSTRING("File?01","~?0*")"#), 1.);
    assert_eq!(value(&b, r#"CONTAINSSTRING("File101","~?0*")"#), 0.);
    assert_eq!(value(&b, r#"CONTAINSSTRINGEXACT("West","we")"#), 0.);
    assert_eq!(value(&b, r#"FIND("e","Übersee",5,0)"#), 6.);
    assert_eq!(value(&b, r#"FIND("x","Übersee",5,-1)"#), -1.);
    invalid(&b, r#"REPT("wide",1000000)"#);
    invalid(&b, r#"MID("value",0,3)"#);
}
#[test]
fn fiscal_boundaries_business_days_and_iso_weeks() {
    let mut b = sales();
    b.add(
        crate::import::parse(
            "Holidays",
            "Day;Name\n2026-01-01;Start\n2026-01-01;New Year\n2026-01-03;Sat",
        )
        .unwrap(),
    );
    assert_eq!(
        value(
            &b,
            r#"NETWORKDAYS("2026-01-01","2026-01-10",1,VALUES(Holidays[Day]))"#
        ),
        6.
    );
    assert_eq!(
        value(&b, r#"NETWORKDAYS("2026-01-10","2026-01-01",1)"#),
        -7.
    );
    assert_eq!(
        value(&b, r#"NETWORKDAYS("2026-01-04","2026-01-04",11)"#),
        0.
    );
    assert_eq!(
        value(&b, r#"NETWORKDAYS("2026-01-04","2026-01-04",17)"#),
        1.
    );
    assert_eq!(value(&b, r#"WEEKNUM("2021-01-01",21)"#), 53.);
    assert_eq!(value(&b, r#"WEEKNUM("2024-12-30",21)"#), 1.);
    assert_eq!(value(&b, r#"WEEKNUM("2021-01-04",21)"#), 1.);
}
#[test]
fn intervals_opening_closing_and_filtered_totals() {
    let mut b = Book::default();
    b.add(crate::import::parse("Ledger","Date;Balance;Type\n2025-12-31;99;A\n2026-01-01;11;B\n2026-01-02;12;A\n2026-01-31;20;B\n2026-02-01;21;A\n2026-02-28;55;B").unwrap());
    b.pages[0].filters.push(filter(0, 0, "2026-01-01"));
    assert_eq!(value(&b, "OPENINGBALANCEMONTH(SUM([Balance]),[Date])"), 99.);
    assert_eq!(value(&b, "CLOSINGBALANCEMONTH(SUM([Balance]),[Date])"), 20.);
    assert_eq!(
        value(&b, "CALCULATE(SUM([Balance]),PREVIOUSDAY([Date]))"),
        99.
    );
    assert_eq!(value(&b, "CALCULATE(SUM([Balance]),NEXTDAY([Date]))"), 12.);
    assert_eq!(
        value(
            &b,
            "CALCULATE(SUM([Balance]),PARALLELPERIOD([Date],1,MONTH))"
        ),
        76.
    );
    b.pages[0].filters = vec![filter(0, 0, "2026-02-28")];
    assert_eq!(
        value(&b, r#"TOTALYTD(SUM([Balance]),[Date],[Type]="A")"#),
        33.
    );
}
#[test]
fn financial_rounding_and_scalar_extrema() {
    let b = sales();
    assert_eq!(value(&b, "CEILING(42,5)+FLOOR(42,5)+MROUND(42,5)"), 125.);
    assert_eq!(value(&b, "TRUNC(-169,-1)+QUOTIENT(7,3)"), -158.);
    assert_eq!(value(&b, "LOG(8,2)+MIN(42,10)+MAX(9,12)"), 25.);
    assert_eq!(value(&b, "IFERROR(QUOTIENT(4,0),42)"), 42.);
}
#[test]
fn invalid_table_signatures_and_scopes_fail_cleanly() {
    let mut b = sales();
    for expr in [
        "COUNTROWS(UNION(Sales))",
        "COUNTROWS(INTERSECT(VALUES([Region]),ALL([Region],[Qty])))",
        "COUNTROWS(UNION(VALUES([Region]),VALUES([Date])))",
        "COUNTROWS(DISTINCT())",
        "CALCULATE(SUM([Qty]),TREATAS(VALUES([Region]),[Qty],[Date]))",
        "CALCULATE(SUM([Qty]),PARALLELPERIOD([Date],2,DAY))",
        "CALCULATE(SUM([Qty]),[Qty] IN {})",
        "CONTAINSROW(VALUES([Qty]),2,1)",
        "RANKX(Sales,[Qty],1,3)",
        "COUNTROWS(UNION(Sales,Sales,Sales,1))",
    ] {
        assert!(b.set_measure(0, "Invalid", expr).is_err(), "{expr}");
    }
}

#[test]
fn constructors_and_cartesian_products_have_bounded_named_columns() {
    let b = sales();
    assert_eq!(value(&b, "SUMX({1,3,5},[Value])"), 9.);
    assert_eq!(value(&b, "COUNTROWS(GENERATESERIES(0,0.3,0.1))"), 4.);
    assert_eq!(
        value(&b, "SUMX(GENERATESERIES(1,6,2),[Value]*[Value])"),
        35.
    );
    assert_eq!(
        value(
            &b,
            r#"SUMX(CROSSJOIN(SELECTCOLUMNS({1,2},"X",[Value]),SELECTCOLUMNS({10,20,30},"Y",[Value])),[X]*[Y])"#
        ),
        180.
    );
    assert_eq!(
        value(
            &b,
            r#"SUMX(UNION(ROW("X",1,"Y",4),ROW("A",2,"B",3)),[X]*[Y])"#
        ),
        10.
    );
    assert_eq!(value(&b, r#"COUNTROWS(GENERATESERIES(3,1))"#), 0.);
    for expr in [
        "COUNTROWS(GENERATESERIES(1,1000000000))",
        "COUNTROWS(GENERATESERIES(0,2,0))",
        "COUNTROWS(CROSSJOIN({1,2},{3,4}))",
        r#"COUNTROWS(CROSSJOIN(SELECTCOLUMNS(GENERATESERIES(1,501),"A",[Value]),SELECTCOLUMNS(GENERATESERIES(1,501),"B",[Value])))"#,
        r#"COUNTROWS(ROW("A",1,"a",2))"#,
        r#"CALCULATE(SUM([Qty]),{1,2})"#,
        "SUMX({1,2},[Value])+[Value]",
    ] {
        invalid(&b, expr);
    }
}
#[test]
fn disconnected_variables_and_treatas_literal_numbers() {
    let mut b = sales();
    b.add(crate::import::parse("Selection", "Location;Units\nWest;2\nEast;1").unwrap());
    assert_eq!(value(&b, "CALCULATE(SUM([Qty]),TREATAS({1,3},[Qty]))"), 5.);
    assert_eq!(
        value(&b, r#"CALCULATE(SUM([Qty]),TREATAS({"East"},[Region]))"#),
        3.
    );
    assert_eq!(
        value(
            &b,
            r#"VAR chosen=FILTER(VALUES(Selection[Location]),Selection[Location]="East") RETURN CALCULATE(SUM([Qty]),TREATAS(chosen,[Region]))"#
        ),
        3.
    );
    assert_eq!(
        value(
            &b,
            r#"VAR chosen=SELECTCOLUMNS(Selection,"Key",Selection[Units]) RETURN CALCULATE(SUM([Qty]),TREATAS(chosen,[Qty]))"#
        ),
        6.
    );
    assert_eq!(
        value(&b, r#"CALCULATE(COUNTROWS(),TREATAS({"003"},[Qty]))"#),
        0.
    );
}
#[test]
fn additional_functions_archive_and_refresh_with_edits() {
    let mut b = sales();
    b.set_measure(
        0,
        "Territory",
        r#"VAR names={"WEST","EAST"} RETURN SUMX(FILTER(Sales,UPPER([Region]) IN names), [Qty])"#,
    )
    .unwrap();
    let mut saved: Book = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(value(&saved, "[Territory]"), 9.);
    Arc::make_mut(&mut saved.tables[0]).rows[1][1] = "North".into();
    assert_eq!(value(&saved, "[Territory]"), 8.);
    assert_eq!(
        value(
            &saved,
            r#"COUNTROWS(DISTINCT(UNION(SELECTCOLUMNS(Sales,"A",UPPER([Region])),{"EAST","NORTH","SOUTH"})))"#
        ),
        4.
    );
}

#[test]
fn periodic_finance_respects_payment_timing_and_zero_rate() {
    let b = sales();
    assert_eq!(value(&b, "ROUND(PMT(0.06/12,360,200000),2)"), -1199.10);
    assert_eq!(
        value(
            &b,
            "ROUND(FV(0.06/12,360,PMT(0.06/12,360,200000),200000),2)"
        ),
        0.
    );
    assert_eq!(
        value(
            &b,
            "ROUND(PV(0.06/12,360,PMT(0.06/12,360,200000,0,1),0,1),2)"
        ),
        200000.
    );
    assert_eq!(
        value(&b, "ROUND(NPER(0.06/12,PMT(0.06/12,360,200000),200000),2)"),
        360.
    );
    assert_eq!(value(&b, "PMT(0,12,1200)"), -100.);
    assert_eq!(value(&b, "FV(0,12,-100,0,1)"), 1200.);
    assert_eq!(value(&b, "NPER(0,-100,1200)"), 12.);
    invalid(&b, "PV(0.05,10,2,3,2)");
}
#[test]
fn ordered_text_iterator_keeps_row_and_separator_scopes_separate() {
    let b = sales();
    assert_eq!(
        value(
            &b,
            r#"EXACT(CONCATENATEX(VALUES([Region]),[Region],", ",[Region],ASC),"East, West")"#
        ),
        1.
    );
    assert_eq!(
        value(
            &b,
            r#"EXACT(CONCATENATEX(SELECTCOLUMNS(Sales,"A",[Qty],"B",[Price]),[B],",", [A],DESC,[B],ASC), "10,10,40,30,60")"#
        ),
        1.
    );
    invalid(&b, r#"LEN(CONCATENATEX(Sales,[Region],",",[Region],2))"#);
}
