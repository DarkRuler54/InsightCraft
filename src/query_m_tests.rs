use super::*;
fn sample() -> Studio {
    let mut s = Studio::new(None);
    s.book.add(import::parse("Orders","Region;Price;Day;City\nDE;4;2024-01-31;Köln\nDE;7;2024-02-29;Bonn\nAT;3;2024-03-01;Wien\nBE;5;2024-03-31;Gent").unwrap());
    s.book.add(
        import::parse(
            "City names",
            "Region;Label;Active\nAT;Austria;true\nDE;Germany;true\nBE;Belgium;false",
        )
        .unwrap(),
    );
    s
}
fn run(s: &Studio, code: &str) -> Res<ResultTable> {
    let q = s.book.queries.get(s.tab).cloned().unwrap_or_default();
    evaluate(&s.book.tables[s.tab], &q, code, false, &s.book)
}
fn roundtrip(s: &Studio, code: &str) -> ResultTable {
    let result = run(s, code).unwrap();
    let rendered = m::export(&result.query.steps);
    let same = run(s, &rendered).unwrap_or_else(|e| panic!("{e}\n{rendered}"));
    assert_eq!(same.data, result.data, "{rendered}");
    result
}
const REUNION: &str = r##"let
    Source=CurrentTable,
    Large=Table.SelectRows(Source,each [Price]>=5),
    Small=Table.SelectRows(Source,each [Price]<5),
    A=Table.AddColumn(Large,"Size",each "large"),
    B=Table.AddColumn(Small,"Size",each "small"),
    Both=Table.Combine({A,B})
in Table.Sort(Both, {{"Price",Order.Descending}})"##;
const LOOKUP: &str = r##"let
    Source=CurrentTable,
    Valid=Table.SelectRows(#"City names", each [Active]="true"),
    Reference=Table.RemoveColumns(Valid,{"Active"}),
    Matched=Table.NestedJoin(Source,{"Region"},Reference,{"Region"},"All",JoinKind.Inner),
    Open=Table.ExpandTableColumn(Matched,"All",{"Label"},{"Country"})
in Open"##;

#[test]
fn branch_shared_input_split_and_rejoin_survives_storage_and_reload() {
    let mut s = sample();
    let result = roundtrip(&s, REUNION);
    assert_eq!(
        result.data.rows[0],
        ["DE", "7", "2024-02-29", "Bonn", "large"]
    );
    assert_eq!(result.data.rows[3][4], "small");
    assert!(result.query.input.is_none());
    commit(&mut s, result, false).unwrap();
    let saved = serde_json::to_string(&s.book).unwrap();
    s.book = serde_json::from_str(&saved).unwrap();
    s.book.validate().unwrap();
    refresh(
        &mut s.book,
        0,
        import::parse(
            "New",
            "Day;Price;City;Region\n2027-01-01;9;Rome;IT\n2027-01-01;1;Bern;CH",
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        s.book.tables[0].rows[1],
        ["CH", "1", "2027-01-01", "Bern", "small"]
    );
    s.book.validate().unwrap();
}
#[test]
fn local_lookup_filters_are_persisted_renamed_and_replayed() {
    let mut s = sample();
    let result = roundtrip(&s, LOOKUP);
    assert_eq!(result.data.rows.len(), 3);
    assert_eq!(result.data.rows[0][4], "Germany");
    commit(&mut s, result, true).unwrap();
    assert!(can_delete(&s.book, 1).is_err());
    let saved = serde_json::to_string(&s.book).unwrap();
    s.book = serde_json::from_str(&saved).unwrap();
    rename_table(&mut s.book, "City names", "Reference");
    Arc::make_mut(&mut s.book.tables[1]).name = "Reference".into();
    s.book.validate().unwrap();
    refresh(
        &mut s.book,
        1,
        import::parse("New", "Region;Label;Active\nBE;Belgique;true").unwrap(),
    )
    .unwrap();
    assert_eq!(
        s.book.tables[2].rows,
        vec![["BE", "5", "2024-03-31", "Gent", "Belgique"]]
    );
    let script = m::export(&s.book.queries[2].steps);
    assert_eq!(run(&s, &script).unwrap().data, *s.book.tables[2]);
    assert!(can_delete(&s.book, 1).is_err());
}

#[test]
fn boolean_precedence_negation_membership_dates_and_text_comparers() {
    let s = sample();
    let code = r#"let Filtered=Table.SelectRows(CurrentTable, each
       [Region]="BE" or List.Contains({"de","at"}, [Region], Comparer.OrdinalIgnoreCase)
       and not Text.StartsWith([City],"b",Comparer.OrdinalIgnoreCase)
       and [Day]<#date(2024,3,1)),
       Seen=Table.AddColumn(Filtered,"Label",each if (Text.Length([City])=4 or [Region]="AT") and not List.Contains({4,9},[Price]) then "ok" else "other")
       in Seen"#;
    let out = roundtrip(&s, code);
    assert_eq!(
        out.data.rows,
        vec![
            ["DE", "4", "2024-01-31", "Köln", "other"],
            ["BE", "5", "2024-03-31", "Gent", "ok"]
        ]
    );
    assert!(run(&s, &code.replace("2024,3,1", "2023,2,29")).is_err());
}

#[test]
fn culture_conversion_and_error_policies_are_explicit_and_atomic() {
    let mut s = Studio::new(None);
    s.book
        .add(import::parse("Data", "Price;Valid\n1.234,50;TRUE\nbad;False\n123,4;true").unwrap());
    let types = r#"Table.TransformColumnTypes(CurrentTable,{{"Price",type number},{"Valid",type logical}},"de-DE")"#;
    assert!(run(&s, types).is_err());
    let result = roundtrip(
        &s,
        &format!(r#"let T={types}, Fixed=Table.ReplaceErrorValues(T,{{{{"Price",0}}}}) in Fixed"#),
    );
    assert_eq!(
        result.data.rows,
        vec![["1234,5", "true"], ["0", "false"], ["123,4", "true"]]
    );
    assert_eq!(
        roundtrip(&s, &format!("Table.RemoveRowsWithErrors({types})"))
            .data
            .rows
            .len(),
        2
    );
    commit(&mut s, result, false).unwrap();
    let old = s.book.tables.clone();
    assert!(refresh(
        &mut s.book,
        0,
        import::parse("Bad", "Price;Valid\n3;invalid").unwrap()
    )
    .is_err());
    assert_eq!(s.book.tables, old);
    refresh(
        &mut s.book,
        0,
        import::parse("Updated", "Price;Valid\ninvalid;TRUE").unwrap(),
    )
    .unwrap();
    assert_eq!(s.book.tables[0].rows, vec![["0", "true"]]);
}

#[test]
fn date_offsets_truncate_to_calendar_bounds_and_parse_guards_are_local() {
    let s = sample();
    let code = r#"let
       Clean=Table.TransformColumns(CurrentTable, {{"City",each Text.Proper(_),type text},{"Price",each try Number.FromText(_,"en-US") otherwise null,type number}}),
       NextMonth=Table.AddColumn(Clean,"Next",each Date.AddMonths([Day],1), type date),
       Back=Table.AddColumn(NextMonth,"Prev",each Date.AddDays([Day],-1),type date),
       End=Table.AddColumn(Back,"Q",each Date.EndOfQuarter([Day]),type date),
       Rescue=Table.AddColumn(End,"Fallback",each try Number.FromText([City]) otherwise 99, type number),
       Cut=Table.AddColumn(Rescue,"Y",each Text.BeforeDelimiter([Day],"-"))
       in Cut"#;
    let result = roundtrip(&s, code);
    assert_eq!(
        result.data.rows[0],
        [
            "DE",
            "4",
            "2024-01-31",
            "Köln",
            "2024-02-29",
            "2024-01-30",
            "2024-03-31",
            "99",
            "2024"
        ]
    );
    assert_eq!(result.data.rows[2][5], "2024-02-29");
    assert_eq!(result.data.rows[3][4], "2024-04-30");
    assert!(run(&s, &code.replace("en-US", "invalid")).is_err());
}

#[test]
fn branch_references_and_failure_handlers_cannot_escape_the_local_query() {
    let s = sample();
    for code in [
        "let A=B, B=CurrentTable in A",
        "let A=CurrentTable,B=Table.FirstN(A,2) in A",
        "let A=CurrentTable, B=File.Contents(A) in B",
        "let A=CurrentTable,B=Web.Contents(A) in Table.Combine({A,B})",
        "Table.RemoveRowsWithErrors(CurrentTable)",
        r#"Table.AddColumn(CurrentTable,"X",each try Expression.Evaluate([Town]) otherwise "x")"#,
        r#"Table.AddColumn(CurrentTable,"X",each Date.AddDays([Day],99999999999))"#,
        r#"Table.SelectRows(CurrentTable,each List.Contains({"A"},[Region],Comparer.Unknown))"#,
    ] {
        assert!(run(&s, code).is_err(), "accepted {code}");
    }
    assert!(s.history.is_empty());
}

#[test]
fn grouping_with_lists_and_slicing_preserve_column_alignment() {
    let s = sample();
    let code = r#"let Stats=Table.Group(CurrentTable,{"Region"},{
        {"N",each List.Count([Price]),Int64.Type},
        {"Present",each List.NonNullCount([City])},
        {"Cities",each List.Count(List.Distinct([City]))},
        {"Median",each List.Median([Price])},
        {"Product",each List.Product([Price])}
    }), Rev=Table.ReverseRows(Stats), Last=Table.LastN(Rev,2), Head=Table.RemoveLastN(Last,0),
    Cut=Table.Range(Head,1,1), Copy=Table.DuplicateColumn(Cut,"Region","Copy"),
    Reordered=Table.ReorderColumns(Copy,{"Product","Region"}) in Reordered"#;
    let result = roundtrip(&s, code);
    assert_eq!(
        result.data.columns,
        ["Product", "N", "Present", "Cities", "Median", "Region", "Copy"]
    );
    assert_eq!(
        result.data.rows,
        vec![["28", "2", "2", "2", "5,5", "DE", "DE"]]
    );
}

#[test]
fn editor_templates_use_real_columns_and_require_a_preview() {
    let mut s = sample();
    Arc::make_mut(&mut s.book.tables[0]).columns[1] = "Price]\"#(lf)".into();
    for (kind, col) in [(0, 0), (1, 1), (2, 2), (3, 3)] {
        let text = m::recipe(&s.book.tables[0].columns, col, kind, "de-DE");
        let result = roundtrip(&s, &text);
        if kind == 2 {
            assert_eq!(result.data.rows[0].last().unwrap(), "2024-01-31");
        }
        if kind == 3 {
            assert_eq!(result.data.rows[0], ["4", "4", "4"]);
        }
    }
    assert!(s.history.is_empty());
    assert!(!s.dirty);
}
#[test]
fn boolean_depth_and_list_length_are_bounded() {
    let s = sample();
    let deep = format!(
        "Table.SelectRows(CurrentTable,each {}[Region] = null{})",
        "(".repeat(80),
        ")".repeat(80)
    );
    assert!(run(&s, &deep).is_err());
    let list = format!(
        "Table.SelectRows(CurrentTable,each List.Contains({{{}1}},[Price]))",
        "0,".repeat(256)
    );
    assert!(run(&s, &list).is_err());
}
