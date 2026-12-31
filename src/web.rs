//! Build self-contained snapshots from computed results. Keep models, credentials and formulas out.
use crate::*;
use locale::tr;
use serde_json::{json, Value};

#[derive(Default, Clone)]
pub struct Options {
    pub(crate) all: bool,
    pub(crate) restrict: bool,
    audience: Filter,
    values: Option<Vec<String>>,
    split: bool,
    dimension: Filter,
    second: bool,
    secondary: Filter,
}
impl Options {
    pub fn all_pages() -> Self {
        Self {
            all: true,
            ..Default::default()
        }
    }
}
fn missing() -> String {
    tr(
        "Bitte eine gültige Spalte auswählen.",
        "Select a valid field.",
    )
    .into()
}
fn large() -> String {
    tr(
        "HTML-Bericht zu groß. Weniger Seiten oder Filterwerte auswählen (32 MiB).",
        "HTML report too large. Select fewer pages or filter values (32 MiB).",
    )
    .into()
}
fn restrict(b: &mut Book, rule: &Filter, values: Option<&[String]>) -> Result<(), String> {
    use std::collections::HashSet;
    if b.links.iter().any(|l| l.both || l.many) {
        return Err(tr(
            "Für die eingeschränkte Freigabe nur einseitige, eindeutige Beziehungen verwenden.",
            "Restricted output requires one-way, unique relationships.",
        )
        .into());
    }
    let t = b.tables.get(rule.table).ok_or_else(missing)?;
    let terms = values.unwrap_or_else(|| std::slice::from_ref(&rule.term));
    if terms.is_empty()
        || terms.len() > 256
        || terms.iter().any(|v| v.trim().is_empty())
        || rule.col >= t.columns.len()
        || rule.op != 0
    {
        return Err(missing());
    }
    let allowed: HashSet<_> = terms.iter().map(String::as_str).collect();
    let mut matched = HashSet::new();
    let mut masks: Vec<_> = b.tables.iter().map(|t| vec![true; t.rows.len()]).collect();
    for (r, keep) in t.rows.iter().zip(&mut masks[rule.table]) {
        let value = r[rule.col].as_str();
        *keep = allowed.contains(value);
        if *keep {
            matched.insert(value);
        }
    }
    if allowed.len() != terms.len() || matched.len() != terms.len() {
        return Err(tr(
            "Kein exakter Treffer für die Freigabe. Bitte den Wert prüfen.",
            "No exact match for this audience. Check the value.",
        )
        .into());
    }
    let mut access = vec![false; b.tables.len()];
    access[rule.table] = true;
    for _ in 0..b.tables.len() {
        for l in b.links.iter().filter(|l| !l.inactive) {
            access[l.to] |= access[l.from]
        }
    }
    if b.pages
        .iter()
        .flat_map(|p| &p.charts)
        .any(|c| c.kind != Kind::Text && (!access[c.table] || !access[c.axis_table()]))
    {
        return Err(tr("Die Regel erreicht nicht alle verwendeten Tabellen. Eine gemeinsame Dimension als Ausgangspunkt wählen.","The rule does not reach every visual. Choose a shared dimension.").into());
    }
    let mut active = vec![false; b.tables.len()];
    active[rule.table] = true;
    let masks = b.propagate(masks, active);
    // A shared key across audiences would admit rows from both sides of the boundary.
    for link in b.links.iter().filter(|l| !l.inactive && access[l.from]) {
        let table = &b.tables[link.from];
        let allowed: std::collections::HashSet<_> = table
            .rows
            .iter()
            .zip(&masks[link.from])
            .filter(|(_, ok)| **ok)
            .map(|(r, _)| &r[link.key])
            .collect();
        if allowed.iter().any(|key| key.trim().is_empty())
            || table
                .rows
                .iter()
                .zip(&masks[link.from])
                .any(|(r, ok)| !ok && allowed.contains(&r[link.key]))
        {
            return Err(tr("Mehrdeutige oder leere Schlüssel in der Freigabe. Eindeutige Beziehungen verwenden.",
                "Ambiguous or blank keys in audience. Use unambiguous relationships.").into());
        }
    }
    // Physically remove out-of-scope rows before evaluating any expression, including ALL.
    for (i, t) in b.tables.iter_mut().enumerate() {
        let mut row = 0;
        Arc::make_mut(t).rows.retain(|_| {
            let keep = access[i] && masks[i][row];
            row += 1;
            keep
        });
    }
    Ok(())
}
const MAX: usize = 32 * 1024 * 1024;
pub fn export(mut b: Book, current: usize, title: &str, opts: Options) -> Result<Vec<u8>, String> {
    b.validate()?;
    if !opts.all {
        b.pages = vec![b.pages.get(current).ok_or_else(missing)?.clone()];
    }
    for p in &mut b.pages {
        p.charts.retain(|c| !c.design.hidden);
    }
    b.bindings.clear();
    b.queries.clear();
    if opts.restrict {
        restrict(&mut b, &opts.audience, opts.values.as_deref())?;
    }
    if b.pages.iter().all(|p| p.charts.is_empty()) {
        return Err(tr("Zuerst ein Visual anlegen.", "Add a visual first.").into());
    }
    let mut axes = Vec::new();
    if opts.split {
        axes.push(opts.dimension);
        if opts.second {
            let other = opts.secondary;
            if axes[0].table == other.table && axes[0].col == other.col {
                return Err(tr(
                    "Zwei verschiedene Spalten wählen.",
                    "Select two different fields.",
                )
                .into());
            }
            axes.push(other);
        }
    }
    // Only materialise choices after the audience has been applied to all tables.
    let mut dimensions = Vec::new();
    let mut slices = vec![vec![]];
    let mut field = String::new();
    for axis in &axes {
        let t = b.tables.get(axis.table).ok_or_else(missing)?;
        let col = t.columns.get(axis.col).ok_or_else(missing)?;
        if dimensions.is_empty() {
            field = col.clone();
        }
        let mut distinct = std::collections::BTreeSet::new();
        for row in &t.rows {
            distinct.insert(&row[axis.col]);
            if distinct.len() > 64 || slices.len() * (1 + distinct.len()) > 512 {
                return Err(tr("Bis zu 64 Werte pro Auswahl und insgesamt 512 Kombinationen einschließlich „Alle“.",
                              "Up to 64 choices per selector and 512 combinations including All.").into());
            }
        }
        let mut values = vec![None];
        values.extend(distinct.into_iter().map(Some));
        let mut next = Vec::new();
        for slice in slices {
            for (key, value) in values.iter().enumerate() {
                let mut selection = slice.clone();
                selection.push((key, *value));
                next.push(selection);
            }
        }
        slices = next;
        dimensions.push(json!({"field":col,"table":t.name,"values":values}));
    }
    let mut size = 0;
    let mut views = Vec::new();
    for slice in slices {
        let mut pages = Vec::new();
        for index in 0..b.pages.len() {
            let filters = b.pages[index].filters.len();
            for ((_, value), axis) in slice.iter().zip(&axes) {
                if let Some(key) = value {
                    b.pages[index].filters.push(Filter {
                        table: axis.table,
                        col: axis.col,
                        term: (*key).clone(),
                        op: 0,
                    });
                }
            }
            let masks = b.masks(index);
            let mut charts = Vec::new();
            for c in &b.pages[index].charts {
                let page = &b.pages[index];
                // An audience-limited export must never publish hidden filter terms or measure expressions.
                let visible_filters = if opts.restrict {
                    &page.filters[filters..]
                } else {
                    &page.filters[..]
                };
                let heading = if c.title.is_empty() && c.kind != Kind::Text {
                    c.published_heading(&b)
                } else {
                    page.expand_title(c, &b, visible_filters, true)
                };
                let item = if c.kind == Kind::Text {
                    json!({"kind":"text","title":heading})
                } else {
                    let (t, total) = b.result_with_total(c, &masks, Some(index))?;
                    let kind = if c.kind == Kind::Card {
                        "card"
                    } else if c.kind == Kind::Table
                        || c.options.mode == GEO
                        || c.kind == Kind::Scatter
                    {
                        "grid"
                    } else {
                        "bars"
                    };
                    if t.rows.len() > 10_000 || t.columns.len() > 128 {
                        return Err(large());
                    }
                    let selector = axes.iter().position(|f| {
                        f.table == c.axis_table()
                            && Some(f.col) == c.x
                            && c.options.period == 0
                            && c.kind != Kind::Card
                            && c.options.mode != GEO
                    });
                    // Reuse the desktop parser; callers still need the exact original
                    // strings as selector keys, including decimal separators and units.
                    let xs = (c.kind == Kind::Scatter && c.options.mode == 0)
                        .then(|| {
                            t.rows
                                .iter()
                                .map(|r| number(&r[0]))
                                .collect::<Option<Vec<_>>>()
                        })
                        .flatten();
                    json!({"title":heading,"total":total,"kind":kind,"color":c.color,"columns":t.columns,"rows":t.rows,"xValues":xs,
                        "visual":c.kind,"mode":c.options.mode,"target":c.options.target,
                        "threshold":c.options.conditional.then_some(c.options.threshold),
                        "labels":c.labels,"selector":selector})
                };
                size += item.to_string().len();
                if size > MAX {
                    return Err(large());
                }
                charts.push(item);
            }
            b.pages[index].filters.truncate(filters);
            pages.push(json!({"name":b.pages[index].name,"charts":charts}));
        }
        let keys = slice.iter().map(|(i, _)| i).collect::<Vec<_>>();
        let label = slice.first().and_then(|(_, v)| *v);
        views.push(json!({"label":label,"keys":keys,"pages":pages}));
    }
    let data: Value = json!({"name":title,"en":locale::english(),"dimension":field,"dimensions":dimensions,"views":views});
    let safe = data
        .to_string()
        .replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    let file = include_str!("web.html").replacen("%%REPORT%%", &safe, 1);
    if file.len() > MAX {
        return Err(large());
    }
    Ok(file.into_bytes())
}
fn fields(ui: &mut Ui, book: &Book, f: &mut Filter, scope: &str) {
    ui.push_id(scope, |ui| {
        ui.columns(2, |cols| {
            let names = book
                .tables
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>();
            if combo(&mut cols[0], "table", &names, &mut f.table) {
                f.col = 0;
                f.term.clear();
            }
            if let Some(t) = book.tables.get(f.table) {
                if combo(&mut cols[1], "column", &t.columns, &mut f.col) {
                    f.term.clear();
                }
            }
        });
    });
}
impl Studio {
    pub fn web_ui(&mut self, ui: &mut Ui) -> Result<(), String> {
        ui.label(tr("Speichert Seiten, Diagramme und durchsuchbare Ergebnistabellen lokal in einer HTML-Datei. Sie lässt sich ohne Internet im Browser öffnen.","Saves pages, charts and searchable results in a local HTML file. Open it offline in a browser."));
        let o = &mut self.hub.web;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut o.all, false, tr("Aktuelle Seite", "Current page"));
            ui.selectable_value(&mut o.all, true, tr("Alle Seiten", "All pages"));
        });
        if !self.book.tables.is_empty() {
            ui.separator();
            ui.checkbox(
                &mut o.restrict,
                tr(
                    "Daten für eine Zielgruppe einschränken",
                    "Restrict data to an audience",
                ),
            );
            if o.restrict {
                fields(ui, &self.book, &mut o.audience, "gate");
                ui.add(
                    TextEdit::singleline(&mut o.audience.term)
                        .hint_text(tr("Exakter Wert, z. B. Nord", "Exact value, e.g. North"))
                        .desired_width(f32::INFINITY),
                );
                ui.small(tr("Entfernt andere Zeilen vor der Berechnung. Die Regel folgt den gerichteten Beziehungen. Texte und Titel bleiben erhalten.","Removes other rows before calculation. The rule follows directed links. Text and titles are retained."));
            }
            ui.checkbox(
                &mut o.split,
                tr(
                    "Interaktive Auswahl im HTML-Bericht",
                    "Add an interactive selector",
                ),
            );
            if o.split {
                fields(ui, &self.book, &mut o.dimension, "selector");
                ui.checkbox(
                    &mut o.second,
                    tr("Zweite Auswahl hinzufügen", "Add second selector"),
                );
                if o.second {
                    fields(ui, &self.book, &mut o.secondary, "secondary");
                }
                ui.small(tr(
                    "Bis zu 64 Werte je Auswahl, 512 Kombinationen mit „Alle“. Alle Varianten sind in der HTML-Datei enthalten.",
                    "Up to 64 values each, 512 combinations including All. Every variant is included in the HTML file.",
                ));
            }
        }
        ui.separator();
        ui.label(tr("Der Export ist unverschlüsselt. Beschriftungen, Filterwerte und einzelne Messpunkte können vertraulich sein. Prüfen Sie die Datei vor der Weitergabe.","The export is unencrypted. Labels, selector values and individual points may be confidential. Review before sharing."));
        if primary(ui, tr("HTML-Bericht speichern …", "Save HTML report …")) {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("HTML", &["html"])
                .set_file_name("InsightCraft.html")
                .save_file()
            {
                if !local(&path) || !extension(&path, "html") {
                    return Err(tr("Lokale HTML-Datei wählen.", "Choose a local HTML file.").into());
                }
                let options = o.clone();
                let (book, page, title) = (self.book.clone(), self.page, self.title());
                self.run_worker(ui.ctx(), move || {
                    export(book, page, &title, options).map(|data| workspace::Load::Web(path, data))
                });
            }
        }
        Ok(())
    }
}

/// Batch export deliberately never refreshes sources, overwrites files or accepts passwords.
fn unique<'a>(names: impl Iterator<Item = &'a str>, name: &str) -> Result<usize, String> {
    let mut found = names.enumerate().filter(|(_, n)| *n == name);
    let (index, _) = found.next().ok_or_else(missing)?;
    if found.next().is_some() {
        return Err(missing());
    }
    Ok(index)
}
pub fn command(args: Vec<PathBuf>) -> Result<(), String> {
    let fail = || {
        "Usage: --export-web INPUT.icraft OUTPUT.html [--selector TABLE COLUMN] [--selector TABLE COLUMN] [--audience TABLE COLUMN VALUE | --audience-any TABLE COLUMN JSON_ARRAY] [--en]".to_string()
    };
    if args.len() < 2
        || !extension(&args[0], "icraft")
        || !extension(&args[1], "html")
        || !local(&args[0])
        || !local(&args[1])
    {
        return Err(fail());
    }
    let mut s = Studio::new(None);
    s.load_path(args[0].clone(), false, String::new())?;
    if s.hub.panel != workspace::Panel::None {
        return Err("Open protected reports in the application.".into());
    }
    let mut opts = Options {
        all: true,
        ..Default::default()
    };
    let mut a = args.iter().skip(2);
    while let Some(flag) = a.next() {
        match flag.to_str() {
            Some("--en") => locale::set_worker(true),
            Some("--selector" | "--audience" | "--audience-any") => {
                let table = a.next().and_then(|v| v.to_str()).ok_or_else(fail)?;
                let field = a.next().and_then(|v| v.to_str()).ok_or_else(fail)?;
                let table = unique(s.book.tables.iter().map(|t| t.name.as_str()), table)?;
                let col = unique(
                    s.book.tables[table].columns.iter().map(String::as_str),
                    field,
                )?;
                let mut f = Filter {
                    table,
                    col,
                    ..Default::default()
                };
                if flag.to_str() != Some("--selector") {
                    let term = a.next().and_then(|v| v.to_str()).ok_or_else(fail)?;
                    if flag.to_str() == Some("--audience-any") {
                        opts.values =
                            Some(serde_json::from_str::<Vec<String>>(term).map_err(|_| fail())?);
                    } else {
                        f.term = term.into();
                    }
                    if opts.restrict {
                        return Err(fail());
                    }
                    opts.restrict = true;
                    opts.audience = f;
                } else if opts.split {
                    if opts.second {
                        return Err(fail());
                    }
                    opts.second = true;
                    opts.secondary = f;
                } else {
                    opts.split = true;
                    opts.dimension = f;
                }
            }
            _ => return Err(fail()),
        }
    }
    let title = s.title();
    let data = export(s.book, 0, &title, opts)?;
    write_new(&args[1], &data)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn book() -> Book {
        let mut b = Book::default();
        b.add(
            import::parse(
                "Sales",
                "City;Amount;Internal\nNorth;8;Secret\nSouth;99771;Hidden\nNorth;12;Stuff",
            )
            .unwrap(),
        );
        b.add(import::parse("Territory", "City;Owner\nNorth;First\nSouth;Second").unwrap());
        b.links.push(model::Link {
            from: 1,
            to: 0,
            key: 0,
            foreign: 0,
            ..Default::default()
        });
        let mut c = Chart::new(Kind::Bar, 0, Some(&b.tables[0]), 0);
        c.title = "</script><img src=x>".into();
        c.x = Some(0);
        c.y = Some(1);
        b.pages[0].charts.push(c);
        b
    }
    #[test]
    fn audience_rejects_ambiguous_names_and_keys() {
        assert!(unique(["A", "B", "A"].into_iter(), "A").is_err());
        let mut b = book();
        let rule = Filter {
            table: 1,
            col: 1,
            op: 0,
            term: "First".into(),
        };
        Arc::make_mut(&mut b.tables[1]).rows[1][0] = "North".into();
        assert!(restrict(&mut b, &rule, None).is_err());
        Arc::make_mut(&mut b.tables[1]).rows[0][0] = String::new();
        assert!(restrict(&mut b, &rule, None).is_err());
    }
    #[test]
    fn audience_precedes_all_and_export_escapes_titles() {
        let mut b = book();
        b.pages[0].charts[0].options.measure = "CALCULATE(SUM([Amount]), ALL(Sales))".into();
        let html = String::from_utf8(
            export(
                b,
                0,
                "Sales",
                Options {
                    restrict: true,
                    audience: Filter {
                        table: 1,
                        col: 1,
                        term: "First".into(),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )
            .unwrap(),
        )
        .unwrap();
        for secret in [
            "Secret",
            "Hidden",
            "99771",
            "South",
            "</script><img",
            "CALCULATE",
        ] {
            assert!(!html.contains(secret), "{secret}")
        }
        assert!(html.contains(r#"["North","20"]"#));
        assert!(html.contains("\\u003c/script\\u003e"));
    }
    #[test]
    fn implicit_title_omits_formulas_and_ring_uses_overall_average() {
        let mut b = book();
        let c = &mut b.pages[0].charts[0];
        c.title.clear();
        c.kind = Kind::Ring;
        c.options.measure = "AVERAGE([Amount])".into();
        let html = String::from_utf8(export(b, 0, "", Options::default()).unwrap()).unwrap();
        assert!(!html.contains("AVERAGE("));
        let data: Value = serde_json::from_str(
            html.split_once("id=\"results\">")
                .unwrap()
                .1
                .split_once("</script>")
                .unwrap()
                .0,
        )
        .unwrap();
        let total = data["views"][0]["pages"][0]["charts"][0]["total"]
            .as_f64()
            .unwrap();
        assert!((total - 99791.0 / 3.0).abs() < 1e-9);
    }
    #[test]
    fn audience_denies_unreachable_tables_and_unknown_values() {
        let mut b = book();
        let mut rule = Filter {
            table: 1,
            col: 1,
            term: "Unknown".into(),
            ..Default::default()
        };
        assert!(restrict(&mut b, &rule, None).is_err());
        rule.term = "First".into();
        b.links.clear();
        assert!(restrict(&mut b, &rule, None).is_err());
    }
    #[test]
    fn selector_materializes_independent_results_for_every_page() {
        let mut b = book();
        b.pages.push(b.pages[0].clone());
        let html = String::from_utf8(
            export(
                b,
                0,
                "Sales",
                Options {
                    all: true,
                    split: true,
                    ..Default::default()
                },
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(html.matches(r#"["North","20"]"#).count(), 4);
        assert_eq!(html.matches(r#"["South","99771"]"#).count(), 4);
        assert_eq!(html.matches(r#""pages":["#).count(), 3);
    }
    #[test]
    fn paired_selectors_limit_and_intersect_restricted_rows() {
        let mut b = book();
        let mut o = Options {
            split: true,
            second: true,
            ..Default::default()
        };
        assert!(export(b.clone(), 0, "", o.clone()).is_err());
        o.secondary.col = 1;
        o.restrict = true;
        o.audience = Filter {
            table: 1,
            col: 1,
            term: "First".into(),
            ..Default::default()
        };
        let html = String::from_utf8(export(b.clone(), 0, "", o.clone()).unwrap()).unwrap();
        assert!(!html.contains("99771"));
        let data: Value = serde_json::from_str(
            html.split_once("id=\"results\">")
                .unwrap()
                .1
                .split_once("</script>")
                .unwrap()
                .0,
        )
        .unwrap();
        assert_eq!(data["views"].as_array().unwrap().len(), 6);
        assert_eq!(data["views"][5]["keys"], json!([1, 2]));
        assert_eq!(
            data["views"][5]["pages"][0]["charts"][0]["rows"],
            json!([["North", "8"]])
        );
        assert_eq!(data["views"][0]["pages"][0]["charts"][0]["selector"], 0);
        o.restrict = false;
        Arc::make_mut(&mut b.tables[0]).rows = (0..23)
            .map(|i| vec![format!("a{i}"), i.to_string(), String::new()])
            .collect();
        assert!(export(b, 0, "", o).is_err());
    }
    fn payload(b: Book, opts: Options) -> Value {
        let html = String::from_utf8(export(b, 0, "Sales", opts).unwrap()).unwrap();
        serde_json::from_str(
            html.split_once("id=\"results\">")
                .unwrap()
                .1
                .split_once("</script>")
                .unwrap()
                .0,
        )
        .unwrap()
    }
    #[test]
    fn patch171_web_titles_follow_the_selector_without_disclosing_formulas() {
        let mut b = book();
        b.pages[0].name = "Overview".into();
        let c = &mut b.pages[0].charts[0];
        c.title = "{page} · {table} · {axis} · {metric} · {filter}".into();
        c.options.measure = "SUM([Amount])".into();
        let mut text = Chart::new(Kind::Text, 0, None, 1);
        text.title = "Region {filter} · {page}".into();
        b.pages[0].charts.push(text);
        let opts = Options {
            split: true,
            dimension: Filter::default(),
            ..Default::default()
        };
        let result = payload(b.clone(), opts.clone());
        let charts = &result["views"][1]["pages"][0]["charts"];
        assert_eq!(charts[1]["title"], "Region North · Overview");
        let title = charts[0]["title"].as_str().unwrap();
        assert!(title.starts_with("Overview · Sales · City · ") && title.ends_with(" · North"));
        assert!(!result.to_string().contains("SUM("));
        assert_eq!(
            result["views"][2]["pages"][0]["charts"][1]["title"],
            "Region South · Overview"
        );
        // Pre-existing page filters may reference data outside the selected audience.
        b.pages[0].filters.push(Filter {
            term: "South".into(),
            ..Default::default()
        });
        let limited = payload(
            b,
            Options {
                restrict: true,
                audience: Filter {
                    term: "North".into(),
                    ..Default::default()
                },
                ..opts
            },
        );
        assert!(!limited.to_string().contains("South"));
        assert!(!limited.to_string().contains("SUM("));
    }
    #[test]
    fn scatter_keeps_formatted_axis_keys_and_native_values() {
        let mut b = book();
        let c = &mut b.pages[0].charts[0];
        c.kind = Kind::Scatter;
        c.options.raw_points = true;
        let rows = &mut Arc::make_mut(&mut b.tables[0]).rows;
        rows[0][0] = "1.000,25".into();
        rows[1][0] = "25%".into();
        rows[2][0] = "2,000.50".into();
        let data = payload(
            b,
            Options {
                split: true,
                ..Default::default()
            },
        );
        let c = &data["views"][0]["pages"][0]["charts"][0];
        assert_eq!(c["rows"][0][0], "1.000,25");
        assert_eq!(c["xValues"], json!([1000.25, 0.25, 2000.5]));
        assert_eq!(c["selector"], 0);
    }
    #[test]
    fn empty_intersections_never_reuse_previous_totals() {
        let mut b = book();
        let mut card = b.pages[0].charts[0].clone();
        card.kind = Kind::Card;
        b.pages[0].charts.push(card);
        let data = payload(
            b,
            Options {
                split: true,
                second: true,
                secondary: Filter {
                    table: 1,
                    col: 1,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        assert_eq!(data["views"].as_array().unwrap().len(), 9);
        let view = &data["views"][5];
        assert_eq!(view["keys"], json!([1, 2]));
        for c in view["pages"][0]["charts"].as_array().unwrap() {
            assert_eq!(c["rows"], json!([]));
            assert_eq!(c["total"], Value::Null);
        }
        assert_eq!(
            data["views"][8]["pages"][0]["charts"][1]["rows"][0][1],
            "99771"
        );
    }
    #[test]
    fn sparse_selector_export_preserves_real_values_and_rejects_bad_cells() {
        for kind in [Kind::Bar, Kind::Card, Kind::Ring] {
            let mut b = book();
            let opts = Options {
                split: true,
                ..Default::default()
            };
            b.pages[0].charts[0].kind = kind;
            Arc::make_mut(&mut b.tables[0]).rows[1][1].clear();
            let data = payload(b.clone(), opts.clone());
            assert_eq!(
                data["views"][1]["pages"][0]["charts"][0]["rows"][0][1],
                "20"
            );
            assert_eq!(data["views"][2]["pages"][0]["charts"][0]["rows"], json!([]));
            for bad in ["N/A", "NaN", "1e309"] {
                Arc::make_mut(&mut b.tables[0]).rows[1][1] = bad.into();
                assert!(export(b.clone(), 0, "", opts.clone()).is_err());
            }
            Arc::make_mut(&mut b.tables[0]).rows[1][1] = "7".into();
            b.pages[0].charts[0].agg = 8;
            let data = payload(b.clone(), opts.clone());
            assert_eq!(data["views"][1]["pages"][0]["charts"][0]["rows"][0][1], "8");
            assert_eq!(data["views"][2]["pages"][0]["charts"][0]["rows"], json!([]));
            b.pages[0].charts[0].options.measure = "SUM([Amount])/0".into();
            assert!(export(b, 0, "", opts).is_err());
        }
    }
    #[test]
    fn sparse_matrix_stack_and_combo_never_invent_zero() {
        let mut b = book();
        {
            let c = &mut b.pages[0].charts[0];
            c.kind = Kind::Column;
            c.options.detail = Some(2);
            c.options.mode = STACKED;
            c.agg = 7;
        }
        let opts = Options {
            split: true,
            ..Default::default()
        };
        // North has two observations but just one per legend key.
        let data = payload(b.clone(), opts.clone());
        assert_eq!(data["views"][1]["pages"][0]["charts"][0]["rows"], json!([]));
        b.pages[0].charts[0].options.mode = MATRIX;
        let data = payload(b.clone(), opts.clone());
        let row = &data["views"][1]["pages"][0]["charts"][0]["rows"][0];
        assert_eq!(row[0], "North");
        assert_eq!(row[1], "");
        assert_eq!(row[2], "");
        assert_eq!(data["views"][2]["pages"][0]["charts"][0]["rows"], json!([]));
        b.pages[0].charts[0].options.mode = COMBO;
        b.pages[0].charts[0].options.detail = Some(1);
        // A nonblank secondary series without its primary value must not vanish.
        assert!(export(b, 0, "", opts).is_err());
    }
    #[test]
    fn batch_refuses_passwords_invalid_scope_and_overwrites() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("web-qa-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let args = vec![dir.join("Sales.icraft"), dir.join("Web.html")];
        workspace::write_report(&book(), &args[0], "long private test pass").unwrap();
        assert!(command(args.clone()).is_err());
        assert!(!args[1].exists());
        workspace::write_report(&book(), &args[0], "").unwrap();
        let mut opts = args.clone();
        opts.extend(["--audience", "Territory", "Owner", "First"].map(PathBuf::from));
        command(opts).unwrap();
        assert!(command(args.clone()).is_err());
        assert!(!fs::read_to_string(&args[1]).unwrap().contains("South"));
        for f in args {
            fs::remove_file(f).unwrap()
        }
        fs::remove_dir(dir).unwrap();
    }
}
