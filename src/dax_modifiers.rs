//! Relationship overrides are scoped to CALCULATE/CALCULATETABLE.
//! The table buffers remain shared and the persisted graph never changes.
use super::*;

impl Node {
    pub(super) fn relationship_filter(&self) -> bool {
        matches!(self, Self::Call(name,_) if matches!(name.as_str(),"USERELATIONSHIP"|"CROSSFILTER"))
    }
    pub(super) fn relationship_columns(&self) -> Res<(Field, Field)> {
        let Self::Call(name, a) = self else {
            return Err(invalid());
        };
        match (name.as_str(), a.as_slice()) {
            ("USERELATIONSHIP", [_, _]) => {}
            ("CROSSFILTER", [_, _, Self::Text(t)])
                if matches!(t.to_ascii_uppercase().as_str(), "NONE" | "BOTH" | "ONEWAY") => {}
            _ => return Err(invalid()),
        }
        let cols = (a[0].col()?, a[1].col()?);
        if cols.0.table == cols.1.table {
            return Err(invalid());
        }
        Ok(cols)
    }
    pub(super) fn relationship_index(&self, book: &Book) -> Res<usize> {
        let (a, b) = self.relationship_columns()?;
        let mut matches = book.links.iter().enumerate().filter(|(_, l)| {
            let from = Field::new(l.from, l.key);
            let to = Field::new(l.to, l.foreign);
            (from == a && to == b) || (from == b && to == a)
        });
        let (i, _) = matches.next().ok_or(tr(
            "Es gibt keine Beziehung zwischen diesen Spalten.",
            "There is no relationship between these columns.",
        ))?;
        if matches.next().is_some() {
            return Err(tr("Mehrdeutige Beziehung.", "Ambiguous relationship.").into());
        }
        Ok(i)
    }
    pub(super) fn relationship_model(book: &Book, filters: &[Node]) -> Res<Option<Book>> {
        if !filters.iter().any(Self::relationship_filter) {
            return Ok(None);
        }
        let mut links = book.links.clone();
        let mut activated = HashSet::new();
        let mut directions = HashSet::new();
        for f in filters.iter().filter(|n| n.relationship_filter()) {
            let index = f.relationship_index(book)?;
            let Self::Call(name, a) = f else {
                return Err(invalid());
            };
            if name == "USERELATIONSHIP" {
                let (from, to) = (links[index].from, links[index].to);
                if !activated.insert((from.min(to), from.max(to))) {
                    return Err(invalid());
                }
                for (j, link) in links.iter_mut().enumerate() {
                    if (link.from == from && link.to == to) || (link.from == to && link.to == from)
                    {
                        link.inactive = j != index;
                    }
                }
            } else {
                let Self::Text(mode) = &a[2] else {
                    return Err(invalid());
                };
                if !directions.insert(index) {
                    return Err(invalid());
                }
                if mode.eq_ignore_ascii_case("NONE") {
                    links[index].inactive = true;
                } else {
                    links[index].both = mode.eq_ignore_ascii_case("BOTH");
                }
            }
        }
        if links == book.links {
            return Ok(None);
        }
        let mut changed = book.clone();
        changed.links = links;
        changed.validate_routes()?;
        Ok(Some(changed))
    }
}

/// Apply root-level alternate date paths before finding categories, otherwise
/// a delivery month with no orders in it would never get a visual cell.
pub(in crate::model) fn visual_model(book: &Book, c: &Chart) -> Res<Option<Book>> {
    if c.options.measure.is_empty() || !book.links.iter().any(|l| l.inactive) {
        return Ok(None);
    }
    let Ok(node) = compile(book, c.table, &c.options.measure) else {
        return Ok(None);
    };
    let mut root = &node;
    while let Node::Ref(table, body) = root {
        if *table != c.table {
            return Ok(None);
        }
        root = body;
    }
    if let Node::Call(op, a) = root {
        if op == "CALCULATE"
            && a[1..]
                .iter()
                .any(|f| matches!(f,Node::Call(n,_) if n=="USERELATIONSHIP"))
        {
            return Node::relationship_model(book, &a[1..]);
        }
    }
    Ok(None)
}
