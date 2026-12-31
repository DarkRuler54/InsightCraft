//! Table operands resolve only within the current report. A nested join and
//! its immediate expansion form one atomic step, never a table-valued cell.
use super::*;
use cross::{Expansion, JoinKind, Relate};

impl Parser {
    fn relation(&mut self, op: Relate) -> Res<()> {
        self.extra(Transform::Relate(op))
    }
    pub(super) fn combine_local(&mut self, prev: &str, depth: usize) -> Res<()> {
        self.expect("{")?;
        self.pipeline(prev, depth + 1)?;
        self.expect(",")?;
        loop {
            let table = self.name()?;
            self.relation(Relate::Append { table })?;
            if !self.take(",") {
                break;
            }
        }
        self.expect("}")?;
        if self.take(",") {
            let fields = self.names()?;
            self.extra(Transform::Project {
                fields,
                nulls: true,
            })?;
        }
        self.expect(")")
    }
    pub(super) fn relational(&mut self, function: &str) -> Res<()> {
        match function {
            "Table.Join" | "Table.NestedJoin" | "Table.FuzzyNestedJoin" => {
                let left = self.names()?;
                self.expect(",")?;
                let table = self.name()?;
                self.expect(",")?;
                let right = self.names()?;
                let fuzzy = function == "Table.FuzzyNestedJoin";
                let nested = function == "Table.NestedJoin" || fuzzy;
                let expand = if nested {
                    self.expect(",")?;
                    Some(Expansion {
                        nested: self.text()?,
                        summaries: vec![],
                        fields: vec![],
                        names: vec![],
                    })
                } else {
                    None
                };
                let kind = if self.take(",") {
                    match self.name()?.as_str() {
                        "JoinKind.LeftOuter" => JoinKind::LeftOuter,
                        "JoinKind.Inner" => JoinKind::Inner,
                        "JoinKind.FullOuter" => JoinKind::FullOuter,
                        "JoinKind.RightOuter" => JoinKind::RightOuter,
                        "JoinKind.LeftAnti" if !nested => JoinKind::LeftAnti,
                        "JoinKind.LeftSemi" if !nested => JoinKind::LeftSemi,
                        "JoinKind.RightAnti" if !nested => JoinKind::RightAnti,
                        "JoinKind.RightSemi" if !nested => JoinKind::RightSemi,
                        _ => {
                            return Err(self
                                .err(tr("Unbekannte Verknüpfungsart.", "Unsupported join kind.")))
                        }
                    }
                } else if nested {
                    JoinKind::LeftOuter
                } else {
                    JoinKind::Inner
                };
                let fuzzy = if fuzzy {
                    let mut threshold = 80;
                    if self.take(",") {
                        self.expect("[")?;
                        self.expect("Threshold")?;
                        self.expect("=")?;
                        let value = self
                            .number()?
                            .parse::<f64>()
                            .map_err(|_| self.err(limit()))?
                            * 100.;
                        if !(1.0..=100.0).contains(&value) || (value - value.round()).abs() > 1e-8 {
                            return Err(self.err(tr("Schwellwert zwischen 0.01 und 1.00 mit maximal zwei Dezimalstellen wählen.","Choose a threshold from 0.01 to 1.00 with at most two decimals.")));
                        }
                        threshold = value.round() as u8;
                        if self.take(",") {
                            self.expect("NumberOfMatches")?;
                            self.expect("=")?;
                            if self.int()? != 1 {
                                return Err(self.err(tr(
                                    "Nur ein eindeutiger Treffer möglich.",
                                    "Only a single unique match is supported.",
                                )));
                            }
                        }
                        self.expect("]")?;
                    }
                    Some(threshold)
                } else {
                    None
                };
                self.relation(Relate::Join {
                    fuzzy,
                    left,
                    table,
                    right,
                    kind,
                    expand,
                })
            }
            "Table.AggregateTableColumn" => {
                let nested = self.text()?;
                self.expect(",")?;
                self.expect("{")?;
                let mut summaries = Vec::new();
                loop {
                    self.expect("{")?;
                    let field = Some(self.text()?);
                    self.expect(",")?;
                    let method = self.aggregate_method()?;
                    self.expect(",")?;
                    let name = self.text()?;
                    summaries.push(Aggregate {
                        field,
                        method,
                        name,
                    });
                    self.expect("}")?;
                    if !self.take(",") {
                        break;
                    }
                }
                self.expect("}")?;
                if let Some(Step::Transform(Transform::Relate(Relate::Join {
                    expand: Some(ex),
                    ..
                }))) = self.steps.last_mut()
                {
                    if ex.nested == nested && ex.fields.is_empty() && ex.summaries.is_empty() {
                        ex.summaries = summaries;
                        return Ok(());
                    }
                }
                Err(self.err(tr(
                    "Tabellenspalte direkt nach Table.NestedJoin zusammenfassen.",
                    "Aggregate the matching column immediately after Table.NestedJoin.",
                )))
            }
            "Table.ExpandTableColumn" => {
                let nested = self.text()?;
                self.expect(",")?;
                let fields = self.names()?;
                let names = if self.take(",") {
                    self.names()?
                } else {
                    fields.clone()
                };
                if let Some(Step::Transform(Transform::Relate(Relate::Join {
                    expand: Some(ex),
                    ..
                }))) = self.steps.last_mut()
                {
                    if ex.nested == nested
                        && ex.fields.is_empty()
                        && ex.summaries.is_empty()
                        && !fields.is_empty()
                    {
                        ex.fields = fields;
                        ex.names = names;
                        return Ok(());
                    }
                }
                Err(self.err(tr(
                    "Unmittelbar nach Table.NestedJoin dessen Tabellenspalte erweitern.",
                    "Expand the matching column immediately after Table.NestedJoin.",
                )))
            }
            "Table.Unpivot" | "Table.UnpivotOtherColumns" => {
                let fields = self.names()?;
                self.expect(",")?;
                let attribute = self.text()?;
                self.expect(",")?;
                let value = self.text()?;
                self.relation(Relate::Unpivot {
                    fields,
                    other: function.ends_with("OtherColumns"),
                    attribute,
                    value,
                })
            }
            "Table.Pivot" => {
                let dynamic = self.take("List.Distinct");
                let (headers, source_field) = if dynamic {
                    self.expect("(")?;
                    if self.steps.len() != self.block_start || self.name()? != self.base {
                        return Err(self.err(tr(
                            "Für List.Distinct die Eingabetabelle des Pivots verwenden.",
                            "Use the pivot input table in List.Distinct.",
                        )));
                    }
                    let field = self.field()?;
                    self.expect(")")?;
                    (vec![], Some(field))
                } else {
                    (self.names()?, None)
                };
                self.expect(",")?;
                let attribute = self.text()?;
                self.expect(",")?;
                let value = self.text()?;
                let method = if self.take(",") {
                    Some(match self.name()?.as_str() {
                        "List.Sum" => Method::Sum,
                        "List.Average" => Method::Average,
                        "List.Max" => Method::Max,
                        "List.Min" => Method::Min,
                        _ => {
                            return Err(self.err(tr(
                                "Pivotaggregation nicht unterstützt.",
                                "Unsupported pivot aggregation.",
                            )))
                        }
                    })
                } else {
                    None
                };
                if let Some(field) = source_field {
                    if field != attribute {
                        return Err(self.err(tr(
                            "List.Distinct muss die Attributspalte verwenden.",
                            "List.Distinct must use the attribute field.",
                        )));
                    }
                    return self.extra(Transform::Shape(shape::Shape::pivot(
                        attribute, value, method,
                    )));
                }
                self.relation(Relate::Pivot {
                    headers,
                    attribute,
                    value,
                    method,
                })
            }
            _ => Err(self.err(tr(
                "Nicht unterstützte Tabellenfunktion.",
                "Unsupported table function.",
            ))),
        }
    }
    pub(super) fn check_expansions(&self) -> Res<()> {
        if self.steps.iter().any(|s|matches!(s,Step::Transform(Transform::Relate(Relate::Join{expand:Some(ex),..})) if ex.fields.is_empty() && ex.summaries.is_empty())){
            return Err(self.err(tr("Nach Table.NestedJoin folgt Table.ExpandTableColumn oder Table.AggregateTableColumn.","Follow Table.NestedJoin with Table.ExpandTableColumn or Table.AggregateTableColumn.")));
        }
        Ok(())
    }
}
pub(super) fn render(op: &Relate, p: &str) -> String {
    match op {
        Relate::Append { table } => format!("Table.Combine({{{p}, #{}}})", quote(table)),
        Relate::Join {
            left,
            table,
            right,
            kind,
            expand,
            fuzzy,
        } => {
            let args = format!("{p}, {}, #{}, {}", names(left), quote(table), names(right));
            if let Some(ex) = expand {
                let nested = quote(&ex.nested);
                if let Some(percent) = fuzzy {
                    return format!("Table.ExpandTableColumn(Table.FuzzyNestedJoin({args}, {nested}, JoinKind.{kind:?}, [Threshold = {:.2}, NumberOfMatches = 1]), {nested}, {}, {})",f64::from(*percent)/100.,names(&ex.fields),names(&ex.names));
                }
                if !ex.summaries.is_empty() {
                    let specs = ex
                        .summaries
                        .iter()
                        .map(|a| {
                            format!(
                                "{{{}, {}, {}}}",
                                quote(a.field.as_deref().unwrap_or_default()),
                                a.method.function(),
                                quote(&a.name)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    return format!("Table.AggregateTableColumn(Table.NestedJoin({args}, {nested}, JoinKind.{kind:?}), {nested}, {{{specs}}})");
                }
                format!("Table.ExpandTableColumn(Table.NestedJoin({args}, {nested}, JoinKind.{kind:?}), {nested}, {}, {})",names(&ex.fields),names(&ex.names))
            } else {
                format!("Table.Join({args}, JoinKind.{kind:?})")
            }
        }
        Relate::Unpivot {
            fields,
            other,
            attribute,
            value,
        } => format!(
            "Table.Unpivot{}({p}, {}, {}, {})",
            if *other { "OtherColumns" } else { "" },
            names(fields),
            quote(attribute),
            quote(value)
        ),
        Relate::Pivot {
            headers,
            attribute,
            value,
            method,
        } => {
            let suffix = method
                .map(|m| format!(", {}", m.function()))
                .unwrap_or_default();
            format!(
                "Table.Pivot({p}, {}, {}, {}{suffix})",
                names(headers),
                quote(attribute),
                quote(value)
            )
        }
    }
}
