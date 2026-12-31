//! Generate editable M from the actual local field names, without executing the query.
use super::*;
use cross::{Expansion, JoinKind, Relate};
use etl::{Method, Transform};
#[derive(Clone, Default)]
pub(super) struct Builder {
    action: usize,
    table: usize,
    left: usize,
    right: usize,
    field: usize,
    kind: usize,
    aggregation: usize,
    summarize: usize,
    infer_headers: bool,
    fuzzy: bool,
    threshold: u8,
}
fn choice(ui: &mut Ui, label: &str, id: &str, items: &[String], index: &mut usize) {
    ui.label(label);
    *index = (*index).min(items.len().saturating_sub(1));
    combo(
        ui,
        id,
        &items.iter().map(String::as_str).collect::<Vec<_>>(),
        index,
    );
}
impl Builder {
    pub fn show(&mut self, ui: &mut Ui, book: &Book, tab: usize) -> Option<String> {
        let current = &book.tables[tab];
        let mut output = None;
        ui.collapsing(tr("Tabellen verknüpfen, anfügen oder umformen","Join, append or reshape tables"),|ui|{
            ui.small(tr("Der Assistent ersetzt den Skriptentwurf. Die Daten ändern sich erst nach Vorschau und Laden.","The builder replaces the script draft. Data changes only after preview and load."));
            ui.horizontal_wrapped(|ui|{
                for (i,s) in [tr("Verknüpfen","Join"),tr("Anfügen","Append"),tr("Entpivotieren","Unpivot"),tr("Pivotieren","Pivot")].iter().enumerate(){
                    if ui.selectable_value(&mut self.action,i,*s).changed(){self.left=0;self.field=usize::from(self.action==3);}
                }
            });
            let op=if self.action<2{
                let choices:Vec<_>=book.tables.iter().enumerate().filter(|(i,_)|*i!=tab).map(|(_,t)|t).collect();
                if choices.is_empty(){ui.label(tr("Bitte zuerst eine zweite Tabelle importieren.","Import a second table first."));return;}
                ui.horizontal_wrapped(|ui|{
                    let names=choices.iter().map(|t|t.name.clone()).collect::<Vec<_>>();
                    choice(ui,tr("Weitere Tabelle","Other table"),"etl_other",&names,&mut self.table);
                });
                let rhs=choices[self.table];
                if self.action==1{
                    ui.small(tr("Spalten werden nach Namen ausgerichtet. Fehlende Werte bleiben leer.","Columns are matched by name. Missing values are blank."));
                    Relate::Append{table:rhs.name.clone()}
                }else{
                    ui.horizontal_wrapped(|ui|{
                        choice(ui,tr("Schlüssel links","Left key"),"etl_left",&current.columns,&mut self.left);
                        choice(ui,tr("Schlüssel rechts","Right key"),"etl_right",&rhs.columns,&mut self.right);
                    });
                    ui.horizontal_wrapped(|ui|{
                        ui.label(tr("Zeilen","Rows"));
                        combo(ui,"etl_join_kind",&[tr("Alle links","All left"),tr("Nur Treffer","Matches"),tr("Alle beidseitig","Both sides"),tr("Alle rechts","All right"),tr("Links ohne Treffer","Unmatched left"),tr("Links mit Treffer","Matched left"),tr("Rechts ohne Treffer","Unmatched right"),tr("Rechts mit Treffer","Matched right")],&mut self.kind);
                        if self.kind<4{choice(ui,tr("Feld übernehmen","Expand field"),"etl_expand",&rhs.columns,&mut self.field);}
                    });
                    let expand=if self.kind<4{
                        let field=rhs.columns[self.field].clone();
                        let mut ex=Expansion{nested:current.unique("Details"),names:vec![],fields:vec![],summaries:vec![]};
                        let methods=[Method::Sum,Method::Average,Method::Count,Method::NonNull,Method::Min,Method::Max,Method::Median,Method::First,Method::Last,Method::Mode];
                        if self.kind<2 {
                            ui.horizontal_wrapped(|ui|{
                                ui.label(tr("Mehrere Treffer","Multiple matches"));
                                combo(ui,"etl_rollup",&[tr("Alle Zeilen","All rows"),tr("Summe","Sum"),tr("Mittelwert","Average"),tr("Anzahl","Count"),tr("Gefüllte","Nonblank"),"Min","Max","Median",tr("Erster Wert","First"),tr("Letzter Wert","Last"),tr("Häufigster Wert","Mode")],&mut self.summarize);
                            });
                        }
                        if self.kind<2 && self.summarize>0 {
                            let method=methods[self.summarize-1];
                            ex.summaries.push(etl::Aggregate{name:current.unique(&format!("{}.{} · {}",rhs.name,field,method.function())),method,field:Some(field)});
                            ui.small(tr("Je linker Zeile wird ein Ergebnis berechnet, auch bei mehreren Treffern.","Compute one result per left row even when several rows match."));
                        }else{
                            ex.names.push(current.unique(&format!("{}.{}",rhs.name,field)));
                            ex.fields.push(field);
                        }
                        Some(ex)
                    }else{None};
                    let kind=[JoinKind::LeftOuter,JoinKind::Inner,JoinKind::FullOuter,JoinKind::RightOuter,JoinKind::LeftAnti,JoinKind::LeftSemi,JoinKind::RightAnti,JoinKind::RightSemi][self.kind];
                    let fuzzy=if self.kind<2 && self.summarize==0 {
                        ui.checkbox(&mut self.fuzzy,tr("Ähnliche Texte zuordnen","Match similar text"));
                        if self.fuzzy{
                            if self.threshold==0 {self.threshold=80;}
                            ui.add(Slider::new(&mut self.threshold,1..=100).suffix(" %").text(tr("Mindestens","At least")));
                            ui.small(tr("Vergleicht Texte ohne Leerzeichen und Großschreibung. Nur der eindeutig beste Treffer zählt. Gleichstände bleiben leer. Vorschau prüfen.","Ignores spaces and case. Only the single best match counts. Ties stay blank. Check the preview."));
                            Some(self.threshold)
                        }else{None}
                    }else{None};
                    Relate::Join{left:vec![current.columns[self.left].clone()],table:rhs.name.clone(),right:vec![rhs.columns[self.right].clone()],kind,expand,fuzzy}
                }
            }else if self.action==2{
                ui.horizontal_wrapped(|ui|{choice(ui,tr("Spalte beibehalten","Keep column"),"etl_keep",&current.columns,&mut self.left);});
                if current.columns.len()<2{ui.label(tr("Mindestens zwei Spalten erforderlich.","At least two columns are required."));return;}
                Relate::Unpivot{fields:vec![current.columns[self.left].clone()],other:true,attribute:current.unique(tr("Merkmal","Attribute")),value:current.unique(tr("Wert","Value"))}
            }else{
                ui.horizontal_wrapped(|ui|{
                    choice(ui,tr("Überschriften","Headers"),"etl_headers",&current.columns,&mut self.left);
                    choice(ui,tr("Werte","Values"),"etl_values",&current.columns,&mut self.field);
                    combo(ui,"etl_agg",&[tr("Ohne Aggregation","No aggregation"),tr("Summe","Sum"),tr("Mittelwert","Average"),"Min","Max"],&mut self.aggregation);
                });
                if self.left==self.field{ui.label(tr("Zwei unterschiedliche Spalten auswählen.","Choose two different columns."));return;}
                let method=[None,Some(Method::Sum),Some(Method::Average),Some(Method::Min),Some(Method::Max)][self.aggregation];
                ui.checkbox(&mut self.infer_headers,tr("Überschriften beim Laden ermitteln","Detect headers on load"));
                if self.infer_headers {
                    ui.small(tr("Die ermittelten Namen werden gespeichert. Neue Werte erfordern eine erneute Vorschau.","Detected column names are saved. Preview again to accept new values."));
                    if ui.button(tr("Skript aus Auswahl erstellen","Build script from selection")).clicked(){
                        let op=m::shape::Shape::pivot(current.columns[self.left].clone(),current.columns[self.field].clone(),method);
                        output=Some(m::export(&[Step::Transform(Transform::Shape(op))]));
                    }
                    return;
                }
                let mut seen=HashSet::new();
                let headers=current.rows.iter().map(|row|&row[self.left]).filter(|name|seen.insert(*name)).take(65).collect::<Vec<_>>();
                if headers.is_empty()||headers.len()>64||headers.iter().any(|s|s.trim().is_empty()||s.len()>512){
                    ui.label(tr("Im Assistenten sind 1 bis 64 kurze, nicht leere Überschriften möglich.","The builder needs 1 to 64 short, nonempty headers."));return;
                }
                Relate::Pivot{headers:headers.into_iter().cloned().collect(),attribute:current.columns[self.left].clone(),value:current.columns[self.field].clone(),method}
            };
            if ui.button(tr("Skript aus Auswahl erstellen","Build script from selection")).clicked(){
                output=Some(m::export(&[Step::Transform(Transform::Relate(op))]));
            }
        });
        output
    }
}
