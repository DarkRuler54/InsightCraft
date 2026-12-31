use super::*;
fn fixture() -> Studio {
    let mut s = Studio::new(None);
    s.book.add(import::parse("Sales","Code;Amount;Day\nA;10;2026-03-01\nB;5;2026-04-02\nC;10,0;2026-05-01\nD;2;2026-07-01\nE;;2026-08-08").unwrap());
    s
}
fn evaluate_script(s: &Studio, code: &str) -> Res<ResultTable> {
    evaluate(&s.book.tables[0], &Query::default(), code, false, &s.book)
}
fn roundtrip(s: &Studio, code: &str) -> ResultTable {
    let result = evaluate_script(s, code).unwrap_or_else(|e| panic!("{e}\n{code}"));
    let exported = m::export(&result.query.steps);
    let restored = evaluate_script(s, &exported).unwrap_or_else(|e| panic!("{e}\n{exported}"));
    assert_eq!(result.data, restored.data, "{exported}");
    assert_eq!(result.query.steps, restored.query.steps, "{exported}");
    result
}
fn codes(s: &Studio, code: &str) -> String {
    roundtrip(s, code)
        .data
        .rows
        .iter()
        .map(|r| r[0].as_str())
        .collect()
}
#[test]
fn ranking_is_stable_across_numeric_ties_and_rebinds_by_column_name() {
    let mut s = fixture();
    for (mode, expected) in [
        ("Dense", ["1", "1", "2", "3", "4"]),
        ("Competition", ["1", "1", "3", "4", "5"]),
        ("Ordinal", ["1", "2", "3", "4", "5"]),
    ] {
        let code = format!(
            r#"Table.AddRankColumn(CurrentTable, "Rank", {{"Amount", Order.Descending}}, [RankKind = RankKind.{mode}])"#
        );
        let result = roundtrip(&s, &code);
        assert_eq!(
            result.data.rows.iter().map(|r| &r[3]).collect::<Vec<_>>(),
            expected
        );
        assert_eq!(codes(&s, &code), "ACBDE");
    }
    let code = r#"Table.AddRankColumn(CurrentTable,"Rank",{{"Amount",Order.Descending},{"Code",Order.Descending}})"#;
    assert_eq!(codes(&s, code), "CABDE");
    let result = roundtrip(&s, code);
    commit(&mut s, result, false).unwrap();
    s.book = serde_json::from_str(&serde_json::to_string(&s.book).unwrap()).unwrap();
    s.book.validate().unwrap();
    refresh(
        &mut s.book,
        0,
        import::parse("New", "Amount;Day;Code\n30;2027-01-01;U\n52;2027-01-02;V").unwrap(),
    )
    .unwrap();
    assert_eq!(s.book.tables[0].rows[0], ["V", "52", "2027-01-02", "1"]);
    s.book.validate().unwrap();
}
#[test]
fn extremes_and_contiguous_ranges_stop_at_the_first_mismatch() {
    let s = fixture();
    for (code, expected) in [
        (r#"Table.MaxN(CurrentTable,"Amount",3)"#, "ACB"),
        (r#"Table.MinN(CurrentTable,"Amount",2)"#, "ED"),
        (
            r#"Table.MaxN(CurrentTable,"Amount",each [Amount] > 4)"#,
            "ACB",
        ),
        (
            r#"Table.MinN(CurrentTable,{"Amount",Order.Descending},1)"#,
            "A",
        ),
        ("Table.FirstN(CurrentTable,each [Amount] > 6)", "A"),
        ("Table.Skip(CurrentTable,each [Amount] > 6)", "BCDE"),
        (
            "Table.LastN(CurrentTable,each [Amount] = null or [Amount] < 6)",
            "DE",
        ),
        (
            "Table.RemoveLastN(CurrentTable,each [Amount] = null or [Amount] < 6)",
            "ABC",
        ),
        ("Table.Skip(CurrentTable)", "BCDE"),
        ("Table.RemoveLastN(CurrentTable)", "ABCD"),
        ("Table.RemoveRows(CurrentTable,2)", "ABDE"),
        ("Table.RemoveRows(CurrentTable,1,2)", "ADE"),
        ("Table.RemoveRows(CurrentTable,5000,3)", "ABCDE"),
        ("Table.AlternateRows(CurrentTable,1,1,1)", "ACE"),
        ("Table.AlternateRows(CurrentTable,0,2,1)", "C"),
        ("Table.AlternateRows(CurrentTable,2,3,0)", "AB"),
        ("Table.AlternateRows(CurrentTable,0,0,5)", "ABCDE"),
        (
            "Table.Buffer(CurrentTable,[BufferMode=BufferMode.Delayed])",
            "ABCDE",
        ),
        ("let S=CurrentTable, B=Table.Buffer(S) in B", "ABCDE"),
    ] {
        assert_eq!(codes(&s, code), expected, "{code}");
    }
}
#[test]
fn profile_handles_numeric_text_null_and_empty_columns_and_refreshes() {
    let mut s = fixture();
    let data = roundtrip(&s, "Table.Profile(CurrentTable)");
    assert_eq!(data.data.rows[0], ["Code", "A", "E", "", "", "5", "0", "5"]);
    assert_eq!(data.data.rows[1][..4], ["Amount", "2", "10", "6,75"]);
    assert_eq!(data.data.rows[1][5..], ["5", "1", "4"]);
    assert!((number(&data.data.rows[1][4]).unwrap() - (46.75_f64 / 3.).sqrt()).abs() < 1e-10);
    commit(&mut s, data, false).unwrap();
    s.book = serde_json::from_str(&serde_json::to_string(&s.book).unwrap()).unwrap();
    s.book.validate().unwrap();
    refresh(
        &mut s.book,
        0,
        import::parse("Sales", "Day;Code;Amount\n2027-01-01;B;\n2027-02-02;C;").unwrap(),
    )
    .unwrap();
    assert_eq!(
        s.book.tables[0].rows[1],
        ["Amount", "", "", "", "", "2", "2", "1"]
    );
    let empty = roundtrip(&fixture(), "Table.Profile(Table.FirstN(CurrentTable,0))");
    assert_eq!(empty.data.rows[0], ["Code", "", "", "", "", "0", "0", "0"]);
}
#[test]
fn literal_parameters_do_not_capture_fields_or_execute_as_expressions() {
    let s = fixture();
    let script = r##"let Amount=5, Since=#date(2026,4,1), Codes={"A","B","C"}, #"Top N"=2,
    Source=CurrentTable,
    Valid=Table.SelectRows(Source,each [Amount]>=Amount and [Day]>=Since and List.Contains(Codes,[Code])),
    Best=Table.MaxN(Valid,"Amount",#"Top N")
    in Best"##;
    assert_eq!(codes(&s, script), "CB");
    assert_eq!(
        codes(&s, "let N=1 in Table.FirstN(Table.Skip(CurrentTable,N),N)"),
        "B"
    );
    let result = roundtrip(
        &s,
        r#"let P="a,b) in Web.Contents(""x"")" in Table.PrefixColumns(CurrentTable,P)"#,
    );
    assert_eq!(result.data.columns[0], r#"a,b) in Web.Contents("x").Code"#);
    let result = roundtrip(
        &s,
        r#"Table.PrefixColumns(Table.TransformColumnNames(CurrentTable,each Text.Upper(_)), "Sales")"#,
    );
    assert_eq!(
        result.data.columns,
        ["Sales.CODE", "Sales.AMOUNT", "Sales.DAY"]
    );
}
#[test]
fn analytics_and_parameter_limits_are_enforced_before_commit() {
    let s = fixture();
    let before = serde_json::to_string(&s.book).unwrap();
    for code in [
        "let A=3, A=5 in Table.FirstN(CurrentTable,A)",
        "let CurrentTable=3 in Table.FirstN(CurrentTable,CurrentTable)",
        "let N=3 in Table.FirstN(CurrentTable,1)",
        "let K=File.Contents(\"ignored\") in Table.FirstN(CurrentTable,K)",
        "Table.AlternateRows(CurrentTable,1,0,0)",
        "Table.RemoveRows(CurrentTable,-1)",
        "Table.FirstN(CurrentTable,each [Unknown] = null)",
        "Table.MinN(CurrentTable,\"Missing\",1)",
        "Table.Buffer(CurrentTable,[BufferMode=BufferMode.Bad])",
        r#"Table.AddRankColumn(CurrentTable,"Code","Amount")"#,
        r#"Table.AddRankColumn(CurrentTable,"Rank",{{"Amount"},{"Amount"}})"#,
        r#"Table.AddRankColumn(CurrentTable,"Rank","Amount",[RankKind=RankKind.Other])"#,
    ] {
        assert!(evaluate_script(&s, code).is_err(), "accepted {code}");
    }
    let oversized = format!(
        "let L=\"{}\" in Table.SelectColumns(CurrentTable,{{L,L,L}})",
        "A".repeat(90000)
    );
    assert!(m::compile(&oversized).is_err());
    assert_eq!(before, serde_json::to_string(&s.book).unwrap());
}
#[test]
fn templates_are_replayable_with_escaped_column_names() {
    let mut s = fixture();
    Arc::make_mut(&mut s.book.tables[0]).columns[1] = "Price]\"#(lf)".into();
    for kind in 10..=17 {
        let text = m::recipe(&s.book.tables[0].columns, 1, kind, "de-DE");
        roundtrip(&s, &text);
    }
    assert!(s.history.is_empty());
    assert!(!s.dirty);
}

#[test]
fn percentile_and_mode_handle_interpolation_duplicates_and_boundaries() {
    let s = fixture();
    let code = r#"let Probability=0.25 in Table.Group(CurrentTable,{},{
        {"Inc",each List.Percentile([Amount],Probability)},
        {"Exc",each List.Percentile([Amount],Probability,[PercentileMode=PercentileMode.ExcelExc])},
        {"Disc",each List.Percentile([Amount],Probability,[PercentileMode=PercentileMode.SqlDisc])},
        {"Cont",each List.Percentile([Amount],Probability,[PercentileMode=PercentileMode.SqlCont])},
        {"Low",each List.Percentile([Amount],0)},
        {"High",each List.Percentile([Amount],1)},
        {"Text",each List.Mode([Code]),type text},
        {"Frequent",each List.Mode([Amount])}
    })"#;
    let data = roundtrip(&s, code);
    assert_eq!(
        data.data.rows[0],
        ["4,25", "2,75", "2", "4,25", "2", "10", "E", "10,0"]
    );
    for arg in [
        "-0.1",
        "1.1",
        "0.1,[PercentileMode=PercentileMode.ExcelExc]",
        "0.25,[PercentileMode=PercentileMode.Unrecognized]",
    ] {
        let code = format!(
            r#"Table.Group(CurrentTable,{{}},{{{{"Invalid",each List.Percentile([Amount],{arg})}}}})"#
        );
        assert!(evaluate_script(&s, &code).is_err(), "accepted {code}");
    }
}

fn orders_by_id() -> Studio {
    let mut s = Studio::new(None);
    s.book.add(import::parse("Orders","Code;Id\nA;9007199254740993\nB;9007199254740992\nC;9007199254740993\nD;9223372036854775807\nE;9223372036854775806").unwrap());
    s
}
#[test]
fn int64_top_bottom_rank_and_profile_preserve_distinct_keys() {
    let s = orders_by_id();
    assert_eq!(
        codes(&s, r#"Table.Sort(CurrentTable,{{"Id",Order.Ascending}})"#),
        "BACED"
    );
    assert_eq!(codes(&s, r#"Table.MaxN(CurrentTable,"Id",2)"#), "DE");
    assert_eq!(codes(&s, r#"Table.MinN(CurrentTable,"Id",2)"#), "BA");
    let r = roundtrip(
        &s,
        r#"Table.AddRankColumn(CurrentTable,"R","Id",[RankKind=RankKind.Dense])"#,
    );
    assert_eq!(
        r.data
            .rows
            .iter()
            .map(|r| r[2].as_str())
            .collect::<Vec<_>>(),
        ["1", "2", "2", "3", "4"]
    );
    let p = roundtrip(&s, "Table.Profile(CurrentTable)");
    assert_eq!(p.data.rows[1][1], "9007199254740992");
    assert_eq!(p.data.rows[1][2], "9223372036854775807");
    assert_eq!(p.data.rows[1][7], "4");
    let g = roundtrip(
        &s,
        r#"Table.Group(CurrentTable,{},{ {"Min",each List.Min([Id])}, {"Max",each List.Max([Id])}, {"Mode",each List.Mode([Id])} })"#,
    );
    assert_eq!(
        g.data.rows[0],
        [
            "9007199254740992",
            "9223372036854775807",
            "9007199254740993"
        ]
    );
}
#[test]
fn int64_filter_export_reopen_and_refresh_preserve_exact_keys() {
    let mut s = orders_by_id();
    for (op, expected) in [
        ("=", "AC"),
        ("<>", "BDE"),
        (">", "DE"),
        ("<", "B"),
        (">=", "ACDE"),
        ("<=", "ABC"),
    ] {
        assert_eq!(
            codes(
                &s,
                &format!("Table.SelectRows(CurrentTable, each [Id] {op} 9007199254740993)")
            ),
            expected
        );
    }
    assert_eq!(codes(&s,"Table.SelectRows(CurrentTable, each List.Contains({9007199254740993,9223372036854775806},[Id]))"),"ACE");
    let r = roundtrip(
        &s,
        "Table.SelectRows(CurrentTable,each [Id] = 9007199254740993)",
    );
    commit(&mut s, r, false).unwrap();
    s.book = serde_json::from_str(&serde_json::to_string(&s.book).unwrap()).unwrap();
    refresh(
        &mut s.book,
        0,
        import::parse("Updated", "Id;Code\n9007199254740992;X\n9007199254740993;Y").unwrap(),
    )
    .unwrap();
    assert_eq!(s.book.tables[0].rows, [["Y", "9007199254740993"]]);
}
