use super::*;

fn sample() -> Studio {
    let mut s = Studio::new(None);
    s.book
        .add(import::parse("Orders", "ID;Units;Town\n1;2;Bonn\n2;3;Ulm\n3;4;Köln").unwrap());
    s.book.add(
        import::parse(
            "Unit prices",
            "ID;Price;Category\n1;5;A\n1;8;B\n2;10;A\n4;7;B",
        )
        .unwrap(),
    );
    s
}
fn run(s: &Studio, code: &str, append: bool) -> Res<ResultTable> {
    let q = s.book.queries.get(s.tab).cloned().unwrap_or_default();
    evaluate(&s.book.tables[s.tab], &q, code, append, &s.book)
}
const MERGE: &str = r##"let
    S = CurrentTable,
    Join = Table.NestedJoin(S, {"ID"}, #"Unit prices", {"ID"}, "Lookup", JoinKind.LeftOuter),
    Expanded = Table.ExpandTableColumn(Join, "Lookup", {"Price", "Category"}, {"Cost", "Group"})
in Expanded"##;

#[test]
fn nested_join_expands_duplicates_reopens_and_refreshes_in_both_directions() {
    let mut s = sample();
    let preview = run(&s, MERGE, false).unwrap();
    assert_eq!(
        preview.data.rows,
        vec![
            ["1", "2", "Bonn", "5", "A"],
            ["1", "2", "Bonn", "8", "B"],
            ["2", "3", "Ulm", "10", "A"],
            ["3", "4", "Köln", "", ""]
        ]
    );
    let script = m::export(&preview.query.steps);
    assert_eq!(run(&s, &script, false).unwrap().data, preview.data);
    assert!(Preview::new(&s.book, 0, run(&s, MERGE, false).unwrap()).copy_required);
    commit(&mut s, preview, true).unwrap();
    assert_eq!(s.tab, 2);
    assert!(can_delete(&s.book, 0).is_err());
    assert!(can_delete(&s.book, 1).is_err());
    assert!(can_delete(&s.book, 2).is_ok());
    let saved = serde_json::to_string(&s.book).unwrap();
    s.book = serde_json::from_str(&saved).unwrap();
    s.book.validate().unwrap();
    assert_eq!(run(&s, &script, false).unwrap().data, *s.book.tables[2]);
    refresh(
        &mut s.book,
        1,
        import::parse("A", "ID;Price;Category\n3;13;B").unwrap(),
    )
    .unwrap();
    assert_eq!(
        s.book.tables[2].rows,
        vec![
            ["1", "2", "Bonn", "", ""],
            ["2", "3", "Ulm", "", ""],
            ["3", "4", "Köln", "13", "B"]
        ]
    );
    refresh(
        &mut s.book,
        0,
        import::parse("B", "ID;Units;Town\n3;6;Linz").unwrap(),
    )
    .unwrap();
    assert_eq!(s.book.tables[2].rows, vec![["3", "6", "Linz", "13", "B"]]);
    s.book.validate().unwrap();
    assert!(refresh(&mut s.book, 2, Table::default()).is_err());
}

#[test]
fn all_join_kinds_and_multi_key_match_are_stable() {
    let s = sample();
    for (kind, count, width) in [
        ("Inner", 3, 5),
        ("LeftOuter", 4, 5),
        ("RightOuter", 4, 5),
        ("FullOuter", 5, 5),
        ("LeftSemi", 2, 3),
        ("LeftAnti", 1, 3),
    ] {
        let script =
            format!(r##"Table.Join(CurrentTable, "ID", #"Unit prices", "ID", JoinKind.{kind})"##);
        let result = run(&s, &script, false).unwrap();
        assert_eq!(result.data.columns.len(), width);
        assert_eq!(result.data.rows.len(), count);
        if kind == "FullOuter" {
            assert_eq!(result.data.rows[4], ["4", "", "", "7", "B"]);
        }
        assert_eq!(
            run(&s, &m::export(&result.query.steps), false)
                .unwrap()
                .data,
            result.data
        );
    }
    let script = r##"Table.Join(CurrentTable, {"ID","Town"}, #"Unit prices", {"ID","Category"}, JoinKind.LeftAnti)"##;
    assert_eq!(run(&s, script, false).unwrap().data.rows.len(), 3);
}

#[test]
fn append_unions_by_name_and_recalculates_a_chain_after_rename() {
    let mut s = sample();
    let union = run(
        &s,
        r##"Table.Combine({CurrentTable, #"Unit prices"})"##,
        false,
    )
    .unwrap();
    assert_eq!(
        union.data.columns,
        ["ID", "Units", "Town", "Price", "Category"]
    );
    assert_eq!(union.data.rows[3], ["1", "", "", "5", "A"]);
    let script = m::export(&union.query.steps);
    assert_eq!(run(&s, &script, false).unwrap().data, union.data);
    commit(&mut s, union, true).unwrap();
    s.tab = 0;
    let chain = run(
        &s,
        &format!(
            "Table.Combine({{CurrentTable, #\"{}\"}})",
            s.book.tables[2].name
        ),
        false,
    )
    .unwrap();
    commit(&mut s, chain, true).unwrap();
    assert_eq!(s.book.tables[3].rows.len(), 10);
    rename_table(&mut s.book, "Unit prices", "Prices");
    Arc::make_mut(&mut s.book.tables[1]).name = "Prices".into();
    s.book.validate().unwrap();
    refresh(
        &mut s.book,
        1,
        import::parse("X", "ID;Price;Category\n4;7;B").unwrap(),
    )
    .unwrap();
    assert_eq!(s.book.tables[2].rows.len(), 4);
    assert_eq!(s.book.tables[3].rows.len(), 7);
    assert!(m::export(&s.book.queries[2].steps).contains("Prices"));
    s.book.queries[2].input = Some(s.book.tables[3].name.clone());
    assert!(s.book.validate().is_err());
}

#[test]
fn failed_cascade_is_atomic_and_batch_refresh_avoids_transient_failure() {
    let mut s = sample();
    let script = r##"let J=Table.Join(CurrentTable, "ID", #"Unit prices", "ID"),
        V=Table.AddColumn(J,"Net",each [Price]*[Units]) in V"##;
    let result = run(&s, script, false).unwrap();
    commit(&mut s, result, true).unwrap();
    let before = serde_json::to_vec(&s.book).unwrap();
    let prices = import::parse("P", "ID;Price;Category\n1;invalid;X\n3;11;B").unwrap();
    assert!(refresh(&mut s.book, 1, prices.clone()).is_err());
    assert_eq!(serde_json::to_vec(&s.book).unwrap(), before);
    let orders = import::parse("O", "ID;Units;Town\n3;4;Mainz").unwrap();
    refresh_many(&mut s.book, vec![(1, prices), (0, orders)]).unwrap();
    assert_eq!(
        s.book.tables[2].rows,
        vec![["3", "4", "Mainz", "11", "B", "44"]]
    );
    s.tab = 1;
    let before = s.history.len();
    assert!(append(
        &mut s,
        Step::Drop {
            field: "Price".into()
        }
    )
    .is_err());
    assert_eq!(s.history.len(), before);
    s.book.validate().unwrap();
}

#[test]
fn unpivot_and_pivot_round_trip_reject_unknown_values_and_aggregate_duplicates() {
    let mut s = Studio::new(None);
    let source = import::parse("Sales", "City;Jan;Feb\nBonn;1;2\nUlm;;5").unwrap();
    s.book.add(source.clone());
    for operation in [
        r#"Table.Unpivot(CurrentTable,{"Jan","Feb"},"Month","Sales")"#,
        r#"Table.UnpivotOtherColumns(CurrentTable,{"City"},"Month","Sales")"#,
    ] {
        let u = run(&s, operation, false).unwrap();
        assert_eq!(
            u.data.rows,
            vec![
                ["Bonn", "Jan", "1"],
                ["Bonn", "Feb", "2"],
                ["Ulm", "Feb", "5"]
            ]
        );
        let back = run(
            &s,
            &format!(r#"Table.Pivot({operation},{{"Jan","Feb"}},"Month","Sales",List.Sum)"#),
            false,
        )
        .unwrap();
        assert_eq!(back.data, source);
        assert_eq!(
            run(&s, &m::export(&back.query.steps), false).unwrap().data,
            source
        );
    }
    s.book.tables[0] =
        Arc::new(import::parse("Sales", "City;Month;Sales\nBonn;Jan;3\nBonn;Jan;5").unwrap());
    for (name, expected) in [("Sum", "8"), ("Min", "3"), ("Max", "5"), ("Average", "4")] {
        let code =
            format!(r#"Table.Pivot(CurrentTable,{{"Jan","Feb"}},"Month","Sales",List.{name})"#);
        assert_eq!(
            run(&s, &code, false).unwrap().data.rows,
            vec![["Bonn", expected, ""]]
        );
    }
    assert!(run(
        &s,
        r#"Table.Pivot(CurrentTable,{"Jan"},"Month","Sales")"#,
        false
    )
    .is_err());
    assert!(run(
        &s,
        r#"Table.Pivot(CurrentTable,{"Feb"},"Month","Sales",List.Sum)"#,
        false
    )
    .is_err());
}

#[test]
fn text_expressions_are_local_unicode_safe_and_serializable() {
    let mut s = sample();
    let code = r#"let S=Table.AddColumn(CurrentTable,"Label",each if [Units]>=3 and [Town]<>null then Text.Upper([Town]) & "-" & Text.From([Units]) else "small", type text),
        L=Table.AddColumn(S,"Short",each Text.Start([Town],2)&Text.End([Town],1)),
        V=Table.AddColumn(L,"Copy",each [Town], type text)
        in V"#;
    let result = run(&s, code, false).unwrap();
    assert_eq!(result.data.rows[0][3], "small");
    assert_eq!(
        result.data.rows[2],
        ["3", "4", "Köln", "KÖLN-4", "Kön", "Köln"]
    );
    let text = m::export(&result.query.steps);
    assert_eq!(run(&s, &text, false).unwrap().data, result.data);
    commit(&mut s, result, false).unwrap();
    refresh(
        &mut s.book,
        0,
        import::parse("O", "Town;Units;ID\nBern;9;5").unwrap(),
    )
    .unwrap();
    assert_eq!(
        s.book.tables[0].rows[0],
        ["5", "9", "Bern", "BERN-9", "Ben", "Bern"]
    );
}

#[test]
fn unresolved_sources_dangling_expansions_invalid_conditions_and_nonlocal_inputs_fail() {
    let s = sample();
    for code in [
        r##"Table.Combine({CurrentTable, #"Missing"})"##,
        r##"Table.Combine({CurrentTable, Web.Contents("ignored")})"##,
        r##"Table.NestedJoin(CurrentTable, "ID", #"Unit prices","ID","Nested")"##,
        r##"Table.Join(CurrentTable, {}, #"Unit prices", {})"##,
        r##"Table.ExpandTableColumn(CurrentTable,"Unknown",{"Qty"})"##,
        r##"Table.ExpandTableColumn(Table.NestedJoin(CurrentTable,"ID",#"Unit prices","ID","Data"),"Data",{"Price"},{"ID"})"##,
        r#"Table.AddColumn(CurrentTable,"Bad",each if [ID]=1 then "foo" else Text.Upper([Missing]))"#,
        r#"Table.AddColumn(CurrentTable,"Bad",each Text.Start([Town],-1))"#,
    ] {
        assert!(run(&s, code, false).is_err(), "accepted {code}");
    }
    assert!(s.history.is_empty());
}

#[test]
fn conditional_numbers_evaluate_only_the_selected_branch() {
    let mut s = Studio::new(None);
    s.book
        .add(import::parse("Data", "Price;Units\n12;4\n4;0\n7;2").unwrap());
    let code = r#"Table.AddColumn(CurrentTable,"Unit",each if [Units] = 0 then null else [Price]/[Units],type number)"#;
    let result = run(&s, code, false).unwrap();
    assert_eq!(
        result.data.rows,
        vec![["12", "4", "3"], ["4", "0", ""], ["7", "2", "3,5"]]
    );
    let export = m::export(&result.query.steps);
    assert_eq!(run(&s, &export, false).unwrap().data, result.data);
    for invalid in [
        code.replace(" = 0", " <> 0"),
        code.replace("null", r#""no""#),
        code.replace("null", "[Missing]"),
    ] {
        assert!(run(&s, &invalid, false).is_err());
    }
}

#[test]
fn duplicate_key_expansion_fails_before_large_result_allocation() {
    let mut s = sample();
    for (table, n) in s.book.tables.iter_mut().zip([501, 500]) {
        let table = Arc::make_mut(table);
        table.rows = vec![table.rows[0].clone(); n];
    }
    let before = s.book.tables.clone();
    let err = run(&s, MERGE, false).err().unwrap();
    assert!(err.contains("128 MiB"));
    assert_eq!(s.book.tables, before);
}
#[test]
fn reshaping_an_existing_query_requires_explicit_append_and_loads_a_linked_copy() {
    let mut s = sample();
    append(
        &mut s,
        Step::Keep {
            field: "Units".into(),
            op: 2,
            term: "2".into(),
        },
    )
    .unwrap();
    assert!(run(&s, MERGE, false).is_err());
    let result = run(&s, MERGE, true).unwrap();
    assert_eq!(result.data.rows.len(), 2);
    commit(&mut s, result, true).unwrap();
    refresh(
        &mut s.book,
        0,
        import::parse("Fresh", "ID;Units;Town\n1;1;Bern\n2;4;Wien").unwrap(),
    )
    .unwrap();
    assert_eq!(s.book.tables[2].rows, vec![["2", "4", "Wien", "10", "A"]]);
    let script = m::export(&s.book.queries[2].steps);
    assert_eq!(run(&s, &script, false).unwrap().data, *s.book.tables[2]);
}

const ROLLUP: &str = r##"let
    Joined = Table.NestedJoin(CurrentTable, {"ID"}, #"Unit prices", {"ID"}, "Matches", JoinKind.LeftOuter),
    Stats = Table.AggregateTableColumn(Joined,"Matches",{
        {"Price", List.Sum, "Total"},
        {"Price", List.Count, "Count"},
        {"Price", List.Median, "Median"},
        {"Category", List.First, "First"},
        {"Category", List.Last, "Last"}
    })
in Stats"##;

fn checked(s: &Studio, script: &str) -> ResultTable {
    let result = run(s, script, false).unwrap_or_else(|e| panic!("{script}\n{e}"));
    let exported = m::export(&result.query.steps);
    let same = run(s, &exported, false).unwrap_or_else(|e| panic!("{exported}\n{e}"));
    assert_eq!(same.data, result.data, "{exported}");
    let query: Query = serde_json::from_slice(&serde_json::to_vec(&result.query).unwrap()).unwrap();
    query.formulas(&result.data, &s.book.tables).unwrap();
    result
}

#[test]
fn nested_rollups_preserve_left_grain_missing_matches_and_refresh() {
    let mut s = sample();
    let result = checked(&s, ROLLUP);
    assert_eq!(
        result.data.rows,
        vec![
            ["1", "2", "Bonn", "13", "2", "6,5", "A", "B"],
            ["2", "3", "Ulm", "10", "1", "10", "A", "A"],
            ["3", "4", "Köln", "", "0", "", "", ""]
        ]
    );
    assert_eq!(
        checked(&s, &ROLLUP.replace("LeftOuter", "Inner"))
            .data
            .rows
            .len(),
        2
    );
    commit(&mut s, result, true).unwrap();
    let before = serde_json::to_vec(&s.book).unwrap();
    s.book = serde_json::from_slice(&before).unwrap();
    assert!(refresh(
        &mut s.book,
        1,
        import::parse("Right", "ID;Price;Category\n1;bad;A").unwrap()
    )
    .is_err());
    assert_eq!(serde_json::to_vec(&s.book).unwrap(), before);
    refresh(
        &mut s.book,
        1,
        import::parse("Right", "ID;Price;Category\n1;50;A\n1;10;B").unwrap(),
    )
    .unwrap();
    assert_eq!(s.book.tables[2].rows[0][3], "60");
    assert_eq!(s.book.tables[2].rows[1][4], "0");
}
#[test]
fn nested_rollups_do_not_multiply_large_groups_or_parse_unmatched_bad_numbers() {
    let mut s = sample();
    for table in &mut s.book.tables {
        let t = Arc::make_mut(table);
        t.rows = vec![t.rows[0].clone(); 2000];
    }
    Arc::make_mut(&mut s.book.tables[1])
        .rows
        .push(vec!["99".into(), "invalid".into(), "x".into()]);
    let result = checked(&s, ROLLUP);
    assert_eq!(result.data.rows.len(), 2000);
    assert_eq!(result.data.rows.last().unwrap()[3], "10000");
    assert_eq!(result.data.rows.last().unwrap()[4], "2000");
}
#[test]
fn both_right_membership_joins_keep_right_schema_and_multiplicity() {
    let mut s = sample();
    let orders = Arc::make_mut(&mut s.book.tables[0]);
    orders.rows.push(orders.rows[0].clone());
    for (kind, keys) in [("RightSemi", vec!["1", "1", "2"]), ("RightAnti", vec!["4"])] {
        let code =
            format!(r##"Table.Join(CurrentTable, "ID", #"Unit prices", "ID", JoinKind.{kind})"##);
        let result = checked(&s, &code);
        assert_eq!(result.data.columns, s.book.tables[1].columns);
        assert_eq!(
            result
                .data
                .rows
                .iter()
                .map(|r| r[0].as_str())
                .collect::<Vec<_>>(),
            keys
        );
    }
}
#[test]
fn invalid_nested_rollups_are_atomic() {
    let s = sample();
    for code in [
        ROLLUP.replace("List.Sum", "File.Contents"),
        ROLLUP.replace("LeftOuter", "FullOuter"),
        ROLLUP.replace("List.Count", "Table.RowCount"),
        ROLLUP.replace("Total", "Count"),
        ROLLUP.replace("Price", "Unknown"),
        ROLLUP.replace("Joined,\"Matches\"", "Joined,\"Wrong\""),
        ROLLUP.replace("in Stats", "in Table.Combine({Stats,Joined})"),
    ] {
        assert!(run(&s, &code, false).is_err(), "accepted {code}");
    }
}
#[test]
fn grouping_can_treat_noncontiguous_keys_separately_and_measure_spread() {
    let mut s = sample();
    s.book.tables[0] =
        Arc::new(import::parse("Sales", "Key;Price;Item\nA;2;x\nA;4;y\nB;7;z\nA;11;w").unwrap());
    let grouped = r#"Table.Group(CurrentTable,"Key",{{"Start",each List.First([Item]),type text},{"End",each List.Last([Item])},{"Sum",each List.Sum([Price])}},GroupKind.Local)"#;
    assert_eq!(
        checked(&s, grouped).data.rows,
        vec![
            ["A", "x", "y", "6"],
            ["B", "z", "z", "7"],
            ["A", "w", "w", "11"]
        ]
    );
    assert_eq!(
        checked(&s, &grouped.replace("Local", "Global")).data.rows[0],
        ["A", "x", "w", "17"]
    );
    let stddev = r#"Table.Group(Table.FirstN(CurrentTable,2),{},{{"StdDev",each List.StandardDeviation([Price])}})"#;
    let x = number(&checked(&s, stddev).data.rows[0][0]).unwrap();
    assert!((x - 2f64.sqrt()).abs() < 1e-10);
    assert!(run(&s, &stddev.replace(",2)", ",1)"), false).is_err());
}
#[test]
fn header_promotion_demotion_and_transpose_survive_reload_but_reject_drift() {
    let mut s = sample();
    let src = "Key;Value\nCity;Bonn\nAmount;4\nState;Active";
    s.book.tables[0] = Arc::new(import::parse("Sales", src).unwrap());
    let identity = checked(
        &s,
        "Table.PromoteHeaders(Table.DemoteHeaders(CurrentTable))",
    );
    assert_eq!(identity.data, *s.book.tables[0]);
    let script = "Table.PromoteHeaders(Table.Transpose(CurrentTable),[PromoteAllScalars=true])";
    let result = checked(&s, script);
    assert_eq!(result.data.columns, ["City", "Amount", "State"]);
    assert_eq!(result.data.rows, vec![["Bonn", "4", "Active"]]);
    commit(&mut s, result, false).unwrap();
    let saved = serde_json::to_vec(&s.book).unwrap();
    s.book = serde_json::from_slice(&saved).unwrap();
    s.book.validate().unwrap();
    for bad in [
        src.replace("City", "Place"),
        src.replace("City", "Amount"),
        format!("{src}\nExtra;yes"),
    ] {
        assert!(refresh(&mut s.book, 0, import::parse("New", &bad).unwrap()).is_err());
        assert_eq!(serde_json::to_vec(&s.book).unwrap(), saved);
    }
    refresh(
        &mut s.book,
        0,
        import::parse("New", &src.replace("Bonn", "Ulm")).unwrap(),
    )
    .unwrap();
    assert_eq!(s.book.tables[0].rows[0][0], "Ulm");
}
#[test]
fn dynamic_pivot_freezes_first_seen_headings_and_handles_changed_input_order() {
    let mut s = sample();
    s.book.tables[0] = Arc::new(
        import::parse("Data", "Town;Month;Units\nUlm;Feb;4\nUlm;Jan;6\nUlm;Jan;5").unwrap(),
    );
    let script = r#"let S=CurrentTable, P=Table.Pivot(S,List.Distinct(S[Month]),"Month","Units",List.Sum) in P"#;
    let result = checked(&s, script);
    assert_eq!(result.data.columns, ["Town", "Feb", "Jan"]);
    assert_eq!(result.data.rows, vec![["Ulm", "4", "11"]]);
    for bad in [
        script.replace("S[Month]", "Other[Month]"),
        script.replace("S[Month]", "S[Town]"),
    ] {
        assert!(run(&s, &bad, false).is_err());
    }
    commit(&mut s, result, false).unwrap();
    s.book = serde_json::from_slice(&serde_json::to_vec(&s.book).unwrap()).unwrap();
    refresh(
        &mut s.book,
        0,
        import::parse("New", "Town;Month;Units\nUlm;Jan;9").unwrap(),
    )
    .unwrap();
    assert_eq!(s.book.tables[0].rows, vec![["Ulm", "", "9"]]);
    assert!(refresh(
        &mut s.book,
        0,
        import::parse("New", "Town;Month;Units\nUlm;Mar;9").unwrap()
    )
    .is_err());
    assert_eq!(s.book.tables[0].rows, vec![["Ulm", "", "9"]]);
}
fn raw_cells(values: &[&str]) -> Studio {
    let mut s = Studio::new(None);
    s.book.add(Table {
        name: "Items".into(),
        columns: vec!["ID".into(), "Cell".into(), "End".into()],
        rows: values
            .iter()
            .enumerate()
            .map(|(i, v)| vec![(i + 1).to_string(), v.to_string(), "!".into()])
            .collect(),
    });
    s
}
#[test]
fn json_document_lists_of_records_expand_to_scalar_columns_and_handle_nulls() {
    let s = raw_cells(&[
        r#"[{"name":"Köln","qty":2},{"name":"Ulm","qty":3}]"#,
        "[]",
        r#"[{"qty":5}]"#,
        "null",
    ]);
    let script = r#"let
       Json=Table.TransformColumns(CurrentTable,{{"Cell",Json.Document}}),
       Items=Table.ExpandListColumn(Json,"Cell"),
       Data=Table.ExpandRecordColumn(Items,"Cell",{"qty","name"},{"Amount","Name"})
       in Data"#;
    let result = checked(&s, script);
    assert_eq!(result.data.columns, ["ID", "Amount", "Name", "End"]);
    assert_eq!(
        result.data.rows,
        vec![
            ["1", "2", "Köln", "!"],
            ["1", "3", "Ulm", "!"],
            ["3", "5", "", "!"],
            ["4", "", "", "!"]
        ]
    );
    let single = raw_cells(&[r#"{"value":true}"#]);
    let result = checked(
        &single,
        r#"Table.ExpandRecordColumn(Table.AddColumn(CurrentTable,"r",each Json.Document([Cell]),type record),"r",{"value"})"#,
    );
    assert_eq!(result.data.rows[0], ["1", r#"{"value":true}"#, "!", "true"]);
    let list = raw_cells(&[r#"[1,2,"A",null]"#]);
    let result = checked(
        &list,
        r#"Table.ExpandListColumn(Table.TransformColumns(CurrentTable, {{"Cell", each Json.Document(_)}}), "Cell")"#,
    );
    assert_eq!(result.data.rows[3], ["1", "", "!"]);
}
#[test]
fn text_split_into_rows_keeps_delimiter_and_unicode_rules() {
    let s = raw_cells(&["ä::ß::", "Paris"]);
    let result = checked(
        &s,
        r#"Table.ExpandListColumn(Table.TransformColumns(CurrentTable,{{"Cell",each Text.Split(_,"::"),type list}}),"Cell")"#,
    );
    assert_eq!(
        result.data.rows,
        vec![
            ["1", "ä", "!"],
            ["1", "ß", "!"],
            ["1", "", "!"],
            ["2", "Paris", "!"]
        ]
    );
    let result = checked(
        &s,
        r#"Table.ExpandListColumn(Table.AddColumn(CurrentTable,"Part",each Text.Split([Cell],"::")),"Part")"#,
    );
    assert_eq!(result.data.rows[1], ["1", "ä::ß::", "!", "ß"]);
}
#[test]
fn malformed_json_and_invalid_expansion_do_not_commit_partial_output() {
    let mut s = raw_cells(&[r#"{"name":"Bonn"}"#]);
    let script = r#"Table.ExpandRecordColumn(Table.TransformColumns(CurrentTable,{{"Cell",Json.Document}}),"Cell",{"name"})"#;
    for bad in [
        script.replace("Json.Document","File.Contents"),script.replace("Json.Document","each Json.Document(Web.Contents(_))"),
        script.replace("name","ID"),script.replace("name","End"),script.replace("Cell\",{","Other\",{"),
        r#"Table.AddColumn(CurrentTable,"X",each Text.Split([Cell],","))"#.into(),
        r#"Table.ExpandListColumn(Table.TransformColumns(CurrentTable,{{"Cell",each Text.Split(_,"")}}),"Cell")"#.into(),
    ]{assert!(run(&s,&bad,false).is_err(),"accepted {bad}");}
    let result = checked(&s, script);
    commit(&mut s, result, false).unwrap();
    let before = s.book.tables.clone();
    for invalid in ["{", "[]", r#"{"name":{"x":2}}"#] {
        let sample = raw_cells(&[r#"{"name":"A"}"#, invalid]);
        assert!(refresh(&mut s.book, 0, (*sample.book.tables[0]).clone()).is_err());
        assert_eq!(before, s.book.tables);
    }
}

#[test]
fn week_functions_are_calendar_safe_including_leap_days_and_year_boundaries() {
    let s = raw_cells(&["2024-02-29", "2023-12-31", "2024-01-01"]);
    let script = r#"let
       A=Table.AddColumn(CurrentTable,"D",each Date.DayOfWeek([Cell],Day.Monday),Int64.Type),
       B=Table.AddColumn(A,"Start",each Date.StartOfWeek([Cell],1)),
       C=Table.AddColumn(B,"EndDate",each Date.EndOfWeek([Cell],Day.Monday)),
       D=Table.AddColumn(C,"Leap",each Date.IsLeapYear([Cell]),type logical),
       E=Table.AddColumn(D,"Day",each Date.DayOfYear([Cell])),
       F=Table.AddColumn(E,"Days",each Date.DaysInMonth([Cell])),
       G=Table.AddColumn(F,"Prev",each Date.AddWeeks([Cell],-1)),
       H=Table.AddColumn(G,"Q",each Date.AddQuarters([Cell],1))
       in H"#;
    let result = checked(&s, script);
    assert_eq!(
        &result.data.rows[0][3..],
        [
            "3",
            "2024-02-26",
            "2024-03-03",
            "true",
            "60",
            "29",
            "2024-02-22",
            "2024-05-29"
        ]
    );
    assert_eq!(
        &result.data.rows[1][3..],
        [
            "6",
            "2023-12-25",
            "2023-12-31",
            "false",
            "365",
            "31",
            "2023-12-24",
            "2024-03-31"
        ]
    );
    assert_eq!(result.data.rows[2][3], "0");
    assert!(run(&s, &script.replace("Day.Monday", "7"), false).is_err());
    assert!(run(&s, &script.replace("Day.Monday", "Day.Fake"), false).is_err());
}

#[test]
fn local_templates_bind_quoted_fields_and_validate_after_serde() {
    for (kind, input) in [
        (4, "NewName"),
        (5, "name"),
        (6, "Header"),
        (7, "A,B"),
        (8, "[1,2,3]"),
        (9, r#"{"id":2,"name":"X"}"#),
    ] {
        let mut s = raw_cells(&[input]);
        Arc::make_mut(&mut s.book.tables[0]).columns[1] = "Data\"#(lf)".to_string();
        let code = m::recipe(&s.book.tables[0].columns, 1, kind, "de-DE");
        let data = checked(&s, &code).data;
        assert_eq!(
            data.rows.len(),
            match kind {
                4 => 0,
                5 | 7 => 2,
                6 | 8 => 3,
                _ => 1,
            }
        );
    }
}

#[test]
fn scalar_replacement_and_optional_fields_survive_roundtrip() {
    let s = raw_cells(&["", "1,5", "false", "01", "1"]);
    let script = r#"let A=Table.ReplaceValue(CurrentTable,null,0,Replacer.ReplaceValue,{"Cell"}),
      B=Table.ReplaceValue(A,1.5,2.5,Replacer.ReplaceValue,{"Cell"}),
      C=Table.ReplaceValue(B,false,true,Replacer.ReplaceValue,{"Cell"}),
      D=Table.ReplaceValue(C,"1",null,Replacer.ReplaceValue,{"Cell"}),
      P=Table.SelectColumns(D,{"Cell","Missing","ID"},MissingField.UseNull)
      in P"#;
    let result = checked(&s, script);
    assert_eq!(result.data.columns, ["Cell", "Missing", "ID"]);
    assert_eq!(
        result.data.rows,
        vec![
            ["0", "", "1"],
            ["2,5", "", "2"],
            ["true", "", "3"],
            ["01", "", "4"],
            ["", "", "5"]
        ]
    );
    let ignored = checked(&s, &script.replace("UseNull", "Ignore"));
    assert_eq!(ignored.data.columns, ["Cell", "ID"]);
    for bad in [
        script.replace("UseNull", "Error"),
        script.replace("ReplaceValue,{", "ReplaceText,{"),
        script.replace("Missing", "Cell"),
    ] {
        assert!(run(&s, &bad, false).is_err(), "accepted {bad}");
    }
}
#[test]
fn projected_combine_and_branch_results_keep_schema_and_reject_wrong_fusion() {
    let s = sample();
    let result = checked(
        &s,
        r##"Table.Combine({CurrentTable,#"Unit prices"},{"Price","Town","Extra"})"##,
    );
    assert_eq!(result.data.columns, ["Price", "Town", "Extra"]);
    assert_eq!(result.data.rows[0], ["", "Bonn", ""]);
    assert_eq!(result.data.rows[3], ["5", "", ""]);
    let bad = r##"let
       J=Table.NestedJoin(CurrentTable, "ID", #"Unit prices", "ID", "Matches"),
       S=CurrentTable,
       A=Table.AggregateTableColumn(S,"Matches",{{"Price",List.Sum,"Total"}})
       in Table.Combine({J,A})"##;
    assert!(run(&s, bad, false).is_err());
    let json = raw_cells(&["[1,2]"]);
    let wrong = r#"Table.ExpandListColumn(Table.TransformColumns(CurrentTable,{{"Cell",Json.Document,type record}}),"Cell")"#;
    assert!(run(&json, wrong, false).is_err());
}
