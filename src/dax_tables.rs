//! Static shape and scope checks for virtual tables. Aliases are lexical
//! variables in the consuming iterator and never get added to the model.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct Shape {
    pub(super) origin: Option<usize>,
    // None represents every physical column. Projections carry their
    // concrete grouping fields followed by the named computed columns.
    pub(super) keys: Option<Vec<Field>>,
    pub(super) names: Vec<String>,
}
pub(super) struct Symbol {
    pub(super) name: String,
    pub(super) alias: bool,
    pub(super) shape: Option<Shape>,
}

impl Node {
    pub(super) fn is_window(name: &str) -> bool {
        matches!(
            name,
            "PREVIOUSDAY"
                | "NEXTDAY"
                | "SAMEPERIODLASTYEAR"
                | "PREVIOUSMONTH"
                | "PREVIOUSQUARTER"
                | "PREVIOUSYEAR"
                | "NEXTMONTH"
                | "NEXTQUARTER"
                | "NEXTYEAR"
                | "DATESYTD"
                | "DATESMTD"
                | "DATESQTD"
                | "DATESBETWEEN"
                | "DATESINPERIOD"
                | "DATEADD"
                | "PARALLELPERIOD"
        )
    }
    pub(super) fn shape(&self) -> Option<Shape> {
        let mut names = vec![];
        let mut keys = None;
        match self {
            Self::Table(_) => {}
            Self::TableVar(_, shape) => return Some(shape.clone()),
            Self::Call(op, a) => match op.as_str() {
                name if Self::is_window(name) => keys = Some(vec![a.first()?.col().ok()?]),
                "CALENDAR" => {
                    keys = Some(Vec::new());
                    names.push("Date".to_owned());
                }
                "{}" | "GENERATESERIES" => {
                    keys = Some(Vec::new());
                    names.push("Value".to_string());
                }
                "ROW" => {
                    keys = Some(Vec::new());
                    for pair in a.as_chunks::<2>().0 {
                        let Self::Text(name) = &pair[0] else {
                            return None;
                        };
                        names.push(name.clone());
                    }
                }
                "CROSSJOIN" => {
                    keys = Some(Vec::new());
                    for child in a {
                        let shape = child.shape()?;
                        if !shape.keys.is_some_and(|k| k.is_empty()) {
                            return None;
                        }
                        names.extend(shape.names);
                        if names.len() > 32 {
                            return None;
                        }
                    }
                }
                "RELATEDTABLE" => {}
                "DISTINCT" if !matches!(a.first(), Some(Self::Column(_))) => {
                    return a.first()?.shape()
                }
                "ALL" | "ALLSELECTED" | "VALUES" | "DISTINCT" => {
                    if matches!(a.first(), Some(Self::Column(_))) {
                        keys = Some(a.iter().map(Node::col).collect::<Res<_>>().ok()?);
                    }
                }
                "UNION" | "INTERSECT" | "EXCEPT" | "TOPN" | "FILTER" | "CALCULATETABLE" => {
                    return a.get(usize::from(op == "TOPN"))?.shape();
                }
                "SELECTCOLUMNS" | "ADDCOLUMNS" | "SUMMARIZE" | "SUMMARIZECOLUMNS" => {
                    let start = self.extension_start();
                    if op == "ADDCOLUMNS" {
                        let input = a.first()?.shape()?;
                        names = input.names;
                        keys = input.keys;
                    } else {
                        let offset = usize::from(op != "SUMMARIZECOLUMNS");
                        keys = Some(
                            a.get(offset..start)?
                                .iter()
                                .map(Node::col)
                                .collect::<Res<_>>()
                                .ok()?,
                        );
                    }
                    for pair in a.get(start..)?.as_chunks::<2>().0 {
                        if let Self::Text(name) = &pair[0] {
                            names.push(name.clone());
                        }
                    }
                }
                _ => return None,
            },
            _ => return None,
        }
        Some(Shape {
            origin: self.source().ok(),
            keys,
            names,
        })
    }
    pub(super) fn extension_start(&self) -> usize {
        let Self::Call(op, a) = self else {
            return 0;
        };
        let start = usize::from(op != "SUMMARIZECOLUMNS");
        if !matches!(op.as_str(), "SUMMARIZE" | "SUMMARIZECOLUMNS") {
            return start;
        }
        start
            + a.iter()
                .skip(start)
                .take_while(|n| matches!(n, Self::Column(_)))
                .count()
    }
    pub(super) fn check_filters(filters: &[Self], depth: usize) -> Res<()> {
        if depth > 40 {
            return Err(complex());
        }
        for f in filters {
            match f {
                Self::Call(_, _) if f.relationship_filter() => {
                    f.relationship_columns()?;
                }
                Self::Call(name, a) if name == "TREATAS" => {
                    if !(2..=33).contains(&a.len())
                        || !Self::field_list(&a[1..])
                        || a[1].col().is_err()
                    {
                        return Err(invalid());
                    }
                    a[0].table_check(depth + 1)?;
                    let shape = a[0].shape().ok_or_else(invalid)?;
                    if let Some(keys) = shape.keys {
                        if keys.len() + shape.names.len() != a.len() - 1 {
                            return Err(invalid());
                        }
                    }
                }
                Self::Call(name, a) if name == "ALLEXCEPT" => {
                    let Some(Self::Table(owner)) = a.first() else {
                        return Err(invalid());
                    };
                    if a.len() < 2
                        || a.len() > 33
                        || !a[1..]
                            .iter()
                            .all(|n| matches!(n,Self::Column(f) if f.table==*owner))
                    {
                        return Err(invalid());
                    }
                }
                Self::Call(name, a)
                    if name == "FILTER"
                        || name == "ALLSELECTED"
                        || name == "ALL"
                        || name == "REMOVEFILTERS" =>
                {
                    if name == "FILTER" {
                        f.table_check(depth + 1)?;
                    } else if !a.is_empty() && !Self::field_list(a) {
                        return Err(invalid());
                    }
                }
                Self::Call(name, a)
                    if name == "KEEPFILTERS"
                        && a.len() == 1
                        && (a[0].shape().is_some()
                            || matches!(&a[0],Self::Call(op,_) if op=="TREATAS")) =>
                {
                    if a[0].shape().is_some() {
                        a[0].table_check(depth + 1)?;
                    } else {
                        Self::check_filters(a, depth + 1)?;
                    }
                }
                _ if f.shape().is_some() => f.table_check(depth + 1)?,
                _ => f.check(true, depth + 1)?,
            }
        }

        Ok(())
    }
    fn field_list(a: &[Self]) -> bool {
        match a {
            [Self::Table(_)] => true,
            [Self::Column(first), rest @ ..] => {
                rest.len() < 32
                    && rest
                        .iter()
                        .all(|n| matches!(n,Self::Column(f) if f.table==first.table))
            }
            _ => false,
        }
    }
    pub(super) fn check_order(clauses: &[Node], depth: usize) -> Res<()> {
        for pair in clauses.chunks(2) {
            pair[0].check(true, depth + 1)?;
            if let Some(order) = pair.get(1) {
                if !matches!(order,Self::Text(t) if matches!(t.to_ascii_uppercase().as_str(),"ASC"|"DESC"))
                    && !matches!(order, Self::Num(0. | 1.))
                {
                    return Err(invalid());
                }
            }
        }
        Ok(())
    }
    pub(super) fn table_check(&self, depth: usize) -> Res<()> {
        if depth > 40 {
            return Err(complex());
        }
        let Self::Call(op, a) = self else {
            return if matches!(self, Self::Table(_) | Self::TableVar(_, _)) {
                Ok(())
            } else {
                Err(tr("Tabellenausdruck erwartet.", "Expected a table expression.").into())
            };
        };
        match op.as_str() {
            "{}" if (1..=128).contains(&a.len()) => {
                for value in a {
                    value.check(false, depth + 1)?;
                }
            }
            name if Self::is_window(name) => {
                a.first().ok_or_else(invalid)?.col()?;
                match name {
                    "DATESBETWEEN" if a.len() == 3 => {
                        a[1].check(false, depth + 1)?;
                        a[2].check(false, depth + 1)?;
                    }
                    "DATESINPERIOD" if a.len() == 4 => {
                        a[1].check(false, depth + 1)?;
                        a[2].check(false, depth + 1)?;
                        if !matches!(&a[3],Self::Text(t) if matches!(t.to_ascii_uppercase().as_str(),"DAY"|"MONTH"|"QUARTER"|"YEAR"))
                        {
                            return Err(invalid());
                        }
                    }
                    "DATEADD" | "PARALLELPERIOD" if a.len() == 3 => {
                        a[1].check(false, depth + 1)?;
                        if !matches!(&a[2],Self::Text(s) if matches!(s.to_ascii_uppercase().as_str(),"MONTH"|"YEAR"|"QUARTER") || (name=="DATEADD" && s.eq_ignore_ascii_case("DAY")))
                        {
                            return Err(invalid());
                        }
                    }
                    "DATESBETWEEN" | "DATESINPERIOD" | "DATEADD" | "PARALLELPERIOD" => {
                        return Err(invalid())
                    }
                    "DATESYTD" if a.len() == 2 => {
                        a[1].year_end()?;
                    }
                    _ if a.len() == 1 => {}
                    _ => return Err(invalid()),
                }
            }
            "CALENDAR" if a.len() == 2 => {
                a[0].check(false, depth + 1)?;
                a[1].check(false, depth + 1)?;
            }
            "GENERATESERIES" if (2..=3).contains(&a.len()) => {
                for value in a {
                    value.check(false, depth + 1)?;
                }
            }
            "ROW" | "CROSSJOIN" if (2..=64).contains(&a.len()) => {
                let shape = self.shape().ok_or_else(invalid)?;
                let mut unique = HashSet::new();
                for name in &shape.names {
                    if name.trim().is_empty()
                        || name.len() > 128
                        || name.chars().any(char::is_control)
                        || !unique.insert(name.trim().to_lowercase())
                    {
                        return Err(invalid());
                    }
                }
                if op == "ROW" {
                    if !a.len().is_multiple_of(2) {
                        return Err(invalid());
                    }
                    for pair in a.as_chunks::<2>().0 {
                        pair[1].check(false, depth + 1)?;
                    }
                } else {
                    for child in a {
                        child.table_check(depth + 1)?;
                    }
                }
            }
            "RELATEDTABLE" if matches!(a.as_slice(), [Self::Table(_)]) => {}
            "VALUES" | "DISTINCT" if matches!(a.as_slice(), [Self::Column(_)]) => {}
            "DISTINCT" if a.len() == 1 => a[0].table_check(depth + 1)?,
            "UNION" | "EXCEPT" | "INTERSECT"
                if a.len() == 2 || (op == "UNION" && (3..=32).contains(&a.len())) =>
            {
                let left = self.shape().ok_or_else(invalid)?;
                for child in a {
                    child.table_check(depth + 1)?;
                    let right = child.shape().ok_or_else(invalid)?;
                    if op == "UNION"
                        && (left.keys != right.keys || left.names.len() != right.names.len())
                    {
                        return Err(tr("UNION benötigt identische Gruppenspalten. Für unterschiedliche Felder SELECTCOLUMNS verwenden.","UNION requires matching group columns. Use SELECTCOLUMNS for different fields.").into());
                    }
                    if let (Some(x), Some(y)) = (&left.keys, &right.keys) {
                        if x.len() + left.names.len() != y.len() + right.names.len() {
                            return Err(invalid());
                        }
                    }
                }
            }
            "ALL" | "ALLSELECTED" if Self::field_list(a) => {}
            "FILTER" if a.len() == 2 => {
                a[0].table_check(depth + 1)?;
                a[1].check(true, depth + 1)?;
            }
            "CALCULATETABLE" if !a.is_empty() => {
                a[0].table_check(depth + 1)?;
                Self::check_filters(&a[1..], depth + 1)?;
            }
            "TOPN" if a.len() >= 3 && a.len() <= 18 => {
                a[0].check(false, depth + 1)?;
                a[1].table_check(depth + 1)?;
                Self::check_order(&a[2..], depth)?;
            }
            "ADDCOLUMNS" | "SELECTCOLUMNS" | "SUMMARIZE" | "SUMMARIZECOLUMNS" if !a.is_empty() => {
                let first = usize::from(op != "SUMMARIZECOLUMNS");
                if first != 0 {
                    a[0].table_check(depth + 1)?;
                }
                let end = self.extension_start();
                let grouped = matches!(op.as_str(), "SUMMARIZE" | "SUMMARIZECOLUMNS");
                if (grouped && first == end)
                    || (!grouped && a.len() < 3)
                    || !(a.len() - end).is_multiple_of(2)
                {
                    return Err(invalid());
                }
                if end - first > 32 {
                    return Err(complex());
                }
                let shape = self.shape().ok_or_else(invalid)?;
                let mut unique = HashSet::new();
                if shape.names.len() > 32 {
                    return Err(complex());
                }
                for name in &shape.names {
                    if name.trim().is_empty()
                        || name.len() > 128
                        || name.chars().any(char::is_control)
                        || !unique.insert(name.trim().to_lowercase())
                    {
                        return Err(tr(
                            "Virtuelle Spalten brauchen eindeutige Namen bis 128 Byte.",
                            "Virtual columns need unique names up to 128 bytes.",
                        )
                        .into());
                    }
                }
                for ext in a[end..].as_chunks::<2>().0 {
                    if !matches!(ext[0], Self::Text(_)) {
                        return Err(invalid());
                    }
                    ext[1].check(!grouped, depth + 1)?;
                }
            }
            _ => {
                return Err(format!(
                    "{} · {op}",
                    tr("Ungültiger Tabellenausdruck", "Invalid table expression")
                ))
            }
        }
        Ok(())
    }
}
