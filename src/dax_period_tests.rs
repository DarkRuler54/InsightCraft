use super::*;

fn invalid_expression(b: &Book, expr: &str) {
    let (_, result) = b.analyse(&chart(b, expr), &b.masks(0));
    assert!(result.error.is_some(), "{expr}");
}
#[test]
fn calendar_is_inclusive_and_bounded() {
    let b = sales();
    assert_eq!(
        value(&b, "COUNTROWS(CALENDAR(DATE(2024,2,28),DATE(2024,3,1)))"),
        3.
    );
    assert_eq!(
        value(
            &b,
            "VAR d=CALENDAR(DATE(2024,2,28),DATE(2024,3,1)) RETURN SUMX(d,DAY([Date]))"
        ),
        58.
    );
    assert_eq!(
        value(
            &b,
            "COUNTROWS(FILTER(CALENDAR(DATE(2024,1,1),DATE(2024,12,31)),MONTH([Date])=2))"
        ),
        29.
    );
    for expr in [
        "COUNTROWS(CALENDAR(DATE(2025,1,1),DATE(2024,1,1)))",
        "COUNTROWS(CALENDAR(DATE(1901,1,1),DATE(3000,1,1)))",
        "COUNTROWS(CALENDAR(BLANK(),DATE(2024,1,1)))",
    ] {
        invalid_expression(&b, expr)
    }
}

#[test]
fn date_table_materialization_groups_and_preserves_lineage() {
    let mut b = Book::default();
    b.add(
        crate::import::parse(
            "T",
            "Day;Qty\n2024-06-30;1\n2024-07-01;2\n2024-07-01;4\n2024-12-31;8\n2025-01-02;16",
        )
        .unwrap(),
    );
    assert_eq!(
        value(&b, "COUNTROWS(DATESBETWEEN([Day],BLANK(),DATE(2024,7,1)))"),
        2.
    );
    assert_eq!(
        value(
            &b,
            "SUMX(DATESBETWEEN([Day],BLANK(),DATE(2024,7,1)),SUM([Qty]))"
        ),
        7.
    );
    assert_eq!(
        value(&b, "COUNTROWS(DATESINPERIOD([Day],MAX([Day]),-1,YEAR))"),
        4.
    );
    assert_eq!(value(&b, "COUNTROWS(PREVIOUSMONTH([Day]))"), 0.);
    assert_eq!(value(&b, "COUNTROWS(DATESMTD([Day]))"), 1.);
    assert_eq!(value(&b, "COUNTROWS(DATESQTD([Day]))"), 1.);
    assert_eq!(value(&b, r#"COUNTROWS(DATESYTD([Day],"6/30"))"#), 3.);
    assert_eq!(
        value(
            &b,
            r#"VAR d=DATESYTD([Day],"30.06") RETURN CALCULATE(SUM([Qty]),d)"#
        ),
        30.
    );
    assert_eq!(value(&b, r#"TOTALYTD(SUM([Qty]),[Day],"6-30")"#), 30.);
    assert_eq!(
        value(&b, r#"TOTALYTD(SUM([Qty]),[Day],[Qty]>3,"6/30/2025")"#),
        28.
    );
    for expr in [
        r#"TOTALYTD(SUM([Qty]),[Day],"6/31")"#,
        r#"COUNTROWS(DATESYTD([Day],"13-01"))"#,
        "COUNTROWS(DATEADD([Day]))",
        "COUNTROWS(DATESINPERIOD([Day]))",
        "COUNTROWS(DATESBETWEEN())",
    ] {
        invalid_expression(&b, expr)
    }
}
#[test]
fn keepfilters_intersects_virtual_sets() {
    let mut b = sales();
    b.pages[0].filters.push(filter(1, 0, "West"));
    assert_eq!(
        value(
            &b,
            r#"CALCULATE(COUNTROWS(),KEEPFILTERS(TREATAS({"East"},[Region])))"#
        ),
        0.
    );
    assert_eq!(
        value(
            &b,
            r#"CALCULATE(COUNTROWS(),KEEPFILTERS(VALUES([Region])))"#
        ),
        3.
    );
}

#[test]
fn irregular_cashflow_and_discount_agree() {
    let mut b = Book::default();
    b.add(
        crate::import::parse(
            "Cash",
            "Day;EUR\n2025-01-01;-1000\n2025-07-14;230\n2026-03-16;950",
        )
        .unwrap(),
    );
    let rate = value(&b, "XIRR(Cash,[EUR],[Day])");
    assert!((0.1..0.2).contains(&rate));
    let expected = -1000. + 230. / 1.09_f64.powf(194. / 365.) + 950. / 1.09_f64.powf(439. / 365.);
    assert!((value(&b, "XNPV(Cash,[EUR],[Day],0.09)") - expected).abs() < 1e-8);
    assert!(
        value(
            &b,
            "VAR r=XIRR(Cash,[EUR],[Day],0.03) RETURN XNPV(Cash,[EUR],[Day],r)"
        )
        .abs()
            < 1e-7
    );
    assert_eq!(value(&b, "XIRR(Cash,ABS([EUR]),[Day],,77)"), 77.);
    assert_eq!(value(&b, "XIRR(Cash,[EUR],DATE(2024,1,1),0.1,42)"), 42.);
    invalid_expression(&b, "XNPV(Cash,[EUR],[Day],-1)");
    invalid_expression(&b, "XIRR(Cash,ABS([EUR]),[Day])");
    invalid_expression(&b, "XIRR(Cash,[EUR])");
}
#[test]
fn cashflow_aliases_and_negative_rate() {
    let b = sales();
    let expr = r#"VAR CF=UNION(ROW("D",DATE(2025,1,1),"P",-100),ROW("D",DATE(2026,1,1),"P",75)) RETURN XIRR(CF,[P],[D])"#;
    assert!((value(&b, expr) + 0.25).abs() < 1e-9);
    assert!((value(&b, "GEOMEANX({1,4,16},[Value])") - 4.).abs() < 1e-9);
    assert_eq!(value(&b, r#"COUNTAX({"A",BLANK(),"B"},[Value])"#), 2.);
    invalid_expression(&b, "GEOMEANX({-4,9},[Value])");
}
#[test]
fn nonblank_search_sorts_keys_and_keeps_group_scope() {
    let mut b = Book::default();
    b.add(
        crate::import::parse(
            "T",
            "Day;Amt\n2025-06-30;1\n2025-01-04;10\n2025-06-30;2\n2025-01-01;0\n2025-12-31;0",
        )
        .unwrap(),
    );
    let amount = "IF(SUM([Amt])>0,SUM([Amt]),BLANK())";
    assert_eq!(
        value(&b, &format!("DAY(FIRSTNONBLANK([Day],{amount}))")),
        4.
    );
    assert_eq!(
        value(&b, &format!("MONTH(LASTNONBLANK([Day],{amount}))")),
        6.
    );
    assert_eq!(
        value(&b, &format!("FIRSTNONBLANKVALUE([Day],{amount})")),
        10.
    );
    assert_eq!(value(&b, &format!("LASTNONBLANKVALUE([Day],{amount})")), 3.);
    assert_eq!(
        value(
            &b,
            &format!("CALCULATE(SUM([Amt]),LASTNONBLANK([Day],{amount}))")
        ),
        3.
    );
    assert_eq!(value(&b, "ISBLANK(FIRSTNONBLANK([Day],BLANK()))"), 1.);
}

#[test]
fn date_literals_offsets_and_calendar_boundaries() {
    let b = sales();
    assert_eq!(value(&b, r#"DAY(dt"2024-03-01"-1)"#), 29.);
    assert_eq!(value(&b, r#"YEAR(1+DATEVALUE("31.12.2024"))"#), 2025.);
    assert_eq!(value(&b, "DATE(2024,3,1)-DATE(2024,2,28)"), 2.);
    assert_eq!(
        value(&b, "COUNTROWS(CALENDAR(MAX([Date])-6,MAX([Date])))"),
        7.
    );
    assert_eq!(
        value(&b, "COUNTROWS(FILTER(Sales,[Date]>=DATE(2026,1,1)))"),
        3.
    );
    invalid_expression(&b, "YEAR(DATE(1,1,1)-1)");
    invalid_expression(&b, "YEAR(DATE(9999,12,31)+1)");
    invalid_expression(&b, r#"DAY(dt"2025-02-29")"#);
}
#[test]
fn comments_blank_arithmetic_and_strict_membership() {
    let b = sales();
    assert_eq!(
        value(
            &b,
            "// rows\nVAR x=COUNTROWS(Sales) /* remove tax */ RETURN x-1 -- final"
        ),
        4.
    );
    assert_eq!(value(&b, r#"LEN("/*abc*/")"#), 7.);
    assert_eq!(value(&b, "BLANK()=0"), 1.);
    assert_eq!(value(&b, "BLANK()==0"), 0.);
    assert_eq!(value(&b, "BLANK() IN {0,2}"), 0.);
    assert_eq!(value(&b, "CONTAINSROW({0,2},BLANK())"), 0.);
    assert_eq!(value(&b, "BLANK()==BLANK()"), 1.);
    assert_eq!(value(&b, "3-BLANK()"), 3.);
    assert_eq!(value(&b, "ISBLANK(BLANK()+BLANK())"), 1.);
    assert_eq!(value(&b, r#"CALCULATE(COUNTROWS(), [Region]=="East")"#), 2.);
    invalid_expression(&b, "1 /* missing terminator");
}
#[test]
fn time_table_variable_overrides_date_context_but_respects_other_filters() {
    let mut b = sales();
    b.pages[0].filters = vec![filter(0, 9, "2026-02")];
    assert_eq!(
        value(
            &b,
            "VAR p=PREVIOUSMONTH([Date]) RETURN CALCULATE(SUM([Qty]),p)"
        ),
        3.
    );
    assert_eq!(
        value(
            &b,
            "CALCULATE(COUNTROWS(),KEEPFILTERS(PREVIOUSMONTH([Date])))"
        ),
        0.
    );
    assert_eq!(value(&b, "COUNTROWS(SAMEPERIODLASTYEAR([Date]))"), 1.);
    assert_eq!(value(&b, "SUMX(DATESYTD([Date]),SUM([Qty]))"), 5.);
    b.pages[0].filters.push(filter(1, 0, "East"));
    assert_eq!(value(&b, "COUNTROWS(PREVIOUSMONTH([Date]))"), 0.);
}

#[test]
fn matching_rows_keep_columns_together_and_validate_membership() {
    let b = sales();
    assert_eq!(value(&b, r#"CONTAINS(Sales,[Region],"West",[Qty],3)"#), 1.);
    assert_eq!(value(&b, r#"CONTAINS(Sales,[Region],"East",[Qty],3)"#), 0.);
    assert_eq!(
        value(&b, r#"CONTAINS(FILTER(Sales,[Qty]>1),[Price],30)"#),
        0.
    );
    assert_eq!(value(&b, "ISEMPTY(FILTER(Sales,[Qty]>3))"), 1.);
    assert_eq!(value(&b, "ISEMPTY(DATESYTD([Date]))"), 0.);
    invalid_expression(&b, "CONTAINS(VALUES([Region]),[Qty],1)");
    invalid_expression(&b, "CALCULATE(COUNTROWS(),KEEPFILTERS(ALL()))");
    invalid_expression(&b, "CALCULATE(COUNTROWS(),KEEPFILTERS(ALLSELECTED()))");
}
#[test]
fn changing_fields_leaves_measure_comments_untouched() {
    let mut b = sales();
    b.set_measure(
        0,
        "Count",
        "/* Sales[Qty] */ SUM('Sales' /* [Qty] */ [Qty]) // [Qty]",
    )
    .unwrap();
    b.rename_measure_fields(0, "Qty", "Units");
    Arc::make_mut(&mut b.tables[0]).columns[2] = "Units".into();
    assert_eq!(
        b.measures[0].expression,
        "/* Sales[Qty] */ SUM('Sales' /* [Qty] */ [Units]) // [Qty]"
    );
    assert_eq!(value(&b, "[Count]"), 9.);
}
