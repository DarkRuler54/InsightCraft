use crate::locale::tr;
use crate::*;
#[path = "model_ui.rs"]
mod model_ui;
impl Studio {
    pub(super) fn surface(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        name: &str,
        content: impl FnOnce(&mut Studio, &mut Ui),
    ) {
        fill(ui.painter(), r, surface_color());
        let mut sub = child(ui, r.shrink(22.), name);
        ScrollArea::vertical().auto_shrink([false, false]).show(&mut sub, |ui| {
            ui.heading(name);
            ui.add_space(5.);
            if self.book.tables.is_empty() {
                ui.label(tr("Noch keine Tabellen geladen. Laden Sie lokale Daten oder geben Sie eine Tabelle ein.","No tables loaded. Open a local file or enter a table."));
                ui.horizontal(|ui| {
                    if primary(ui, tr("Daten abrufen","Get data")) {
                        self.act(0)
                    }
                    if ui.button(tr("Daten eingeben","Enter data")).clicked() {
                        self.act(3)
                    }
                });
                return;
            }
            content(self, ui);
        });
    }
    pub fn relationships(&mut self, ui: &mut Ui, r: Rect) {
        self.surface(ui, r, tr("Modellansicht","Model view"), |this, ui| {
            ui.label(tr("Verknüpfen Sie zwei Tabellen über gleiche Werte. Seitenfilter wirken von der Quelltabelle zur Zieltabelle.","Link tables by matching values. Page filters flow from the source table to the destination."));
            this.model_tools(ui);
            let n = this.book.tables.len();
            let names: Vec<_> = this.book.tables.iter().map(|t| t.name.clone()).collect();
            if n >= 2 {
                Frame::new().fill(paper()).stroke((1., edge_color())).corner_radius(6).inner_margin(16).show(ui, |ui| {
                    ui.columns(2, |cols| {
                        cols[0].strong(tr("Quelle","Source"));
                        cols[1].strong(tr("Ziel","Destination"));
                        if combo(&mut cols[0], "source", &names, &mut this.link.from) {
                            this.link.key = 0
                        }
                        if combo(&mut cols[1], "dest", &names, &mut this.link.to) {
                            this.link.foreign = 0
                        }
                        combo(&mut cols[0], "key", &this.book.tables[this.link.from].columns, &mut this.link.key);
                        combo(&mut cols[1], "foreign", &this.book.tables[this.link.to].columns, &mut this.link.foreign);
                    });
                    ui.add_space(5.);
                    if ui.button(tr("Passende Spalten vorschlagen","Suggest matching fields")).clicked() {this.suggest_link();}
                    if this.book.valid_link(&this.link) {
                        let stats=KeyStats::get(ui,&this.book,&this.link);
                        ui.horizontal_wrapped(|ui|{
                            ui.strong(stats.cardinality);
                            ui.label("·");
                            if stats.missing==0 {ui.label(tr("Alle Zielzeilen haben einen passenden Schlüssel.","All destination rows have a matching key."));}
                            else {ui.colored_label(Color32::from_rgb(150,90,15),if crate::locale::english() { format!("{} destination rows without a matching key",stats.missing) } else { format!("{} Zielzeilen ohne passenden Schlüssel",stats.missing) });}
                        });
                    }
                    ui.horizontal_wrapped(|ui|{
                        ui.checkbox(&mut this.link.inactive,tr("Inaktiv","Inactive")).on_hover_text(tr("In Kennzahlen mit USERELATIONSHIP verwenden.","Use with USERELATIONSHIP in measures."));
                        ui.checkbox(&mut this.link.both,tr("Beide Filterrichtungen","Both filter directions"));
                        ui.checkbox(&mut this.link.many,"n:m").on_hover_text(tr("Mehrere Kategorien pro Schlüssel. Gesamtsummen zählen jede Wertzeile einmal.","Multiple categories per key. Grand totals count each fact row once."));
                    });
                    let exists=this.book.links.iter().any(|l|l.same_columns(&this.link));
                    let action=if exists{ tr("Beziehung aktualisieren","Update relationship") }else{tr("Beziehung erstellen","Create relationship")};
                    if primary(ui,action){
                        if let Err(e)=this.commit_link(){this.message(&e);}
                    }
                });
            } else {
                ui.label(tr("Zum Verknüpfen wird eine zweite Tabelle benötigt.","Load another table to create a relationship."));
            }
            ui.add_space(6.);
            this.model_diagram(ui);
            let mut del = None;
            let mut select = None;
            for (i, l) in this.book.links.iter().enumerate() {
                let a = &this.book.tables[l.from];
                let b = &this.book.tables[l.to];
                ui.horizontal(|ui| {
                    if ui.button(tr("Entfernen","Remove")).clicked() {
                        del = Some(i)
                    }
                    if ui.selectable_label(this.link==*l,format!("{}  [{}]   {}   {}  [{}] {}", a.name, a.columns[l.key], l.direction(),b.name, b.columns[l.foreign],if l.many{"n:m"}else{""})).clicked() { select=Some(l.clone()); }
                });
            }
            if let Some(link)=select { this.link=link; }
            if let Some(i) = del {
                let mut next = this.book.clone();
                next.links.remove(i);
                match next.validate().and_then(|_|next.validate_inline_change(&this.book,None)) {
                    Ok(()) => { this.mark(); this.book = next; }
                    Err(e) => this.message(&e),
                }
            }
            ui.add_space(9.);
            if ui.button(tr("+  Weitere Daten abrufen","+  Get more data")).clicked() {
                this.act(0)
            }
        });
    }
    pub fn computation(&mut self, ui: &mut Ui, r: Rect) {
        self.surface(ui, r, tr("Berechnete Spalte","Calculated column"), |this, ui| {
            ui.label(tr("Die Formel wird im Bericht gespeichert. Bei Änderungen und beim Aktualisieren werden die Werte neu berechnet.","The report stores the formula and recalculates values after edits and refreshes."));
            ui.add_space(8.);
            let names: Vec<_> = this.book.tables.iter().map(|t| t.name.clone()).collect();
            ui.set_max_width(810.);
            ui.label(tr("Tabelle","Table"));
            if combo(ui, "comp_table", &names, &mut this.tab) {
                this.row = None;
                this.search_data.clear();
                this.expression.clear();
            }
            ui.label(tr("Name der neuen Spalte","New column name"));
            ui.add(TextEdit::singleline(&mut this.new_col).desired_width(500.));
            ui.label(tr("Felder zum Einfügen","Insert fields"));
            ui.horizontal_wrapped(|ui| {
                for col in &this.book.tables[this.tab].columns {
                    if ui.button(col).clicked() {
                        this.expression.push_str(&format!("[{}]", col.replace(']', "]]")));
                    }
                }
            });
            ui.label(tr("Ausdruck","Expression"));
            ui.add(TextEdit::multiline(&mut this.expression).desired_width(f32::INFINITY).desired_rows(3).code_editor());
            ui.horizontal_wrapped(|ui| {
                for op in [" + ", " - ", " * ", " / ", "(", ")", "ABS(", tr("RUNDEN(","ROUND("), "; ", tr("JAHR(","YEAR("), tr("QUARTAL(","QUARTER("), tr("MONAT(","MONTH("), tr("TAG(","DAY(")] {
                    if ui.button(op).clicked() {
                        this.expression.push_str(op)
                    }
                }
            });
            ui.label(tr("Unterstützt werden Grundrechenarten, Prozent, Klammern, ABS und RUNDEN mit Semikolon vor der Anzahl der Nachkommastellen.","Use arithmetic, percentages, parentheses, ABS or ROUND. Separate the number of decimal places with a semicolon."));
            ui.small(tr("JAHR, QUARTAL, MONAT und TAG erwarten ein Datumsfeld in eckigen Klammern. Beispiel: MONAT([Datum]) für JJJJ-MM-TT oder TT.MM.JJJJ.","YEAR, QUARTER, MONTH and DAY take a date column in brackets. Use MONTH([Date]) with YYYY-MM-DD or DD.MM.YYYY dates."));
            ui.add_space(10.);
            if primary(ui, tr("Spalte berechnen","Calculate column")) {
                let t = &this.book.tables[this.tab];
                let name = this.new_col.trim().to_owned();
                if name.is_empty() || t.unique(&name) != name {
                    this.message(tr("Bitte einen neuen, eindeutigen Spaltennamen angeben.","Enter a unique name for the new column."));
                    return;
                }
                let expr = this.expression.trim().to_owned();
                match query::append(this, query::Step::Calculate { name, expr }) {
                    Ok(()) => {
                        this.col = this.book.tables[this.tab].columns.len()-1;
                        this.new_col.clear();
                        this.expression.clear();
                        this.show(5);
                        this.status = tr("Berechnete Spalte hinzugefügt","Calculated column added").into();
                    }
                    Err(e) => this.message(&e),
                }
            }
            ui.add_space(12.);
            if ui.link(tr("Formeln in den Abfrageschritten bearbeiten","Edit formulas in query steps")).clicked() { this.show(8); }
            for (name,expr) in query::calculated(&this.book,this.tab) {
                ui.label(format!("{name} = {expr}"));
            }
        });
    }
    pub fn structure(&mut self, ui: &mut Ui, r: Rect) {
        self.surface(ui, r, tr("Modellstruktur","Model structure"), |this, ui| {
            ui.label(
                tr("Übersicht der Tabellen, Felder, Beziehungen und Berichtsseiten ohne Zellinhalte.","Tables, fields, relationships and report pages without cell contents."),
            );
            let mut out = String::new();
            for t in &this.book.tables {
                out += &if crate::locale::english() { format!("Table  {}    ({} rows)\n", t.name, t.rows.len()) } else { format!("Tabelle  {}    ({} Zeilen)\n", t.name, t.rows.len()) };
                for (i, c) in t.columns.iter().enumerate() {
                    out += &format!(
                        "    {}    {}\n",
                        if t.numeric(i) { tr("Zahl","Number") } else { "Text" },
                        c
                    )
                }
                out += "\n";
            }
            for l in &this.book.links {
                let a = &this.book.tables[l.from];
                let b = &this.book.tables[l.to];
                out += &format!(
                    "{}[{}] {} {}[{}]\n",
                    a.name, a.columns[l.key],l.direction(), b.name, b.columns[l.foreign]
                );
            }
            for p in &this.book.pages {
                out += &if crate::locale::english() { format!("\nPage  {}  ·  {} filters\n", p.name, p.filters.len()) } else { format!("\nSeite  {}  ·  {} Filter\n", p.name, p.filters.len()) };
                for chart in &p.charts {
                    out += &format!("    {}\n", chart.kind.label())
                }
            }
            if ui.button(tr("Struktur kopieren","Copy structure")).clicked() {
                ui.ctx().copy_text(out.clone());
                this.status = tr("In die Zwischenablage kopiert","Copied to clipboard").into();
            }
            Frame::new().fill(paper()).inner_margin(18).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.monospace(out);
            });
        });
    }
    pub fn dialogs(&mut self, ctx: &Context) {
        let state = self.dialog;
        let (title, w) = match state {
            Dialog::File => return self.backstage(ctx),
            Dialog::Commands => (tr("Befehl suchen", "Find command"), 420.),
            Dialog::Privacy => (tr("Datenschutz", "Privacy"), 480.),
            Dialog::Confirm => (tr("Änderungen speichern?", "Save changes?"), 420.),
            Dialog::Preview => (tr("Vorschau", "Preview"), 740.),
            Dialog::Paste => (tr("Daten eingeben", "Enter data"), 560.),
            Dialog::Sources => (tr("Daten abrufen", "Get data"), 455.),
            Dialog::Help => (tr("InsightCraft · Hilfe", "InsightCraft · Help"), 550.),
            Dialog::DeleteTable => (tr("Tabelle löschen?", "Delete table?"), 420.),
            Dialog::DeletePage => (tr("Seite löschen?", "Delete page?"), 420.),
            Dialog::Rename => (tr("Seite umbenennen", "Rename page"), 380.),
            _ => (tr("Hinweis", "Information"), 435.),
        };
        let mut open = true;
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        Window::new(title).id(Id::new(("dlg", title))).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).open(&mut open).show(ctx, |ui| {
            ui.set_width(w);
            ui.add_space(6.);
            match state {
                Dialog::File => unreachable!(),
                Dialog::Commands => {
                    let e = ui.add(TextEdit::singleline(&mut self.cmd).hint_text(tr("Befehle durchsuchen","Search commands")).desired_width(w));
                    e.request_focus();
                    let enter = ui.input(|i| i.key_pressed(Key::Enter));
                    let mut first = true;
                    ScrollArea::vertical().max_height(310.).show(ui, |ui| {
                        for (i, a) in shell::actions().iter().enumerate() {
                            if a.to_lowercase().contains(&self.cmd.to_lowercase()) {
                                if ui.selectable_label(first, *a).clicked() || enter && first {
                                    self.act(i);
                                    break;
                                }
                                first = false;
                            }
                        }
                        if first {
                            ui.label(tr("Keine weiteren Treffer.","No more results."));
                        }
                    });
                }
                Dialog::Sources => {
                    ui.label(tr("Wählen Sie eine Datei, eine Datenbank oder die manuelle Eingabe.","Choose a file, connect to a database or enter data manually."));
                    ScrollArea::vertical().id_salt("local_source_choices").max_height((ctx.screen_rect().height()-185.).clamp(150.,470.)).show(ui,|ui|{
                    if ui.add_sized([w,35.],Button::new(tr("Ordner  ·  Gleichartige Dateien kombinieren","Folder  ·  Combine matching data files"))).clicked() {
                        self.pick_folder(false);
                    }
                    if ui.add_sized([w,35.],Button::new(tr("Lokale Dateien  ·  XML, ZIP und weitere Formate","Local files  ·  XML, ZIP and other formats"))).clicked(){
                        self.pick(3,false);
                    }
                    for (a, info) in [(1, tr("XLSX, ODS  ·  Arbeitsblätter auswählen","XLSX, ODS  ·  Select worksheets")), (2, tr("CSV, TSV oder TXT  ·  Erste Zeile als Kopfzeile","CSV, TSV or TXT  ·  First row contains headers")), (32, tr("JSON, JSONL  ·  Auch verschachtelte Objekte","JSON, JSONL  ·  Including nested objects")), (43,tr("Power BI  ·  PBIX / PBIT / PBIP / PBIR","Power BI  ·  PBIX / PBIT / PBIP / PBIR")), (34, tr("SQLite / ODBC  ·  SQL-Datenbank","SQLite / ODBC  ·  SQL database")), (3, tr("Tabelle einfügen oder Text eingeben","Paste a table or enter text"))] {
                        if ui.add_sized([w, 35.], Button::new(info)).clicked() {
                            self.act(a);
                        }
                    }
                    });
                    if ui.add_sized([w,35.],Button::new(tr("Weitere Formate · Parquet, DuckDB, XLS, XLSB, Access, PDF …","More formats · Parquet, DuckDB, XLS, XLSB, Access, PDF …"))).clicked(){self.dialog=Dialog::None; self.local_tools.tab=4; self.hub.panel=workspace::Panel::LocalTools;}
                    ui.small(tr("Dateien oder einen Ordner direkt ins Fenster ziehen. Ein Ordner kombiniert alle passenden Dateien der obersten Ebene.","Drop files or a folder here. A folder combines all supported files on the top level."));
                }
                Dialog::Paste => {
                    ui.label(tr("Tabellenname","Table name"));
                    ui.add(TextEdit::singleline(&mut self.name).hint_text(tr("Tabelle","Table")).desired_width(w));
                    ui.label(tr("Kopieren Sie Zellen aus einer Tabelle oder geben Sie Text mit Semikolon, Komma oder Tabulator ein. Die erste Zeile enthält die Spaltennamen.","Copy cells from a spreadsheet, or enter text separated by semicolons, commas or tabs. Use the first row for column headers."));
                    ScrollArea::vertical().max_height(215.).show(ui, |ui| {
                        ui.add(TextEdit::multiline(&mut self.paste).desired_rows(9).desired_width(w).code_editor());
                    });
                    ui.horizontal(|ui| {
                        if primary(ui, tr("Vorschau","Preview")) {
                            match import::parse(if self.name.trim().is_empty() { tr("Tabelle","Table") } else { self.name.trim() }, &self.paste) {
                                Ok(t) => {
                                    self.preview = vec![t];
                                    self.chosen = vec![true];
                                    self.sample = 0;
                                    self.refresh = false;
                                    self.dialog = Dialog::Preview;
                                    self.err.clear();
                                }
                                Err(e) => self.err = e,
                            }
                        }
                        if ui.button(tr("Abbrechen","Cancel")).clicked() {
                            cancel = true;
                        }
                    });
                    if !self.err.is_empty() {
                        ui.colored_label(crate::ui::error_text(), &self.err);
                    }
                }
                Dialog::Preview => {
                    if self.preview.is_empty() {
                        cancel = true;
                        return;
                    }
                    if self.preview.len() > 1 {
                        if !self.refresh {
                            ui.horizontal_wrapped(|ui|{
                                let count=self.chosen.iter().filter(|v|**v).count();
                                let total=self.chosen.len();
                                ui.label(if crate::locale::english(){format!("{count} of {total} tables")}else{format!("{count} von {total} Tabellen")});
                                if ui.button(tr("Alle auswählen","Select all")).clicked(){self.chosen.fill(true);}
                                if ui.button(tr("Auswahl aufheben","Clear selection")).clicked(){self.chosen.fill(false);}
                            });
                        }
                        ScrollArea::vertical().id_salt("sheets").max_height(82.).show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (i, t) in self.preview.iter().enumerate() {
                                    if !self.refresh && ui.checkbox(&mut self.chosen[i], "").clicked() {
                                        self.sample = i
                                    }
                                    let label=if let Some(source)=self.preview_paths.get(i).and_then(|p|p.file_name()){
                                        let file=source.to_string_lossy();
                                        if [".xlsx",".ods",".zip"].iter().any(|e|file.to_lowercase().ends_with(e)){format!("{file} · {}",t.name)}else{file.into_owned()}
                                    }else{t.name.clone()};
                                    if ui.selectable_label(self.sample == i, label).clicked() {
                                        self.sample = i;
                                        self.chosen[i] = true;
                                    }
                                }
                            });
                        });
                    }
                    let t = &self.preview[self.sample];
                    if let Some(path)=self.preview_paths.get(self.sample) {
                        ui.add(Label::new(path.display().to_string()).truncate()).on_hover_text(path.display().to_string());
                    }
                    if self.quality.as_ref().is_some_and(|p|p.sheet!=self.sample){self.quality=None;}
                    ui.horizontal(|ui|{
                        if ui.selectable_label(self.quality.is_some(),tr("Datenqualität","Data quality")).clicked(){
                            self.quality=if self.quality.is_some(){None}else{Some(import::Profile::new(self.sample,t))};
                        }
                        let title=if crate::locale::english() { format!("{}   ·   {} columns   ·   {} rows", t.name, t.columns.len(), t.rows.len()) } else { format!("{}   ·   {} Spalten   ·   {} Zeilen", t.name, t.columns.len(), t.rows.len()) };
                        ui.add(Label::new(RichText::new(&title).strong()).truncate()).on_hover_text(title);
                    });
                    ScrollArea::both().id_salt(("preview",self.quality.is_some(),self.sample)).auto_shrink([false, false]).max_height(235.).show(ui, |ui| {
                        if let Some(profile)=&self.quality{profile.display(ui,t);return;}
                        Grid::new("sample").striped(true).min_col_width(105.).max_col_width(180.).show(ui, |ui| {
                            for col in &t.columns {
                                ui.add(Label::new(RichText::new(col).strong().color(accent())).truncate());
                            }
                            ui.end_row();
                            for r in t.rows.iter().take(30) {
                                for v in r {
                                    ui.add(Label::new(v).truncate());
                                }
                                ui.end_row();
                            }
                        });
                    });
                    if self.refresh {
                        ui.strong(if crate::locale::english() { format!("Destination table · {}", self.book.tables[self.tab].name) } else { format!("Zieltabelle: {}", self.book.tables[self.tab].name) });
                    }
                    ui.small(if self.quality.is_some(){tr("Leere Zellen zählen getrennt. Zurück zur Vorschau mit Datenqualität. Die Werte bleiben unverändert.","Blank cells count separately. Click Data quality again for the preview. Values are unchanged.")}else if self.refresh { tr("Die Abfrageschritte und Formeln werden erneut ausgeführt. Manuelle Zeilenänderungen werden ersetzt.","Query steps and formulas will run again. New source data replaces manual row edits.") } else { tr("Vorschau der ersten 30 Zeilen. Beim Laden werden alle Zeilen übernommen.","Preview of the first 30 rows. All rows will load.") });
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(self.refresh || self.chosen.contains(&true), |ui| {
                            if primary(ui, if self.refresh { tr("Tabelle ersetzen","Replace table") } else { tr("Laden","Load") }) {
                                self.accept(false)
                            }
                            if ui.button(tr("Daten transformieren","Transform data")).clicked() {
                                self.accept(true)
                            }
                        });
                        if ui.button(tr("Abbrechen","Cancel")).clicked() {
                            cancel = true
                        }
                    });
                }
                Dialog::Confirm => {
                    ui.label(tr("Der Bericht enthält ungespeicherte Änderungen.","This report contains unsaved changes."));
                    ui.horizontal(|ui| {
                        if primary(ui, tr("Speichern","Save")) {
                            self.dialog = Dialog::None;
                            if self.save(false) {
                                self.proceed()
                            }
                        }
                        if ui.button(tr("Verwerfen","Discard")).clicked() {
                            self.proceed();
                        }
                        if ui.button(tr("Abbrechen","Cancel")).clicked() {
                            cancel = true
                        }
                    });
                }
                Dialog::DeletePage | Dialog::DeleteTable => {
                    ui.label(if state == Dialog::DeletePage { tr("Die Seite wird mit allen Visuals und Filtern entfernt.","This removes the page and all its visuals and filters.") } else { tr("Die Tabelle und ihre zugehörigen Visuals, Filter, Lesezeichen und Beziehungen werden aus diesem Bericht entfernt.","This removes the table and all its associated visuals, filters, bookmarks and relationships from this report.") });
                    ui.horizontal(|ui| {
                        if ui.button(tr("Löschen","Delete")).clicked() {
                            if state == Dialog::DeletePage && self.book.pages.len() > 1 {
                                self.mark();
                                let old=self.book.pages.remove(self.page).name;
                                for c in self.book.pages.iter_mut().flat_map(|p|&mut p.charts){
                                    if c.design.target_page==old {c.design.target_page.clear();}
                                }
                                self.switch_page(self.page.saturating_sub(1));
                            } else if state == Dialog::DeleteTable {
                                let mut next = self.book.clone();
                                if let Err(e) = query::can_delete(&next, self.tab).and_then(|_| {
                                    next.delete_table(self.tab);
                                    next.validate()?;
                                    next.validate_inline_change(&self.book, Some(self.tab))
                                }) {
                                    self.message(&e);
                                    return;
                                }
                                self.mark();
                                self.book = next;
                                self.tab = 0;
                                self.col = 0;
                                self.row = None;
                                self.selected = None;
                                self.search_data.clear();
                            }
                            self.dialog = Dialog::None;
                        }
                        if primary(ui, tr("Abbrechen","Cancel")) {
                            cancel = true
                        }
                    });
                }
                Dialog::Rename => {
                    ui.add(TextEdit::singleline(&mut self.name).desired_width(w));
                    if primary(ui, tr("Umbenennen","Rename")) && !self.name.trim().is_empty() {
                        if self.book.pages.iter().enumerate().any(|(i,p)|i!=self.page && p.name==self.name.trim()){
                            self.message(tr("Der Seitenname ist schon vergeben.","This page name already exists."));
                            return;
                        }
                        self.mark();
                        let new=self.name.trim().to_owned();
                        let old=std::mem::replace(&mut self.book.pages[self.page].name,new.clone());
                        for c in self.book.pages.iter_mut().flat_map(|p|&mut p.charts){
                            if !old.is_empty() && c.design.target_page==old { c.design.target_page=new.clone(); }
                        }
                        self.dialog = Dialog::None;
                    }
                }
                Dialog::Help => {
                    if ui.button(tr("Beispiel und Offline-Handbuch …","Example and offline guide …")).clicked(){self.dialog=Dialog::None;self.local_tools.tab=5;self.hub.panel=workspace::Panel::LocalTools;}
                    ui.strong(tr("Vom Import zum Bericht","From data to report"));
                    for text in [
                        tr("1. Laden Sie eine Datei oder fügen Sie eine Tabelle mit Spaltenüberschriften ein. Prüfen Sie die Vorschau und wählen Sie Laden.","1. Load a file or paste a table with headers. Review the preview and choose Load."),
                        tr("2. Wählen Sie ein Diagramm. Unter Erstellen bestimmen Sie die Tabelle, die Kategorie und den Wert. Format ändert Titel und Farbe.","2. Choose a chart. Under Build, set the table, category and value. Use Format to change the title and color."),
                        tr("3. Ziehen Sie ein Visual an seine Position. Der Griff unten rechts ändert die Größe. Ein Klick auf eine Kategorie filtert die Seite. Ein erneuter Klick hebt den Filter auf.","3. Drag a visual to move it. Use the bottom-right handle to resize it. Click a category to filter the page. Click again to remove the filter."),
                        tr("4. Über die linke Leiste gelangen Sie zu Tabellen, Beziehungen und Berechnungen. Im Menü Datei speichern Sie den Bericht oder exportieren die aktuelle Seite.","4. Use the left sidebar for tables, relationships and calculations. The File menu lets you save the report or export the current page."),
                    ] {
                        ui.label(text);
                    }
                    ui.label(tr("5. Unter Daten transformieren finden Sie die Abfrageschritte. Beim Aktualisieren werden die Schritte und Formeln erneut ausgeführt.", "5. Choose Transform data to view query steps. Refresh runs the steps and recalculates formulas."));
                    ui.separator();
                    ui.label(tr("Strg+N  Neu     Strg+O  Öffnen     Strg+S  Speichern     Strg+K  Suchen\nStrg+Z / Y  Rückgängig / Wiederholen     Strg+D  Duplizieren\nF11  Präsentation     Esc  Zurück     Entf  Visual löschen","Ctrl+N  New     Ctrl+O  Open     Ctrl+S  Save     Ctrl+K  Search\nCtrl+Z / Y  Undo / Redo     Ctrl+D  Duplicate\nF11  Present     Esc  Back     Del  Remove visual"));
                    ui.label(tr("Datei → Power BI · Import/Export liest Layouts und exportiert PBIP, PBIT, Thin-PBIX oder PBIX mit Daten. Modellexporte enthalten alle Zeilen. Der PBIX-Export mit Daten erfordert den optionalen Python-Adapter. Für Datenzeilen aus PBIX benötigen Sie zusätzlich eine lokale Python-Umgebung mit PBIXRay. Die PBIX-Anleitung liegt unter Tools\\PBIX. Der HTML-Export speichert eine lokale Datei und lädt nichts hoch.","File → Power BI · Import/Export reads layouts and exports PBIP, PBIT, thin PBIX or PBIX with data. Model exports include all rows. PBIX data export requires the optional Python adapter. Importing rows from PBIX also needs a local Python environment with PBIXRay. See Tools\\PBIX for the guide. HTML export saves a local file without uploading it."));
                    ui.small(tr("InsightCraft 1.7.1 · Open Source · Berichtsformat .icraft","InsightCraft 1.7.1 · Open source · .icraft reports"));
                    if ui.link(tr("Datenschutz und Speicherort","Privacy and storage")).clicked() {
                        self.dialog = Dialog::Privacy;
                    }
                }
                Dialog::Privacy => {
                    ui.strong(tr("Lokale Verarbeitung","Local processing"));
                    ui.label(tr("InsightCraft benötigt kein Konto und versendet keine Nutzungsstatistiken. Lokale Berichte funktionieren offline. Externe SQL-Datenquellen werden auf Ihre Anforderung kontaktiert.","InsightCraft requires no account and sends no usage statistics. Local reports work offline. External SQL sources are contacted at your request."));
                    ui.label(tr("Ohne Kennwort enthalten Berichte Tabellen, Abfrageschritte und alle gespeicherten Zeilen im Klartext, auch bei aktiven Seitenfiltern. Der Kennwortschutz verschlüsselt den Bericht. Wiederherstellungsdaten werden mit Windows-Datenschutz (DPAPI) im Benutzerprofil geschützt.","Without password protection, reports store tables, query steps and all saved rows as plain text, including rows hidden by page filters. Setting a password encrypts the report. Windows Data Protection (DPAPI) protects recovery data in your user profile."));
                    if let Ok(p) = folder() {
                        ui.monospace(p.to_string_lossy().as_ref());
                        if ui.button(tr("Ordnerpfad kopieren","Copy folder path")).clicked() {
                            ui.ctx().copy_text(p.display().to_string());
                        }
                    }
                    ui.label(tr("Separat gespeicherte Verbindungsprofile können Kennwörter enthalten. Windows schützt sie für Ihr Konto. Nur selbst erstellte Profile laden.","Saved connection profiles may contain passwords. Windows protects them for your account. Only load profiles you created."));
                    ui.label(tr("Löschen Sie nicht mehr benötigte Berichte, Wiederherstellungsdateien und Exporte. Beim Deinstallieren bleiben Ihre Dateien erhalten. Achten Sie auf sichere Speicherorte und Zugriffsrechte.","Delete reports, recovery files and exports when no longer needed. Uninstalling the app leaves your files in place. Choose secure storage and limit access."));
                    ui.label(tr("Verantwortlich für Rechtsgrundlage, Aufbewahrung, Weitergabe und Schutz personenbezogener Daten ist die einsetzende Stelle.","Your organization is responsible for a lawful basis, retention, disclosure and protection of personal information."));
                }
                Dialog::Error => {
                    ScrollArea::vertical()
                        .max_height((ctx.screen_rect().height() - 160.).clamp(120., 420.))
                        .auto_shrink([false, true])
                        .show(ui, |ui| { ui.label(&self.err); });
                    if primary(ui, "OK") {
                        cancel = true;
                    }
                }
                Dialog::None => {}
            }
        });
        if cancel || !open {
            self.dialog = Dialog::None;
            self.pending = Pending::None;
            self.paste.clear();
            self.err.clear();
            self.discard_preview();
        }
        if self.dialog != Dialog::Preview && state == Dialog::Preview {
            self.discard_preview();
        }
    }
}

/// Short summaries cached for the selected pair. Weak references prevent retaining old
/// tables after edits, refresh or undo and also prevent address reuse cache hits.
#[derive(Clone)]
struct KeyStats {
    source: std::sync::Weak<Table>,
    destination: std::sync::Weak<Table>,
    link: model::Link,
    cardinality: &'static str,
    missing: usize,
}

impl KeyStats {
    fn get(ui: &Ui, book: &Book, link: &model::Link) -> Self {
        let id = ui.id().with("key_metrics");
        let a = &book.tables[link.from];
        let b = &book.tables[link.to];
        if let Some(stats) = ui.data(|d| d.get_temp::<Self>(id)) {
            if stats.link == *link
                && stats.source.ptr_eq(&Arc::downgrade(a))
                && stats.destination.ptr_eq(&Arc::downgrade(b))
            {
                return stats;
            }
        }
        let source: std::collections::HashSet<_> =
            a.rows.iter().map(|r| r[link.key].as_str()).collect();
        let mut distinct = std::collections::HashSet::new();
        let mut missing = 0;
        for row in &b.rows {
            let item = row[link.foreign].as_str();
            distinct.insert(item);
            if !source.contains(item) {
                missing += 1;
            }
        }
        let cardinality = match (source.len() == a.rows.len(), distinct.len() == b.rows.len()) {
            (true, true) => "1 → 1",
            (true, false) => "1 → n",
            (false, true) => "n → 1",
            (false, false) => "n → m",
        };
        let stats = Self {
            source: Arc::downgrade(a),
            destination: Arc::downgrade(b),
            link: link.clone(),
            cardinality,
            missing,
        };
        ui.data_mut(|d| d.insert_temp(id, stats.clone()));
        stats
    }
}

fn model_columns(book: &Book) -> Vec<usize> {
    let n = book.tables.len();
    let mut layer = vec![0; n];
    let mut incoming = vec![0; n];
    let mut children = vec![vec![]; n];
    for l in book.links.iter().filter(|l| !l.inactive) {
        incoming[l.to] += 1;
        children[l.from].push(l.to);
    }
    let mut nodes: Vec<_> = (0..n).filter(|&j| incoming[j] == 0).collect();
    while let Some(i) = nodes.pop() {
        for &j in &children[i] {
            layer[j] = layer[j].max(layer[i] + 1);
            incoming[j] -= 1;
            if incoming[j] == 0 {
                nodes.push(j);
            }
        }
    }
    // Distribute isolated tables instead of stacking them in one column.
    let mut alone = 0;
    for (i, column) in layer.iter_mut().enumerate() {
        if *column == 0 && children[i].is_empty() {
            *column = alone % 3;
            alone += 1;
        }
    }
    layer
}

impl Studio {
    fn model_diagram(&mut self, ui: &mut Ui) {
        const NODE: f32 = 220.;
        const GAP: f32 = 96.;
        let layers = model_columns(&self.book);
        let right = layers.iter().max().copied().unwrap_or_default();
        let mut heights = vec![28.; right + 1];
        let mut positions = vec![];
        let mut fields = vec![vec![]; self.book.tables.len()];
        for link in &self.book.links {
            fields[link.from].push(link.key);
            fields[link.to].push(link.foreign);
        }
        for (i, table) in self.book.tables.iter().enumerate() {
            let list = &mut fields[i];
            list.extend(0..table.columns.len().min(5));
            if self.link.from == i && self.link.key < table.columns.len() {
                list.push(self.link.key);
            }
            if self.link.to == i && self.link.foreign < table.columns.len() {
                list.push(self.link.foreign);
            }
            list.sort_unstable();
            list.dedup();
            let col = layers[i];
            let h = 88. + list.len() as f32 * 23.;
            positions.push(rect(9. + col as f32 * (NODE + GAP), heights[col], NODE, h));
            heights[col] += h + 25.;
        }
        let height = heights.into_iter().fold(0., f32::max);
        ui.small(tr("Ziehen Sie eine Spalte auf ein Zielfeld, um eine Beziehung vorzubereiten. Die Pfeile zeigen die Filterrichtung.","Drag a column to a destination field to prepare a relationship. Arrows show the filter direction."));
        let mut open = None;
        let mut pair = None;
        ScrollArea::both()
            .id_salt("diagram")
            .max_height(380.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(
                    vec2(NODE + (NODE + GAP) * right as f32 + 18., height),
                    Sense::hover(),
                );
                let p = ui.painter_at(area);
                let cards: Vec<_> = positions
                    .iter()
                    .map(|r| r.translate(area.min.to_vec2()))
                    .collect();
                for (i, l) in self.book.links.iter().enumerate() {
                    let key_slot = |t: usize, k: usize| {
                        fields[t].iter().position(|&n| n == k).unwrap_or_default() as f32
                    };
                    let start =
                        cards[l.from].right_top() + vec2(0., 68. + 23. * key_slot(l.from, l.key));
                    let end =
                        cards[l.to].left_top() + vec2(0., 68. + 23. * key_slot(l.to, l.foreign));
                    let selected = *l == self.link;
                    let color = if selected { accent() } else { muted() };
                    let mut points = vec![start];
                    if layers[l.to] == layers[l.from] + 1 {
                        let x = 0.5 * (start.x + end.x) + 8. * ((i % 5) as f32 - 2.);
                        points.extend([pos2(x, start.y), pos2(x, end.y)]);
                    } else {
                        let y = area.top() + 6. + (i % 4) as f32 * 4.;
                        points.extend([
                            start + vec2(25., 0.),
                            pos2(start.x + 25., y),
                            pos2(end.x - 25., y),
                            end - vec2(25., 0.),
                        ]);
                    }
                    points.push(end - vec2(8., 0.));
                    let stroke = Stroke::new(if selected { 2.3_f32 } else { 1.4_f32 }, color);
                    if l.inactive {
                        p.extend(Shape::dashed_line(&points, stroke, 6., 5.));
                    } else {
                        p.add(Shape::line(points, stroke));
                    }
                    if l.both {
                        p.add(Shape::convex_polygon(
                            vec![start, start + vec2(9., 5.), start + vec2(9., -5.)],
                            color,
                            Stroke::NONE,
                        ));
                    } else {
                        p.circle_filled(start, 3.8, color);
                    }
                    p.add(Shape::convex_polygon(
                        vec![end, end - vec2(9., 5.), end - vec2(9., -5.)],
                        color,
                        Stroke::NONE,
                    ));
                }
                for (i, (r, t)) in cards.iter().zip(&self.book.tables).enumerate() {
                    if !ui.is_rect_visible(*r) {
                        continue;
                    }
                    let paint = ui.painter_at(*r);
                    let focused = self.link.from == i || self.link.to == i;
                    paint.rect_filled(*r, 6, paper());
                    border(&paint, *r, 6, if focused { accent() } else { edge_color() });
                    let bounds = r.shrink(9.);
                    let title = rect(bounds.left(), bounds.top(), bounds.width(), 23.);
                    bold(
                        &ui.painter_at(title),
                        title.left_center(),
                        Align2::LEFT_CENTER,
                        t.name.chars().take(80).collect::<String>(),
                        15.,
                        accent(),
                    );
                    txt(
                        &paint,
                        bounds.left_top() + vec2(0., 23.),
                        Align2::LEFT_TOP,
                        if crate::locale::english() {
                            format!("{} rows   ·   {} columns", t.rows.len(), t.columns.len())
                        } else {
                            format!("{} Zeilen   ·   {} Spalten", t.rows.len(), t.columns.len())
                        },
                        12.,
                        muted(),
                    );
                    line(
                        &paint,
                        r.left_top() + vec2(1., 52.),
                        r.right_top() + vec2(-1., 52.),
                        edge_color(),
                    );
                    for (j, &col) in fields[i].iter().enumerate() {
                        let field = rect(
                            bounds.left(),
                            r.top() + 57. + 23. * j as f32,
                            bounds.width(),
                            22.,
                        );
                        let response = ui
                            .interact(
                                field,
                                ui.id().with(("model_field", i, col)),
                                Sense::click_and_drag(),
                            )
                            .on_hover_cursor(CursorIcon::Grab);
                        response.dnd_set_drag_payload((i, col));
                        if let Some(source) = response.dnd_release_payload::<(usize, usize)>() {
                            if source.0 != i
                                && self
                                    .book
                                    .tables
                                    .get(source.0)
                                    .is_some_and(|t| source.1 < t.columns.len())
                            {
                                pair = Some(model::Link {
                                    from: source.0,
                                    key: source.1,
                                    to: i,
                                    foreign: col,
                                    ..Default::default()
                                });
                            }
                        }
                        let marked = self.link.from == i && self.link.key == col
                            || self.link.to == i && self.link.foreign == col;
                        if response.contains_pointer() || marked {
                            paint.rect_filled(field, 3, tint());
                        }
                        let label = &t.columns[col];
                        let glyph = if t.numeric(col) { "Σ" } else { "Aa" };
                        txt(
                            &paint,
                            field.left_center() + vec2(4., 0.),
                            Align2::LEFT_CENTER,
                            glyph,
                            12.,
                            muted(),
                        );
                        txt(
                            &ui.painter_at(field),
                            field.left_center() + vec2(31., 0.),
                            Align2::LEFT_CENTER,
                            label.chars().take(80).collect::<String>(),
                            13.,
                            if marked { accent() } else { ink() },
                        );
                        response.on_hover_text(label);
                    }
                    let footer = rect(bounds.left(), r.bottom() - 30., bounds.width(), 23.);
                    let action = if fields[i].len() < t.columns.len() {
                        tr("Alle Spalten anzeigen", "Show all columns")
                    } else {
                        tr("Tabelle öffnen", "Open table")
                    };
                    txt(
                        &paint,
                        footer.left_center(),
                        Align2::LEFT_CENTER,
                        action,
                        13.,
                        BLUE,
                    );
                    if zone(ui, footer, ("reltable", i)).clicked() {
                        open = Some(i);
                    }
                }
            });
        if let Some(l) = pair {
            self.link = l;
        }
        if let Some(i) = open {
            self.tab = i;
            self.col = 0;
            self.row = None;
            self.search_data.clear();
            self.show(5);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relationship_diagram_levels_and_cardinality_are_current_after_edits() {
        let mut s = Studio::new(None);
        for (name, data) in [
            ("Orte", "Ort\nBonn\nKöln"),
            ("Preise", "Ort;ID\nBonn;1\nKöln;2\nBonn;3\nUlm;4"),
            ("Rechnungen", "ID;Betrag\n1;100\n2;80"),
        ] {
            s.book.add(import::parse(name, data).unwrap());
        }
        s.book.links = vec![
            model::Link {
                from: 1,
                key: 1,
                to: 2,
                foreign: 0,
                ..Default::default()
            },
            model::Link {
                from: 0,
                key: 0,
                to: 1,
                foreign: 0,
                ..Default::default()
            },
        ];
        s.link = s.book.links[1].clone();
        assert_eq!(model_columns(&s.book), [0, 1, 2]);
        let ctx = Context::default();
        style(&ctx);
        for (step, missing) in [(0, 1), (1, 0)] {
            if step == 1 {
                Arc::make_mut(&mut s.book.tables[0])
                    .rows
                    .push(vec!["Ulm".into()]);
            }
            let input = RawInput {
                screen_rect: Some(rect(0., 0., 1180., 740.)),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let stats = KeyStats::get(ui, &s.book, &s.link);
                    assert_eq!(stats.cardinality, "1 → n");
                    assert_eq!(stats.missing, missing);
                    s.relationships(ui, ui.max_rect());
                });
            });
            assert!(!output.shapes.is_empty());
        }
    }

    #[test]
    fn language_changes_labels_and_errors_without_changing_user_data() {
        let mut app = Studio::new(None);
        app.book
            .add(import::parse("Änderung", "Umsatz;Ort\n42,5;Köln").unwrap());
        let before = serde_json::to_string(&app.book).unwrap();
        let ctx = Context::default();
        style(&ctx);
        for en in [true, false] {
            locale::set(en, en, &ctx);
            let error = formula::calculate(&app.book.tables[0], "[Umsatz]/0").unwrap_err();
            assert!(error.contains(if en { "Data row" } else { "Datenzeile" }));
            for view in [4, 5, 6, 7, 8] {
                let input = RawInput {
                    screen_rect: Some(rect(0., 0., 1180., 740.)),
                    ..Default::default()
                };
                let output = ctx.run(input, |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        let r = ui.max_rect();
                        match view {
                            4 => app.relationships(ui, r),
                            5 => app.dataview(ui, r),
                            6 => app.computation(ui, r),
                            7 => app.structure(ui, r),
                            _ => app.query_editor(ui, r),
                        }
                    });
                });
                assert!(!output.shapes.is_empty());
            }
            assert_eq!(serde_json::to_string(&app.book).unwrap(), before);
        }
    }
}
