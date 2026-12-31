//! M editing is deliberately separate from source selection. Scripts may consume
//! the active table and other named local tables. Preview and commit use the same validated execution path.
use super::*;
#[path = "query_local_ui.rs"]
mod builder;

struct ResultTable {
    query: Query,
    data: Table,
}
fn evaluate(t: &Arc<Table>, q: &Query, text: &str, append: bool, book: &Book) -> Res<ResultTable> {
    let new_steps = m::compile(text)?;
    let scope = Scope::live(&book.tables);
    let linked = q.input.is_none() && new_steps.iter().any(|op| !cross::sources(op).is_empty());
    if linked && !q.steps.is_empty() && !append {
        return Err(tr("Für die Verknüpfung das aktuelle Ergebnis verwenden. Aktivieren Sie zuerst „An aktuelle Schritte anhängen“.","Use the current result for the join. Enable “Append to the current steps” first.").into());
    }
    let mut recipe = if linked {
        Query {
            input: Some(t.name.clone()),
            columns: t.columns.clone(),
            source: Some(t.clone()),
            ..Default::default()
        }
    } else {
        q.clone()
    };
    if q.steps.is_empty() && q.input.is_none() {
        recipe.source = Some(t.clone());
        recipe.columns = t.columns.clone();
    }
    let mut data;
    if append && !linked {
        data = (**t).clone();
        let mut formulas = q.formulas(t, &book.tables)?;
        let offset = operation_count(&q.steps);
        if offset + operation_count(&new_steps) > MAX_STEPS {
            return Err(tr("Mehr als 256 Schritte.", "More than 256 steps.").into());
        }
        for (i, s) in new_steps.iter().enumerate() {
            s.apply(&mut data, &mut formulas, scope)
                .map_err(|e| format!("{} {} · {e}", tr("Schritt", "Step"), offset + i + 1))?;
        }
        recipe.steps.extend(new_steps);
    } else {
        let source = cross::source(book, &recipe)?;
        data = (*source).clone();
        recipe.source = Some(source);
        recipe.steps = new_steps;
        recipe.run(&mut data, scope)?;
    }
    data.name.clone_from(&t.name);
    recipe.formulas(&data, &book.tables)?;
    Ok(ResultTable {
        query: recipe,
        data,
    })
}

fn would_break_references(book: &Book, tab: usize, new: &Table) -> bool {
    let old = &book.tables[tab];
    if new.columns.starts_with(&old.columns) {
        return false;
    }
    can_delete(book, tab).is_err()
        || book.pages.iter().any(|page| {
            page.filters.iter().any(|f| f.table == tab)
                || page.charts.iter().any(|c| {
                    c.kind != Kind::Text && (c.table == tab || c.options.dimension == Some(tab))
                })
        })
        || book.links.iter().any(|l| l.from == tab || l.to == tab)
        || book.measures.iter().any(|m| m.table == tab)
}

fn commit(studio: &mut Studio, result: ResultTable, copy: bool) -> Res<()> {
    let source = studio.tab;
    let mut book = studio.book.clone();
    let mut data = result.data;
    let index = if copy {
        let dest = book.tables.len();
        data.name.push_str(tr(" · Abfrage", " · Query"));
        book.add(data);
        book.bindings.resize(dest + 1, None);
        if result.query.input.is_none() {
            book.bindings[dest] = book.bindings[source].clone();
        }
        dest
    } else {
        if would_break_references(&book, source, &data) {
            return Err(tr("Die neuen Spalten ändern bestehende Verweise. Bitte das Ergebnis als neue Tabelle laden.","The new columns affect existing references. Load the result as a new table.").into());
        }
        book.tables[source] = Arc::new(data);
        source
    };
    save_query(&mut book, index, result.query);
    cascade(&mut book, &[index])?;
    book.validate()?;
    book.validate_inline_change(&studio.book, None)?;
    studio.mark();
    studio.book = book;
    studio.tab = index;
    studio.col = 0;
    studio.row = None;
    studio.search_data.clear();
    studio.safe_indices();
    studio.status = tr("M-Abfrage angewendet", "M query applied").into();
    Ok(())
}

#[derive(Clone)]
struct Preview {
    data: Arc<Table>,
    count: usize,
    start: usize,
    steps: usize,
    copy_required: bool,
}
impl Preview {
    fn new(book: &Book, tab: usize, result: ResultTable) -> Self {
        let count = result.data.rows.len();
        let copy_required = result.query.input.as_deref() == Some(&book.tables[tab].name)
            || would_break_references(book, tab, &result.data);
        Self {
            start: 0,
            data: Arc::new(result.data),
            count,
            steps: operation_count(&result.query.steps),
            copy_required,
        }
    }
    fn show(&mut self, ui: &mut Ui) {
        let t = &self.data;
        ui.strong(if locale::english() {
            format!(
                "Preview · {} rows · {} columns · {} steps",
                self.count,
                t.columns.len(),
                self.steps
            )
        } else {
            format!(
                "Vorschau · {} Zeilen · {} Spalten · {} Schritte",
                self.count,
                t.columns.len(),
                self.steps
            )
        });
        if self.copy_required {
            ui.label(tr(
                "Das Ergebnis wird als neue Tabelle geladen. Bestehende Tabellen bleiben erhalten.",
                "The result loads as a new table. Existing tables are preserved.",
            ));
        }
        if self.count > 20 {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Ab Zeile", "Start at row"));
                let mut row = self.start + 1;
                ui.add(DragValue::new(&mut row).range(1..=self.count));
                self.start = row.saturating_sub(1);
                if ui.add_enabled(self.start > 0, Button::new("◀")).clicked() {
                    self.start = self.start.saturating_sub(20);
                }
                if ui
                    .add_enabled(self.start + 20 < self.count, Button::new("▶"))
                    .clicked()
                {
                    self.start += 20;
                }
                if ui.button(tr("Ende", "End")).clicked() {
                    self.start = self.count.saturating_sub(20);
                }
                ui.label(format!(
                    "{}–{} / {}",
                    self.start + 1,
                    (self.start + 20).min(self.count),
                    self.count
                ));
            });
        }
        Frame::new()
            .fill(paper())
            .stroke((1., edge_color()))
            .corner_radius(5)
            .inner_margin(10)
            .show(ui, |ui| {
                ScrollArea::both()
                    .id_salt("m_result")
                    .max_height(240.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        Grid::new("m_sample")
                            .striped(true)
                            .min_col_width(105.)
                            .max_col_width(180.)
                            .show(ui, |ui| {
                                for c in &t.columns {
                                    ui.add(
                                        Label::new(RichText::new(c).strong().color(accent()))
                                            .truncate(),
                                    );
                                }
                                ui.end_row();
                                for row in t.rows.iter().skip(self.start).take(20) {
                                    for value in row {
                                        ui.add(
                                            Label::new(value.chars().take(256).collect::<String>())
                                                .truncate(),
                                        )
                                        .on_hover_text(
                                            value.chars().take(2048).collect::<String>(),
                                        );
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            });
        ui.small(tr("Die Vorschau zeigt 20 Zeilen pro Seite. Beim Laden wird das gesamte Ergebnis übernommen.","Preview shows up to 20 rows per page. Loading applies the complete result."));
    }
}

#[derive(Clone, Default)]
pub(super) struct Editor {
    builder: builder::Builder,
    recipe_field: usize,
    recipe_kind: usize,
    recipe_locale: usize,
    text: String,
    other_draft: String,
    append: bool,
    copy: bool,
    preview: Option<Preview>,
    error: String,
    notice: String,
    retain: bool,
    params: Vec<(String, std::ops::Range<usize>, String)>,
}
impl Editor {
    pub(super) fn new(q: &Query) -> Self {
        Self {
            // A stale original may be copied back explicitly, but it never
            // silently replaces edited GUI steps or a renamed table.
            text: q
                .script
                .as_ref()
                .filter(|s| m::compile(s).is_ok_and(|steps| steps == q.steps))
                .cloned()
                .unwrap_or_else(|| m::export(&q.steps)),
            retain: q.script.is_some(),
            other_draft: m::export(&[]),
            ..Default::default()
        }
    }
    fn switch_input(&mut self) {
        std::mem::swap(&mut self.text, &mut self.other_draft);
        self.changed();
    }
    fn changed(&mut self) {
        self.preview = None;
        self.params.clear();
        self.error.clear();
        self.notice.clear();
    }
    fn open(&mut self) -> Res<()> {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("M", &["m", "pq", "txt"])
            .pick_file()
        {
            if !["m", "pq", "txt"].iter().any(|e| extension(&p, e)) {
                return Err(
                    tr("Bitte .m, .pq oder .txt wählen.", "Choose .m, .pq or .txt.").into(),
                );
            }
            let raw = workspace::read_bounded(&p, m::MAX_BYTES as u64)?;
            let script = String::from_utf8(raw).map_err(|_| {
                tr(
                    "Bitte die Datei als UTF-8 speichern.",
                    "Save the script as UTF-8.",
                )
            })?;
            self.text = script.trim_start_matches('\u{feff}').to_owned();
            self.changed();
        }
        Ok(())
    }
    fn save(&mut self) -> Res<()> {
        if self.text.len() > m::MAX_BYTES {
            return Err(tr(
                "Maximal 256 KiB pro Skript.",
                "Maximum script size is 256 KiB.",
            )
            .into());
        }
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("M", &["m", "pq"])
            .set_file_name("Query.m")
            .save_file()
        {
            if !extension(&p, "m") && !extension(&p, "pq") {
                return Err(tr("Bitte .m oder .pq wählen.", "Choose .m or .pq.").into());
            }
            workspace::atomic(&p, self.text.as_bytes())?;
            self.notice = tr("Skript gespeichert.", "Script saved.").into();
            self.error.clear();
        }
        Ok(())
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        q: &Query,
        t: &Arc<Table>,
    ) -> bool {
        ui.add_space(6.);
        ui.strong(tr(
            "M-Editor · Power Query-Teilmenge",
            "M editor · Power Query subset",
        ));
        ui.label(tr("CurrentTable ist die Eingabe. Verketten Sie die Schritte mit let und in. Skripte laden keine Dateien und stellen keine Verbindungen her.","CurrentTable is your input. Chain steps with let and in. Scripts cannot read files or open connections."));
        ui.collapsing(tr("Unterstützte Funktionen und Grenzen","Supported functions and limits"),|ui|{
            ui.monospace("Table.Combine · Table.Join · Table.NestedJoin · Table.ExpandTableColumn\nTable.Pivot · Table.Unpivot · Table.UnpivotOtherColumns");
            ui.small(tr("Weitere Tabellen per Name im aktuellen Bericht referenzieren. Neue Verknüpfungen erzeugen eine eigene Ergebnistabelle. Ändert sich eine Eingabe, läuft die Abfrage erneut.","Reference additional tables by name in this report. New joins create a separate result table. Changing an input reruns the query."));
            ui.monospace("Table.Combine({CurrentTable, #\"Archiv\"})");
            ui.small(tr("Table.Join unterstützt Inner, LeftOuter, RightOuter, FullOuter, LeftSemi, RightSemi, LeftAnti und RightAnti. Schlüssel vergleichen Zelltexte exakt. Nach Table.NestedJoin folgt Table.ExpandTableColumn oder bei LeftOuter und Inner auch Table.AggregateTableColumn.","Table.Join supports Inner, LeftOuter, RightOuter, FullOuter, LeftSemi, RightSemi, LeftAnti and RightAnti. Keys compare exact cell text. Follow Table.NestedJoin with Table.ExpandTableColumn or use Table.AggregateTableColumn for LeftOuter and Inner."));
            ui.small(tr("Table.Pivot akzeptiert feste Überschriften oder List.Distinct über die Attributspalte. Die Abfrage speichert erkannte Überschriften. Neue Werte stoppen die Aktualisierung. Begrenzung je Umformung auf 250.000 Zeilen, vier Millionen Zellen und 128 MiB Zelltext.","Table.Pivot accepts explicit headers or List.Distinct on the attribute column. Detected headers are saved. New values stop refresh. Reshaping is limited to 250,000 rows, four million cells and 128 MiB of cell text."));
            ui.monospace("Table.PromoteHeaders · Table.DemoteHeaders · Table.Transpose\nJson.Document · Text.Split · Table.ExpandListColumn · Table.ExpandRecordColumn");
            ui.small(tr("Text.Split und Json.Document nur auf Zellen anwenden. Listen oder Datensätze direkt im nächsten Schritt erweitern. Pro JSON-Zelle höchstens 256 KiB. Als Ergebnisse sind einfache Werte zulässig.","Use Text.Split and Json.Document on cells only. Expand lists or records immediately after parsing. Each JSON cell is limited to 256 KiB. Output values must be scalar."));
            ui.small(tr("In Table.AddColumn sind if … then … else, Text.From, Text.Start, Text.End, Text.Trim, Text.Upper, Text.Lower und & möglich. Diese Ausdrücke werden beim Ausführen der Abfrage berechnet.","Table.AddColumn supports if … then … else, Text.From, Text.Start, Text.End, Text.Trim, Text.Upper, Text.Lower and &. These expressions are evaluated when the query runs."));
            ui.monospace("Table.SelectRows · Table.SelectColumns · Table.RenameColumns · Table.RemoveColumns\nTable.TransformColumnTypes · Table.TransformColumns · Table.ReplaceValue\nTable.SplitColumn · Table.CombineColumns · Table.AddColumn · Table.AddIndexColumn\nTable.Group · Table.Sort · Table.Distinct · Table.FirstN · Table.Skip\nTable.FillDown · Table.FillUp");
            ui.small(tr("Table.AddColumn unterstützt konstante Texte, Grundrechenarten, Number.Abs, Number.Round, Date.Year, Date.Month, Date.Day und Date.QuarterOfYear.", "Table.AddColumn supports constant text, arithmetic, Number.Abs, Number.Round, Date.Year, Date.Month, Date.Day and Date.QuarterOfYear."));
            ui.small(tr("Benannte Schritte können mehrfach verwendet werden. Alle Namen vor der Verwendung definieren. Höchstens 8 Millionen Zellen und 256 MiB Text in gleichzeitig benötigten Zwischentabellen.","Named steps can feed several branches. Define each name before use. Intermediate tables may hold up to 8 million cells and 256 MiB of text at once."));
            ui.small(tr("Filter und if verstehen and, or, not, Klammern, List.Contains, Text.Length, Text.Contains, Text.StartsWith und Text.EndsWith. Für Textvergleiche ist Comparer.OrdinalIgnoreCase möglich. Leere Zellen entsprechen null. Datumsvergleich mit #date(2025, 1, 1).","Filters and if support and, or, not, parentheses, List.Contains, Text.Length, Text.Contains, Text.StartsWith and Text.EndsWith. Use Comparer.OrdinalIgnoreCase for text matching. Empty cells stand for null. Compare dates using #date(2025, 1, 1)."));
            ui.small(tr("Bei Table.Group sind bis zu 32 Aggregationen möglich. List.Sum, List.Average, List.Min, List.Max, List.Median, List.Product, List.Count, List.NonNullCount und Table.RowCount stehen zur Verfügung.","Table.Group accepts up to 32 aggregations using List.Sum, List.Average, List.Min, List.Max, List.Median, List.Product, List.Count, List.NonNullCount and Table.RowCount."));
            ui.small(tr("Mit GroupKind.Local bilden nur aufeinanderfolgende gleiche Schlüssel eine Gruppe. List.First und List.Last lesen Randwerte. List.StandardDeviation benötigt mindestens zwei Zahlen.","GroupKind.Local groups only consecutive matching keys. List.First and List.Last read boundary values. List.StandardDeviation needs at least two numbers."));
            ui.small(tr("Datentypen text, number, Int64.Type, logical und date normalisieren Zelltexte. Regionen de-DE, en-US oder en-GB. Table.ReplaceErrorValues oder Table.RemoveRowsWithErrors direkt nach Table.TransformColumnTypes einsetzen. Einzelne Umwandlungen mit try … otherwise absichern.","Types text, number, Int64.Type, logical and date normalize cell text. Supported cultures are de-DE, en-US and en-GB. Use Table.ReplaceErrorValues or Table.RemoveRowsWithErrors directly after Table.TransformColumnTypes. Use try … otherwise for individual conversions."));
            ui.small(tr("Table.SelectColumns unterstützt MissingField.Ignore und MissingField.UseNull. Table.Combine erlaubt eine Spaltenliste. Replacer.ReplaceValue verarbeitet auch Zahlen, Wahrheitswerte und null.","Table.SelectColumns supports MissingField.Ignore and MissingField.UseNull. Table.Combine takes an optional column list. Replacer.ReplaceValue also accepts numbers, logical values and null."));
            ui.monospace("Date.AddWeeks · Date.AddQuarters · Date.DayOfYear · Date.DaysInMonth\nDate.IsLeapYear · Date.DayOfWeek · Date.StartOfWeek · Date.EndOfWeek");
            ui.small(tr("Wochen beginnen standardmäßig am Sonntag. Für den Wochenstart am Montag als zweites Argument Day.Monday angeben.","Weeks start on Sunday by default. Pass Day.Monday as the second argument for weeks starting on Monday."));
            ui.monospace("Table.ReverseRows · Table.Range · Table.LastN · Table.RemoveLastN\nTable.DuplicateColumn · Table.ReorderColumns · Text.Clean · Text.Proper\nText.Reverse · Text.BeforeDelimiter · Text.AfterDelimiter\nDate.AddDays · Date.AddMonths · Date.AddYears · Date.EndOfMonth");
            ui.monospace("Table.Profile · Table.AddRankColumn · Table.MaxN · Table.MinN\nTable.RemoveRows · Table.AlternateRows · Table.Buffer\nTable.PrefixColumns · Table.TransformColumnNames · List.Percentile · List.Mode");
            ui.small(tr("Zahlen, Texte, Datumswerte und einfache Listen am Anfang von let definieren. Parameter werden beim Laden durch ihre Werte ersetzt. Table.Buffer arbeitet auf bereits geladenen Tabellen.","Define numbers, text, dates and simple lists at the start of let. Parameter values are inlined on load. Table.Buffer operates on tables already in memory."));
            ui.small(tr("Table.FirstN, Table.LastN, Table.Skip und Table.RemoveLastN akzeptieren auch eine Bedingung mit each. Ranglisten und Top-N vergleichen reine Zahlenspalten numerisch, gemischte Spalten als Text.","Table.FirstN, Table.LastN, Table.Skip and Table.RemoveLastN also accept an each condition. Ranking and top N compare numeric columns as numbers and mixed columns as text."));
            ui.small(tr("Maximal 256 KiB und 256 Schritte. Beim Export müssen Sie CurrentTable in anderen Anwendungen selbst bereitstellen. Funktionen mit InsightCraft. sind lokale Erweiterungen.","Maximum 256 KiB and 256 steps. When exporting, supply CurrentTable yourself in other applications. Functions starting with InsightCraft. are local extensions."));
        });
        if !q.steps.is_empty() {
            if ui
                .checkbox(
                    &mut self.append,
                    tr(
                        "An aktuelle Schritte anhängen · Eingabe ist das bisherige Ergebnis",
                        "Append to the current steps · Use the current result as input",
                    ),
                )
                .changed()
            {
                self.switch_input();
            }
            if !self.append && q.source.is_none() && q.input.is_none() {
                ui.colored_label(error_text(), reload_message());
            }
        }
        if let Some(script) = self.builder.show(ui, &studio.book, studio.tab) {
            if !self.append && !q.steps.is_empty() {
                self.append = true;
                self.switch_input();
            }
            self.text = script;
            self.changed();
        }
        let cols = if self.append || q.steps.is_empty() {
            &t.columns
        } else {
            &q.columns
        };
        ui.collapsing(tr("Vorlagen für Prüfung und Umwandlung","Data quality and conversion templates"),|ui|{
            ui.horizontal_wrapped(|ui|{
                combo(ui,"mq_recipe_kind",&[tr("Leere Werte ans Ende","Move blanks to end"),tr("Zahl aus Text","Number from text"),tr("Monatsende aus Datum","Month end from date"),tr("Werte zählen","Count values"),tr("Erste Zeile als Überschriften","Use first row as headers"),tr("Überschriften als Zeile","Use headers as row"),tr("Transponieren","Transpose"),tr("Text in Zeilen teilen","Split text into rows"),tr("JSON-Liste in Zeilen","JSON list to rows"),tr("JSON-Felder erweitern","Expand JSON fields"),tr("Spaltenprofil","Column profile"),tr("Rangliste","Ranking"),tr("Top 10 mit Parameter","Top 10 with parameter"),tr("Jede zweite Zeile behalten","Keep alternate rows"),tr("Leere Anfangszeilen überspringen","Skip leading blanks"),tr("Spaltennamen mit Präfix","Prefix column names"),tr("Quartile und 95. Perzentil","Quartiles and 95th percentile"),tr("Häufigster Wert","Mode")],&mut self.recipe_kind);
                let choices:Vec<_>=cols.iter().map(String::as_str).collect();
                self.recipe_field=self.recipe_field.min(cols.len().saturating_sub(1));
                if !matches!(self.recipe_kind,4..=6|10|13|15){combo(ui,"mq_recipe_field",&choices,&mut self.recipe_field);}
                let cultures=["de-DE","en-US","en-GB"];
                if matches!(self.recipe_kind,1|2){combo(ui,"mq_recipe_locale",&cultures,&mut self.recipe_locale);}
                if ui.button(tr("Entwurf ersetzen","Replace draft")).clicked(){
                    self.text=m::recipe(cols,self.recipe_field,self.recipe_kind,cultures[self.recipe_locale]);
                    self.changed();
                }
            });
            ui.small(match self.recipe_kind {
                1|2=>tr("Fehlgeschlagene Umwandlungen ergeben in diesen Vorlagen leere Zellen. Vor dem Laden die Vorschau prüfen.","Failed conversions in these templates produce blank cells. Check the preview before loading."),
                4..=6=>tr("Die Abfrage speichert ermittelte Spaltennamen. Geänderte Überschriften oder eine neue Breite erfordern erneutes Laden.","The query saves detected column names. Load again if headers or the transposed width change."),
                7=>tr("Ersetzen Sie das Komma im Entwurf bei Bedarf durch ein anderes Trennzeichen.","Replace the comma in the draft with another delimiter if needed."),
                8=>tr("Die Eingabezellen müssen JSON-Listen mit einfachen Werten enthalten.","Input cells must contain JSON lists with scalar values."),
                9=>tr("Ersetzen Sie id und name im Entwurf durch die gewünschten JSON-Felder. Fehlende Werte bleiben leer.","Replace id and name in the draft with your JSON keys. Missing fields are blank."),
                10=>tr("Zeigt je Spalte Extremwerte, Mittelwert, Stichprobenstreuung und Anzahlen. Leere Zellen zählen als eigener Wert.","Shows extremes, mean, sample deviation and counts per column. Blanks count as a distinct value."),
                11=>tr("Competition vergibt 1, 1, 3. Dense vergibt 1, 1, 2 und Ordinal vergibt 1, 2, 3.","Competition ranks 1, 1, 3. Dense ranks 1, 1, 2 and Ordinal ranks 1, 2, 3."),
                12=>tr("Anzahl im Entwurf ändern. Beim Laden werden die Parameter durch ihre Werte ersetzt.","Edit the count in the draft. Parameter values are inlined on load."),
                13=>tr("Die erste Zeile bleibt erhalten. Danach wird abwechselnd eine Zeile entfernt und eine behalten.","Keep the first row, then alternate removing one row and keeping one row."),
                14=>tr("Die erste gefüllte Zelle beendet das Überspringen. Spätere Leerwerte bleiben erhalten.","Skipping stops at the first nonblank cell. Later blanks remain."),
                15=>tr("Ersetzen Sie das Präfix im Entwurf durch den gewünschten Text.","Replace the prefix in the draft with your own text."),
                16=>tr("Für numerische Felder. Leere Zellen werden ausgelassen. Standard ist die inklusive Excel-Interpolation.","For numeric fields. Blank cells are skipped. The default is Excel inclusive interpolation."),
                17=>tr("Bei Gleichstand wird der zuletzt erreichte häufigste Wert ausgegeben.","For ties the last value reaching the highest frequency wins."),
                _=>tr("Vor dem Laden die Vorschau prüfen.","Check the preview before loading.")
            });
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Skript öffnen …", "Open script …")).clicked() {
                if let Err(e) = self.open() {
                    self.error = e;
                }
            }
            if ui
                .button(tr("Als .m speichern …", "Save as .m …"))
                .clicked()
            {
                if let Err(e) = self.save() {
                    self.error = e;
                }
            }
            if ui.button(tr("Kopieren", "Copy")).clicked() {
                ui.ctx().copy_text(self.text.clone());
                self.notice = tr("Kopiert.", "Copied.").into();
            }
            if ui
                .button(tr("Gruppierungsbeispiel", "Grouping example"))
                .clicked()
            {
                self.text = m::example(cols);
                self.changed();
            }
            if ui.button(tr("Zurücksetzen", "Reset")).clicked() {
                self.text = if self.append {
                    m::export(&[])
                } else {
                    m::export(&q.steps)
                };
                self.changed();
            }
        });
        ui.collapsing(tr("Parameter und Quelltext im Bericht","Parameters and source in report"),|ui|{
            ui.small(tr("Kommentare und Entwürfe können vertrauliche Angaben enthalten. Mitgespeicherte Texte reisen mit dem Bericht. Aktualisiert werden nur die angewendeten Schritte.","Comments and drafts can contain sensitive information. Retained text travels with the report. Only applied steps run on refresh."));
            ui.add_enabled(!self.append,Checkbox::new(&mut self.retain,tr("Beim Laden vollständiges Skript mit Kommentaren behalten","Retain full script with comments when loading")));
            if self.append{ui.small(tr("Zum Speichern eines Teilskripts den Entwurf verwenden.","Use a draft to retain a partial script."));}
            ui.horizontal_wrapped(|ui|{
                if ui.button(tr("Entwurf merken","Store draft")).clicked(){
                    if self.text.len()<=m::MAX_BYTES{
                        let mut saved=q.clone();
                        saved.draft=Some(self.text.clone());
                        studio.mark();
                        save_query(&mut studio.book,studio.tab,saved);
                        self.notice=tr("Entwurf übernommen. Bericht noch speichern.","Draft retained. Save the report.").into();
                    }else{self.error=tr("Entwurf zu groß.","Draft too large.").into();}
                }
                for (title,script) in [(tr("Entwurf laden","Load draft"),&q.draft),(tr("Original laden","Load original"),&q.script)] {
                    if let Some(text)=script {
                        if ui.button(title).clicked(){self.text.clone_from(text);self.changed();}
                    }
                }
                if (q.script.is_some() || q.draft.is_some()) && ui.button(tr("Gespeicherte Skripte entfernen","Remove stored scripts")).clicked(){
                    studio.mark();
                    let entry=&mut studio.book.queries[studio.tab];
                    entry.draft=None;
                    entry.script=None;
                    self.retain=false;
                    self.notice=tr("Gespeicherte Skripte entfernt. Die Schritte bleiben erhalten.","Stored scripts removed. The steps are preserved.").into();
                }
            });
            if ui.button(tr("Parameter aus let lesen","Read parameters from let")).clicked(){
                self.params=m::slots(&self.text).into_iter().map(|(key,slot)|{
                    let value=self.text[slot.clone()].to_owned();
                    (key,slot,value)
                }).collect();
                if self.params.is_empty(){self.notice=tr("Am Anfang von let wurden keine Konstanten gefunden.","No constants found at the start of let.").into();}
            }
            if !self.params.is_empty(){
                ui.small(tr("Werte in M-Schreibweise. Texte in Anführungszeichen setzen.","Use M notation and quote text values."));
                for (i,(key,_,value)) in self.params.iter_mut().enumerate(){
                    ui.horizontal_wrapped(|ui|{ui.label(key.as_str());ui.add(TextEdit::singleline(value).id_salt(("param",i)).desired_width(225.));});
                }
                if ui.button(tr("Parameter in Entwurf übernehmen","Apply parameters to draft")).clicked(){
                    let mut text=self.text.clone();
                    for (_,span,value) in self.params.iter().rev(){
                        if value.len()>m::MAX_BYTES || text.len().saturating_sub(span.len()).saturating_add(value.len())>m::MAX_BYTES{
                            self.error=tr("Entwurf zu groß.","Draft too large.").into();return;
                        }
                        text.replace_range(span.clone(),value);
                    }
                    match m::compile(&text){
                        Ok(_)=>{self.text=text;self.changed();}
                        Err(error)=>self.error=error,
                    }
                }
            }
        });
        let width = ui.available_width();
        ui.columns(2, |parts| {
            // Render the editor at the full available width below the source header.
            parts[0].strong(tr("Eingabespalten", "Input columns"));
            parts[1].small(tr(
                "Feld anklicken, um den Verweis zu kopieren.",
                "Click a field to copy its reference.",
            ));
        });
        ScrollArea::horizontal().id_salt("m_source").show(ui, |ui| {
            ui.horizontal(|ui| {
                for c in cols {
                    if ui.small_button(c).clicked() {
                        ui.ctx().copy_text(m::field_ref(c));
                    }
                }
            });
        });
        ScrollArea::vertical()
            .id_salt("m_code")
            .max_height(280.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if ui
                    .add(
                        TextEdit::multiline(&mut self.text)
                            .id_salt(("m_input", self.append, studio.tab))
                            .code_editor()
                            .desired_rows(8)
                            .desired_width(width - 20.),
                    )
                    .changed()
                {
                    self.changed();
                }
            });
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            if primary(ui, tr("Vorschau berechnen", "Run preview")) {
                self.changed();
                match evaluate(t, q, &self.text, self.append, &studio.book) {
                    Ok(result) => {
                        let p = Preview::new(&studio.book, studio.tab, result);
                        self.copy = p.copy_required;
                        self.preview = Some(p);
                    }
                    Err(e) => self.error = e,
                }
            }
            if let Some(preview) = &self.preview {
                ui.add_enabled(
                    !preview.copy_required,
                    Checkbox::new(&mut self.copy, tr("Als neue Tabelle", "As new table")),
                );
                if ui.button(tr("Ergebnis laden", "Load result")).clicked() {
                    match evaluate(t, q, &self.text, self.append, &studio.book).and_then(
                        |mut result| {
                            if !self.append {
                                result.query.script = self.retain.then(|| self.text.clone());
                            }
                            commit(studio, result, self.copy)
                        },
                    ) {
                        Ok(()) => done = true,
                        Err(e) => self.error = e,
                    }
                }
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(error_text(), &self.error);
        }
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        if let Some(preview) = &mut self.preview {
            preview.show(ui);
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> Studio {
        let mut s = Studio::new(None);
        s.book.add(import::parse("Orders","City;Units;Price;Day\n Bonn ;2;10;01.02.2026\nKöln;2;3;31.01.2026\n Bonn ;4;5;2026-03-01").unwrap());
        s
    }
    fn run(s: &Studio, code: &str, append: bool) -> Res<ResultTable> {
        let q = s.book.queries.get(s.tab).cloned().unwrap_or_default();
        evaluate(&s.book.tables[s.tab], &q, code, append, &s.book)
    }
    const SALES: &str = r##"let
        Source = CurrentTable,
        #"Clean city" = Table.TransformColumns(Source, {{"City", Text.Trim, type text}}),
        Types = Table.TransformColumnTypes(#"Clean city", {{"Price", type number}, {"Units", Int64.Type}, {"Day", type date}}),
        Added = Table.AddColumn(Types, "Net", each Number.Round([Units] * [Price], 2), type number),
        Year = Table.AddColumn(Added, "Year", each Date.Year([Day]), Int64.Type),
        Kept = Table.SelectRows(Year, each ([Net] >= 10) and [Year] = 2026),
        Ordered = Table.Sort(Kept,{{"Net", Order.Descending},{"Units",Order.Descending}})
    in Ordered"##;
    const GROUP: &str = r#"let
        S = CurrentTable,
        Grouped = Table.Group(S, {"City"}, {
            {"Total", each List.Sum([Net]), type number},
            {"Average", each List.Average([Net]), type nullable number},
            {"Low", each List.Min([Net])},
            {"High", each List.Max([Net])},
            {"Rows", each Table.RowCount(_), Int64.Type}
        })
    in Grouped"#;
    #[test]
    fn fuzzy_merge_uses_unique_best_match_and_refreshes() {
        let mut s = Studio::new(None);
        s.book.add(
            import::parse(
                "Orders",
                "City;Units\nDuesseldrf;4\nK Ö L N;1\nBonn;2\nXyz;1",
            )
            .unwrap(),
        );
        s.book.add(
            import::parse(
                "Atlas",
                "Town;Key\nDuesseldorf;DE-D\nKöln;DE-K\nBonn;ONE\nBONN;TWO",
            )
            .unwrap(),
        );
        let script = r#"Table.ExpandTableColumn(Table.FuzzyNestedJoin(CurrentTable, {"City"}, Atlas, {"Town"}, "T", JoinKind.LeftOuter, [Threshold=0.8, NumberOfMatches=1]), "T", {"Key"}, {"Code"})"#;
        let result = run(&s, script, false).unwrap();
        let exported = m::export(&result.query.steps);
        assert!(exported.contains("FuzzyNestedJoin"));
        assert_eq!(run(&s, &exported, false).unwrap().data, result.data);
        assert_eq!(
            result
                .data
                .rows
                .iter()
                .map(|r| r[2].as_str())
                .collect::<Vec<_>>(),
            ["DE-D", "DE-K", "", ""]
        );
        assert!(run(&s, &script.replace("0.8", "1.05"), false).is_err());
        assert!(run(&s, &script.replace("Matches=1", "Matches=2"), false).is_err());
        commit(&mut s, result, true).unwrap();
        let mut restored: Book =
            serde_json::from_slice(&serde_json::to_vec(&s.book).unwrap()).unwrap();
        restored.validate().unwrap();
        refresh(
            &mut restored,
            1,
            import::parse("new", "Town;Key\nKÖLN;K\nBonn;B").unwrap(),
        )
        .unwrap();
        assert_eq!(
            restored.tables[2]
                .rows
                .iter()
                .map(|r| r[2].as_str())
                .collect::<Vec<_>>(),
            ["", "K", "B", ""]
        );
    }
    #[test]
    fn parameter_editor_keeps_utf8_comments_and_drafts_inert() {
        let mut s = app();
        let script = r#"// Grüße · 月
let Limit = 2, /* comment */ Raw= CurrentTable, Kept=Table.FirstN(Raw, Limit) in Kept"#;
        let slots = m::slots(script);
        assert_eq!(slots.len(), 1);
        assert_eq!(&script[slots[0].1.clone()], "2");
        let mut text = script.to_owned();
        text.replace_range(slots[0].1.clone(), "1");
        let mut result = run(&s, &text, false).unwrap();
        assert_eq!(result.data.rows.len(), 1);
        result.query.script = Some(text.clone());
        result.query.draft = Some("not valid M".into());
        commit(&mut s, result, false).unwrap();
        let mut restored: Book =
            serde_json::from_slice(&serde_json::to_vec(&s.book).unwrap()).unwrap();
        let q = &restored.queries[0];
        assert_eq!(q.draft.as_deref(), Some("not valid M"));
        assert_eq!(Editor::new(q).text, text);
        refresh(
            &mut restored,
            0,
            import::parse("new", "City;Units;Price;Day\nABC;1;2;x\nDEF;1;3;y").unwrap(),
        )
        .unwrap();
        assert_eq!(restored.tables[0].rows.len(), 1);
        assert_eq!(restored.tables[0].rows[0][0], "ABC");
        let q = &mut restored.queries[0];
        q.script = Some("Table.FirstN(CurrentTable, 2)".into());
        assert_ne!(Editor::new(q).text, q.script.as_ref().unwrap().as_str());
        q.draft = Some("a".repeat(m::MAX_BYTES + 1));
        assert!(restored.validate().is_err());
    }
    #[test]
    fn preview_keeps_last_row_and_original_text() {
        let mut s = app();
        let t = Arc::make_mut(&mut s.book.tables[0]);
        for i in 0..400 {
            t.rows.push(vec![
                format!("City-{i}"),
                "2".into(),
                "9".into(),
                "月".repeat(900),
            ]);
        }
        let result = run(&s, "Table.FirstN(CurrentTable,500)", false).unwrap();
        let preview = Preview::new(&s.book, 0, result);
        assert_eq!(preview.data.rows.len(), 403);
        assert_eq!(preview.data.rows[402][0], "City-399");
        assert_eq!(preview.data.rows[402][3].len(), 2700);
    }
    #[test]
    fn fill_is_directional_and_draft_switch_preserves_edits() {
        let t = Arc::new(
            import::parse(
                "Orders",
                "City;Units;Price\n;1;\nBonn;2;3\n;3;\nKöln;4;6\n;5;",
            )
            .unwrap(),
        );
        let q = Query::default();
        let script = r#"Table.FillUp(Table.FillDown(CurrentTable, {"City"}), {"Price"})"#;
        let data = evaluate(&t, &q, script, false, &Book::default()).unwrap();
        assert_eq!(
            data.data.rows,
            vec![
                ["", "1", "3"],
                ["Bonn", "2", "3"],
                ["Bonn", "3", "6"],
                ["Köln", "4", "6"],
                ["Köln", "5", ""]
            ]
        );
        let exported = m::export(&data.query.steps);
        assert_eq!(
            evaluate(&t, &q, &exported, false, &Book::default())
                .unwrap()
                .data,
            data.data
        );
        let mut editor = Editor::new(&data.query);
        editor.text.push_str("\n// draft");
        editor.switch_input();
        editor.text = script.into();
        editor.switch_input();
        assert!(editor.text.ends_with("// draft"));
        editor.switch_input();
        assert_eq!(editor.text, script);
    }
    #[test]
    fn comparisons_and_casts_replay_after_source_is_reloaded() {
        let mut s = Studio::new(None);
        s.book.add(
            import::parse(
                "Sheet",
                "Place;Value\nParis;1.25e308\nPalo Alto;2.5e-140\nParis;3\nLyon;1",
            )
            .unwrap(),
        );
        let script = r#"let
            S = Table.TransformColumnTypes(CurrentTable, {{"Value", type number}}),
            Rows = Table.SelectRows(S, each Text.StartsWith([Place], "Pa") and [Value] <> null),
            Kept = Table.Distinct(Rows, {"Place"})
            in Kept"#;
        let result = run(&s, script, false).unwrap();
        assert_eq!(result.data.rows.len(), 2);
        assert_eq!(number(&result.data.rows[0][1]), Some(1.25e308));
        assert_eq!(number(&result.data.rows[1][1]), Some(2.5e-140));
        assert!(result.data.rows[0][1].len() < 20);
        commit(&mut s, result, false).unwrap();
        s.book = serde_json::from_str(&serde_json::to_string(&s.book).unwrap()).unwrap();
        assert!(run(&s, script, false).is_err());
        let remainder =
            r#"Table.SelectRows(CurrentTable, each Text.EndsWith([Place], "is") and [Value] <= 9)"#;
        let appended = run(&s, remainder, true).unwrap();
        assert!(appended.data.rows.is_empty());
        let full = m::export(&appended.query.steps);
        commit(&mut s, appended, false).unwrap();
        refresh(
            &mut s.book,
            0,
            import::parse("File", "Place;Value\nParis;8\nParis;2\nPalo Alto;3").unwrap(),
        )
        .unwrap();
        assert_eq!(s.book.tables[0].rows, vec![["Paris", "8"]]);
        assert_eq!(run(&s, &full, false).unwrap().data, *s.book.tables[0]);
    }

    #[test]
    fn native_steps_round_trip_through_script_storage_and_refresh() {
        let mut s = app();
        let data = run(&s, SALES, false).unwrap();
        assert_eq!(
            data.data.rows[0],
            ["Bonn", "4", "5", "2026-03-01", "20", "2026"]
        );
        assert_eq!(data.data.rows.len(), 2);
        let script = m::export(&data.query.steps);
        assert!(script.contains("Number.Round"));
        assert!(!script.contains("Bonn"));
        assert_eq!(run(&s, &script, false).unwrap().data, data.data);
        commit(&mut s, data, false).unwrap();
        assert_eq!(s.history.len(), 1);
        let grouped = run(&s, GROUP, true).unwrap();
        assert_eq!(
            grouped.data.rows,
            vec![["Bonn", "40", "20", "20", "20", "2"]]
        );
        let text = m::export(&grouped.query.steps);
        assert_eq!(run(&s, &text, false).unwrap().data, grouped.data);
        commit(&mut s, grouped, true).unwrap();
        assert_eq!(s.book.tables.len(), 2);
        assert_eq!(
            s.book.tables[1].columns,
            ["City", "Total", "Average", "Low", "High", "Rows"]
        );
        let saved = serde_json::to_string(&s.book).unwrap();
        assert!(!saved.contains("Köln"));
        let mut loaded: Book = serde_json::from_str(&saved).unwrap();
        loaded.validate().unwrap();
        let fresh=import::parse("Updated","Price;Day;Units;City\n9;01.09.2026;3;Düsseldorf\n2;2026-12-01;5;Düsseldorf\n4;2025-02-01;20;Berlin").unwrap();
        refresh(&mut loaded, 1, fresh).unwrap();
        assert_eq!(
            loaded.tables[1].rows,
            vec![["Düsseldorf", "37", "18,5", "10", "27", "2"]]
        );
        loaded.validate().unwrap();
        s.undo(false);
        assert_eq!(s.book.tables.len(), 1);
        s.undo(false);
        assert_eq!(s.book.tables[0].columns, ["City", "Units", "Price", "Day"]);
    }

    #[test]
    fn split_combine_project_and_index_apply_in_order() {
        let mut s = Studio::new(None);
        s.book.add(
            import::parse(
                "Postal",
                "Address;Tmp\nDE/Bonn;a\nDE/Bonn;b\nDE/Köln;d\nAT/Wien;c",
            )
            .unwrap(),
        );
        let code = r#"let
          S = CurrentTable, /* Leading label */
          Parts = Table.SplitColumn(S, "Address", Splitter.SplitTextByDelimiter("/", QuoteStyle.None), {"Country","City"}),
          Upper = Table.TransformColumns(Parts,{"Country",Text.Upper}),
          Filtered = Table.SelectRows(Upper,each Text.StartsWith([Country],"D") and [City] <> null),
          Unique = Table.Distinct(Filtered, {"City"}),
          Together = Table.CombineColumns(Unique,{"City","Country"},Combiner.CombineTextByDelimiter(", ", QuoteStyle.None),"Address"),
          Renamed = Table.RenameColumns(Together,{{"Address","Title"}}),
          Indexed = Table.AddIndexColumn(Renamed,"Number",10,2,Int64.Type),
          NoTmp = Table.RemoveColumns(Indexed,{"Tmp"}),
          Final = Table.SelectColumns(NoTmp,{"Number","Title"})
        in Final"#;
        let result = run(&s, code, false).unwrap();
        assert_eq!(result.data.columns, ["Number", "Title"]);
        assert_eq!(
            result.data.rows,
            vec![["10", "Bonn, DE"], ["12", "Köln, DE"]]
        );
        assert_eq!(
            run(&s, &m::export(&result.query.steps), false)
                .unwrap()
                .data,
            result.data
        );
        commit(&mut s, result, false).unwrap();
        let new = import::parse("Postal", "Address;Tmp\nDE/Ulm;z\nAT/Linz;y").unwrap();
        refresh(&mut s.book, 0, new).unwrap();
        assert_eq!(s.book.tables[0].rows, vec![["10", "Ulm, DE"]]);
    }

    #[test]
    fn untrusted_sources_branches_and_unknown_constructs_have_no_side_effects() {
        let s = app();
        let before = serde_json::to_string(&s.book).unwrap();
        for code in [
            "let Source=File.Contents(\"ignored\") in Source",
            "let A = Web.Contents(\"unreachable\") in A",
            "let S=CurrentTable, B=Table.Buffer(S, [BufferMode=Web.Contents(\"ignored\")]) in B",
            "let S=CurrentTable, B=Table.FirstN(S,1) in S",
            "let S=CurrentTable, S=Table.FirstN(S,1) in S",
            "let A=CurrentTable, B=Table.SelectRows(A,each [Price]>1 or or [Units]=2) in B",
            "Table.SelectRows(CurrentTable, each [Missing]=1)",
            "Table.AddColumn(CurrentTable,\"X\",each Expression.Evaluate(\"bad\"))",
            "Table.AddColumn(CurrentTable,\"X\",each [Price]/0)",
            "Table.Group(CurrentTable,{\"City\"},{{\"X\", each List.Unknown([Price])}})",
            "Table.SplitColumn(CurrentTable,\"City\",Splitter.SplitTextByDelimiter(\" \"),{\"A\",\"B\"})",
            "Table.FirstN(CurrentTable,-1)",
            "Table.TransformColumnTypes(CurrentTable,{{\"City\",type number}})",
            "Table.SelectColumns(CurrentTable,{\"Price\",\"Price\"})",
            "Table.Distinct(CurrentTable) trailing text",
            "/*", "#\"bad", "", "let in 1",
        ] {
            assert!(run(&s,code,false).is_err(),"accepted {code}");
        }
        let info = m::compile("let S=CurrentTable,\n Unsupported=Table.Pivot(S) in Unsupported")
            .unwrap_err();
        assert!(info.contains("Unsupported") && info.contains("Table.Pivot") && info.contains('2'));
        assert!(m::compile(&" ".repeat(m::MAX_BYTES + 1)).is_err());
        let nested = format!(
            "{}CurrentTable{}",
            "Table.Distinct(".repeat(40),
            ")".repeat(40)
        );
        assert!(m::compile(&nested).is_err());
        assert_eq!(serde_json::to_string(&s.book).unwrap(), before);
        assert!(s.history.is_empty() && !s.dirty);
    }

    #[test]
    fn quoted_identifiers_escaped_literals_and_native_filters_survive_export() {
        let mut s = Studio::new(None);
        s.book.add(Table {
            name: "Orders".into(),
            columns: vec!["A]\"#(lf)".into(), "Value".into()],
            rows: vec![vec!["Köln".into(), "5".into()]],
        });
        let steps = vec![
            Step::Add {
                name: "Remarks".into(),
                value: "N\"o#(lf)\n\tEnd".into(),
            },
            Step::Keep {
                field: "A]\"#(lf)".into(),
                op: 1,
                term: "KÖLN".into(),
            },
            Step::Calculate {
                name: "USt".into(),
                expr: "RUNDEN([Value] * 19%; 2)".into(),
            },
            Step::Transform(etl::Transform::ReplaceExact {
                field: "Value".into(),
                from: "5".into(),
                to: "6".into(),
            }),
        ];
        let result = run(&s, &m::export(&steps), false).unwrap();
        assert_eq!(
            result.data.rows[0],
            ["Köln", "6", "N\"o#(lf)\n\tEnd", "1,14"]
        );
        let nested = run(&s, "Table.FirstN(Table.Skip(CurrentTable,0),1)", false).unwrap();
        assert_eq!(nested.data, *s.book.tables[0]);
    }

    #[test]
    fn source_copy_preserves_existing_chart_bindings() {
        let mut s = app();
        s.add_chart(Kind::Column, false);
        let code = "Table.SelectColumns(CurrentTable,{\"Units\",\"City\"})";
        let result = run(&s, code, false).unwrap();
        let history = s.history.len();
        assert!(would_break_references(&s.book, 0, &result.data));
        assert!(commit(&mut s, result, false).is_err());
        assert_eq!(s.history.len(), history);
        let result = run(&s, code, false).unwrap();
        commit(&mut s, result, true).unwrap();
        assert_eq!(s.book.pages[0].charts[0].table, 0);
        assert_eq!(s.book.tables[0].columns[0], "City");
        assert_eq!(s.book.tables[1].columns[0], "Units");
        s.book.validate().unwrap();
    }
    #[test]
    fn preview_is_read_only_in_both_languages() {
        let mut s = app();
        let t = s.book.tables[0].clone();
        let q = Query::default();
        let mut editor = Editor::new(&q);
        editor.text = m::example(&t.columns);
        editor.preview = Some(Preview::new(
            &s.book,
            0,
            run(&s, &editor.text, false).unwrap(),
        ));
        let ctx = Context::default();
        style(&ctx);
        for english in [true, false] {
            locale::set(english, english, &ctx);
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(rect(0., 0., 1200., 760.)),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        assert!(!editor.show(ui, &mut s, &q, &t));
                    });
                },
            );
            assert!(!output.shapes.is_empty());
        }
        assert!(!s.dirty);
    }
}

#[cfg(test)]
#[path = "query_local_tests.rs"]
mod local_tests;

#[cfg(test)]
#[path = "query_m_tests.rs"]
mod advanced_tests;

#[cfg(test)]
#[path = "query_m_analytics_tests.rs"]
mod analytics_tests;
