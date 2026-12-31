//! Explicit local scalar functions. Failed conversions either stop the query,
//! use an authored fallback, or are handled by the adjacent error operation.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
enum Literal {
    Blank,
    Text(String),
    Number(String),
    Logical(bool),
}
impl Literal {
    fn render(&self) -> String {
        match self {
            Self::Blank => "null".into(),
            Self::Text(v) => quote(v),
            Self::Number(v) => v.clone(),
            Self::Logical(v) => v.to_string(),
        }
    }
    fn cell(&self) -> String {
        match self {
            Self::Blank => String::new(),
            Self::Text(v) => v.clone(),
            Self::Number(v) => v.replace('.', ","),
            Self::Logical(v) => v.to_string(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Scalar {
    source: String,
    destination: Option<String>,
    function: String,
    argument: Option<String>,
    fallback: Option<Literal>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Batch {
    fields: Vec<(String, ColumnType)>,
    culture: Option<String>,
    handling: Errors,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
enum Errors {
    Stop,
    Drop(Vec<String>),
    Replace(Vec<(String, Literal)>),
}

fn culture(s: Option<&str>) -> Res<()> {
    if matches!(s, None | Some("de-DE" | "en-US" | "en-GB")) {
        Ok(())
    } else {
        Err(tr(
            "Unterstützte Kulturen sind de-DE, en-US und en-GB.",
            "Supported cultures are de-DE, en-US and en-GB.",
        )
        .into())
    }
}
fn localized_number(s: &str, locale: Option<&str>) -> Option<String> {
    if locale.is_none() {
        return number(s).map(etl::decimal);
    }
    let (radix, separator) = if locale == Some("de-DE") {
        (',', '.')
    } else {
        ('.', ',')
    };
    let text = s.trim();
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let integer = unsigned.split([radix, 'E', 'e']).next()?;
    if integer.contains(separator) {
        let mut groups = integer.split(separator);
        let first = groups.next()?;
        if first.is_empty()
            || first.len() > 3
            || groups.any(|part| part.len() != 3 || !part.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
    }
    if unsigned[integer.len()..].contains(separator) {
        return None;
    }
    let v = text
        .replace(separator, "")
        .replace(radix, ".")
        .parse::<f64>()
        .ok()?;
    v.is_finite().then(|| etl::decimal(v))
}
fn parse_date(s: &str, locale: Option<&str>) -> Option<String> {
    let s = s.trim();
    if s.contains('/') && locale.is_some() {
        let (first, rest) = s.split_once('/')?;
        let (last, year) = rest.split_once('/')?;
        let (month, day) = if locale == Some("en-US") {
            (first, last)
        } else {
            (last, first)
        };
        return date_label(&format!("{year}-{month}-{day}"), 4);
    }
    date_label(s, 4)
}
fn days(y: i32, m: i32) -> i32 {
    match m {
        2 => {
            if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
fn year_start(y: i32) -> i32 {
    let z = y - 1;
    365 * z + z / 4 - z / 100 + z / 400
}
const WEEKDAYS: [&str; 7] = [
    "Day.Sunday",
    "Day.Monday",
    "Day.Tuesday",
    "Day.Wednesday",
    "Day.Thursday",
    "Day.Friday",
    "Day.Saturday",
];
fn week_start(arg: Option<&str>) -> Option<i32> {
    let value = arg.unwrap_or("Day.Sunday");
    WEEKDAYS
        .iter()
        .position(|&s| s == value)
        .map(|d| d as i32)
        .or_else(|| value.parse().ok().filter(|v| (0..=6).contains(v)))
}
fn week_function(f: &str) -> bool {
    matches!(f, "Date.StartOfWeek" | "Date.EndOfWeek" | "Date.DayOfWeek")
}
fn date_math(s: &str, function: &str, argument: Option<&str>) -> Option<String> {
    let iso = date_label(s, 4)?;
    let mut y = iso.get(..4)?.parse::<i32>().ok()?;
    let mut m = iso.get(5..7)?.parse::<i32>().ok()?;
    let mut d = iso.get(8..)?.parse::<i32>().ok()?;
    match function {
        "Date.DaysInMonth" => return Some(days(y, m).to_string()),
        "Date.DayOfYear" => {
            return Some(((1..m).map(|month| days(y, month)).sum::<i32>() + d).to_string())
        }
        "Date.IsLeapYear" => return Some((days(y, 2) == 29).to_string()),
        "Date.StartOfMonth" => d = 1,
        "Date.EndOfMonth" => d = days(y, m),
        "Date.StartOfQuarter" => {
            m = ((m - 1) / 3) * 3 + 1;
            d = 1;
        }
        "Date.EndOfQuarter" => {
            m = ((m - 1) / 3) * 3 + 3;
            d = days(y, m);
        }
        "Date.StartOfYear" => {
            m = 1;
            d = 1;
        }
        "Date.EndOfYear" => {
            m = 12;
            d = 31;
        }
        "Date.AddMonths" | "Date.AddYears" | "Date.AddQuarters" => {
            let shift = argument?.parse::<i32>().ok()?.checked_mul(match function {
                "Date.AddYears" => 12,
                "Date.AddQuarters" => 3,
                _ => 1,
            })?;
            let a = (12 * y + m - 1).checked_add(shift)?;
            if !(12..120000).contains(&a) {
                return None;
            }
            y = a / 12;
            m = 1 + a % 12;
            d = d.min(days(y, m));
        }
        "Date.AddDays" | "Date.AddWeeks" | "Date.DayOfWeek" | "Date.StartOfWeek"
        | "Date.EndOfWeek" => {
            let start = year_start(y) + (1..m).map(|month| days(y, month)).sum::<i32>() + d - 1;
            let offset = if week_function(function) {
                // Gregorian day 0 (0001-01-01) is a Monday.
                let dow = (start + 1 - week_start(argument)?).rem_euclid(7);
                match function {
                    "Date.DayOfWeek" => return Some(dow.to_string()),
                    "Date.StartOfWeek" => -dow,
                    _ => 6 - dow,
                }
            } else {
                argument?
                    .parse::<i32>()
                    .ok()?
                    .checked_mul(if function == "Date.AddWeeks" { 7 } else { 1 })?
            };
            let target = start.checked_add(offset)?;
            if !(0..year_start(10000)).contains(&target) {
                return None;
            }
            let (mut lo, mut hi) = (1, 10000);
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                if year_start(mid) <= target {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            y = lo;
            m = 1;
            d = target - year_start(lo) + 1;
            while d > days(y, m) {
                d -= days(y, m);
                m += 1;
            }
        }
        _ => return None,
    }
    Some(format!("{y:04}-{m:02}-{d:02}"))
}
fn cast(s: &str, target: &ColumnType, locale: Option<&str>) -> Option<String> {
    if s.is_empty() {
        return Some(String::new());
    }
    match target {
        ColumnType::Number => localized_number(s, locale),
        ColumnType::Text => Some(s.into()),
        ColumnType::Integer => s
            .trim()
            .parse::<i64>()
            .ok()
            .or_else(|| {
                let l = locale?;
                let text = s.trim();
                let separator = if l == "de-DE" { '.' } else { ',' };
                localized_number(text, locale)?;
                text.replace(separator, "").parse::<i64>().ok()
            })
            .map(|i| i.to_string()),
        ColumnType::Date => parse_date(s, locale),
        ColumnType::Logical => s
            .trim()
            .to_ascii_lowercase()
            .parse::<bool>()
            .ok()
            .map(|b| b.to_string()),
    }
}
fn type_code(kind: &ColumnType) -> &'static str {
    match kind {
        ColumnType::Text => "type text",
        ColumnType::Number => "type number",
        ColumnType::Integer => "Int64.Type",
        ColumnType::Date => "type date",
        ColumnType::Logical => "type logical",
    }
}
fn error(field: &str, i: usize) -> String {
    format!(
        "{field} · {} {} · {}",
        tr("Zeile", "Row"),
        i + 1,
        tr(
            "Wert kann nicht umgewandelt werden.",
            "Could not convert the value."
        )
    )
}

impl Scalar {
    fn result_type(&self) -> Res<ColumnType> {
        let arg = self.argument.as_deref();
        let kind = match self.function.as_str() {
            "Number.FromText" | "Number.From" => {
                culture(arg)?;
                ColumnType::Number
            }
            "Int64.From" => {
                culture(arg)?;
                ColumnType::Integer
            }
            "Date.FromText" | "Date.From" => {
                culture(arg)?;
                ColumnType::Date
            }
            "Logical.FromText" if arg.is_none() => ColumnType::Logical,
            "Text.BeforeDelimiter" | "Text.AfterDelimiter"
                if arg.is_some_and(|s| !s.is_empty()) =>
            {
                ColumnType::Text
            }
            "Text.Length" if arg.is_none() => ColumnType::Integer,
            "Text.Clean" | "Text.Proper" | "Text.Reverse" if arg.is_none() => ColumnType::Text,
            "Date.DaysInMonth" | "Date.DayOfYear" if arg.is_none() => ColumnType::Integer,
            "Date.IsLeapYear" if arg.is_none() => ColumnType::Logical,
            f if week_function(f) && week_start(arg).is_some() => {
                if f == "Date.DayOfWeek" {
                    ColumnType::Integer
                } else {
                    ColumnType::Date
                }
            }
            "Date.StartOfMonth"
            | "Date.EndOfMonth"
            | "Date.StartOfQuarter"
            | "Date.EndOfQuarter"
            | "Date.StartOfYear"
            | "Date.EndOfYear"
                if arg.is_none() =>
            {
                ColumnType::Date
            }
            "Date.AddDays" | "Date.AddMonths" | "Date.AddYears" | "Date.AddQuarters"
            | "Date.AddWeeks"
                if arg.is_some_and(|s| s.parse::<i32>().is_ok()) =>
            {
                ColumnType::Date
            }
            _ => {
                return Err(format!(
                    "{} · {}",
                    self.function,
                    tr(
                        "Funktion oder Argumente nicht unterstützt.",
                        "Unsupported function or arguments."
                    )
                ))
            }
        };
        Ok(kind)
    }
    fn value(&self, s: &str, target: &ColumnType) -> Option<String> {
        if s.is_empty() {
            return Some(String::new());
        }
        let arg = self.argument.as_deref();
        match self.function.as_str() {
            "Text.Length" => Some(s.chars().count().to_string()),
            "Text.Clean" => Some(s.chars().filter(|c| !c.is_control()).collect()),
            "Text.Reverse" => Some(s.chars().rev().collect()),
            "Text.Proper" => {
                let mut out = String::new();
                let mut start = true;
                for c in s.chars() {
                    if start {
                        out.extend(c.to_uppercase())
                    } else {
                        out.extend(c.to_lowercase())
                    }
                    start = !c.is_alphanumeric();
                }
                Some(out)
            }
            "Text.BeforeDelimiter" => Some(s.split_once(arg?).map_or(s, |x| x.0).into()),
            "Text.AfterDelimiter" => Some(s.split_once(arg?).map_or("", |x| x.1).into()),
            f if f.starts_with("Date.") && !f.starts_with("Date.From") => date_math(s, f, arg),
            _ => cast(s, target, arg),
        }
    }
    pub(in super::super) fn title(&self) -> String {
        format!(
            "{} · {}",
            self.destination.as_ref().unwrap_or(&self.source),
            self.function
        )
    }
    pub(in super::super) fn apply(&self, t: &mut Table, formulas: &Formulas) -> Res<()> {
        let col = index(t, &self.source)?;
        let target = self.result_type()?;
        let append = self.destination.is_some();
        if let Some(name) = &self.destination {
            validate_new_column(t, name)?;
            t.columns.push(name.clone());
            etl::width(&t.columns, t.rows.len())?;
        } else {
            etl::writable(formulas, &self.source)?;
        }
        let mut bytes = t.rows.iter().flatten().map(String::len).sum::<usize>();
        for (i, row) in t.rows.iter_mut().enumerate() {
            let v = self
                .value(&row[col], &target)
                .or_else(|| self.fallback.as_ref().map(Literal::cell))
                .ok_or_else(|| error(&self.source, i))?;
            if !append {
                bytes -= row[col].len();
            }
            bytes = bytes.saturating_add(v.len());
            if bytes > MAX_EXTRA {
                return Err(limit().into());
            }
            if append {
                row.push(v)
            } else {
                row[col] = v;
            }
        }
        if !append {
            recompute(t, formulas)?;
        }
        Ok(())
    }
    pub(super) fn render(&self, p: &str) -> String {
        let first = if self.destination.is_some() {
            field_ref(&self.source)
        } else {
            "_".into()
        };
        let arg = self
            .argument
            .as_ref()
            .map(|v| {
                format!(
                    ", {}",
                    if self.function.starts_with("Date.Add") || week_function(&self.function) {
                        v.clone()
                    } else {
                        quote(v)
                    }
                )
            })
            .unwrap_or_default();
        let mut expr = format!("{}({first}{arg})", self.function);
        if let Some(value) = &self.fallback {
            expr = format!("try {expr} otherwise {}", value.render());
        }
        let kind = type_code(&self.result_type().unwrap_or(ColumnType::Text));
        if let Some(name) = &self.destination {
            format!("Table.AddColumn({p}, {}, each {expr}, {kind})", quote(name))
        } else {
            format!(
                "Table.TransformColumns({p}, {{{{{}, each {expr}, {kind}}}}})",
                quote(&self.source)
            )
        }
    }
}

impl Batch {
    pub(in super::super) fn title(&self) -> String {
        format!(
            "{} · {}",
            tr("Datentypen", "Column types"),
            self.fields
                .iter()
                .map(|(f, _)| f.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
    pub(in super::super) fn apply(&self, t: &mut Table, formulas: &Formulas) -> Res<()> {
        culture(self.culture.as_deref())?;
        let names = self
            .fields
            .iter()
            .map(|(n, _)| n.clone())
            .collect::<Vec<_>>();
        let ids = etl::indices(t, &names)?;
        if ids.is_empty() {
            return Err(limit().into());
        }
        for field in &names {
            etl::writable(formulas, field)?;
        }
        let mut replacements = std::collections::HashMap::new();
        let mut drop = HashSet::new();
        match &self.handling {
            Errors::Stop => (),
            Errors::Drop(fields) => {
                for field in fields {
                    if !names.contains(field) || !drop.insert(field) {
                        return Err(error(field, 0));
                    }
                }
            }
            Errors::Replace(items) => {
                for (field, value) in items {
                    if !names.contains(field) || replacements.insert(field, value.cell()).is_some()
                    {
                        return Err(error(field, 0));
                    }
                }
            }
        }
        let mut bytes = t.rows.iter().flatten().map(String::len).sum::<usize>();
        let mut keep = Vec::with_capacity(t.rows.len());
        for (i, row) in t.rows.iter_mut().enumerate() {
            let mut retain = true;
            for (&j, (name, kind)) in ids.iter().zip(&self.fields) {
                let value = if let Some(v) = cast(&row[j], kind, self.culture.as_deref()) {
                    v
                } else if let Some(v) = replacements.get(name) {
                    v.clone()
                } else if matches!(self.handling, Errors::Drop(_))
                    && (drop.is_empty() || drop.contains(name))
                {
                    retain = false;
                    break;
                } else {
                    return Err(error(name, i));
                };
                bytes = bytes
                    .saturating_sub(row[j].len())
                    .saturating_add(value.len());
                if bytes > MAX_EXTRA {
                    return Err(limit().into());
                }
                row[j] = value;
            }
            keep.push(retain);
        }
        let mut iter = keep.into_iter();
        t.rows.retain(|_| iter.next() == Some(true));
        recompute(t, formulas)
    }
    pub(super) fn render(&self, p: &str) -> String {
        let list = self
            .fields
            .iter()
            .map(|(f, k)| format!("{{{}, {}}}", quote(f), type_code(k)))
            .collect::<Vec<_>>()
            .join(", ");
        let arg = self
            .culture
            .as_ref()
            .map(|s| format!(", {}", quote(s)))
            .unwrap_or_default();
        let expr = format!("Table.TransformColumnTypes({p}, {{{list}}}{arg})");
        match &self.handling {
            Errors::Stop => expr,
            Errors::Drop(fields) if fields.is_empty() => {
                format!("Table.RemoveRowsWithErrors({expr})")
            }
            Errors::Drop(fields) => {
                format!("Table.RemoveRowsWithErrors({expr}, {})", names(fields))
            }
            Errors::Replace(items) => {
                let values = items
                    .iter()
                    .map(|(n, v)| format!("{{{}, {}}}", quote(n), v.render()))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("Table.ReplaceErrorValues({expr}, {{{values}}})")
            }
        }
    }
}

impl Parser {
    fn replacement(&mut self) -> Res<Literal> {
        if self.take("null") {
            Ok(Literal::Blank)
        } else if self.take("true") {
            Ok(Literal::Logical(true))
        } else if self.take("false") {
            Ok(Literal::Logical(false))
        } else if self.kind() == Some(TokenKind::Text) {
            self.text().map(Literal::Text)
        } else {
            self.number().map(Literal::Number)
        }
    }
    pub(super) fn conversion(&mut self) -> Res<()> {
        self.expect("{")?;
        let multiple = self.peek() == "{";
        let mut fields = Vec::new();
        loop {
            if multiple {
                self.expect("{")?;
            }
            let n = self.text()?;
            self.expect(",")?;
            fields.push((n, self.data_type()?));
            self.expect("}")?;
            if !multiple || !self.take(",") {
                break;
            }
        }
        if multiple {
            self.expect("}")?;
        }
        let locale = if self.take(",") {
            Some(self.text()?)
        } else {
            None
        };
        culture(locale.as_deref())?;
        self.extra(Transform::Convert(Batch {
            fields,
            culture: locale,
            handling: Errors::Stop,
        }))
    }
    pub(super) fn handle_errors(&mut self, f: &str) -> Res<()> {
        let mode = if f == "Table.RemoveRowsWithErrors" {
            Errors::Drop(if self.take(",") {
                self.names()?
            } else {
                vec![]
            })
        } else {
            self.expect(",")?;
            self.expect("{")?;
            let mut list = Vec::new();
            loop {
                self.expect("{")?;
                let n = self.text()?;
                self.expect(",")?;
                let value = self.replacement()?;
                self.expect("}")?;
                list.push((n, value));
                if !self.take(",") {
                    break;
                }
            }
            self.expect("}")?;
            Errors::Replace(list)
        };
        if let Some(Step::Transform(Transform::Convert(batch))) = self.steps.last_mut() {
            if matches!(batch.handling, Errors::Stop) {
                batch.handling = mode;
                return Ok(());
            }
        }
        Err(self.err(tr(
            "Fehlerbehandlung direkt nach Table.TransformColumnTypes einsetzen.",
            "Handle errors immediately after Table.TransformColumnTypes.",
        )))
    }
    pub(super) fn scalar_start(&self) -> bool {
        let s = self.peek();
        matches!(
            s,
            "try"
                | "Number.FromText"
                | "Number.From"
                | "Int64.From"
                | "Date.From"
                | "Date.FromText"
                | "Date.DayOfYear"
                | "Date.DaysInMonth"
                | "Date.IsLeapYear"
                | "Date.DayOfWeek"
                | "Logical.FromText"
                | "Text.Length"
                | "Text.Proper"
                | "Text.Reverse"
                | "Text.Clean"
                | "Text.BeforeDelimiter"
                | "Text.AfterDelimiter"
        ) || s.starts_with("Date.Add")
            || s.starts_with("Date.StartOf")
            || s.starts_with("Date.EndOf")
    }
    pub(super) fn scalar(
        &mut self,
        source: Option<String>,
        destination: Option<String>,
        each: bool,
    ) -> Res<ColumnType> {
        let guarded = each && self.take("try");
        let function = self.name()?;
        let mut argument = None;
        let field = if each {
            self.expect("(")?;
            let field = if let Some(source) = source {
                self.expect("_")?;
                source
            } else {
                self.field()?
            };
            if self.take(",") {
                argument = Some(if function.starts_with("Date.Add") {
                    self.int()?.to_string()
                } else if week_function(&function) {
                    if self.kind() == Some(TokenKind::Number) {
                        self.int()?.to_string()
                    } else {
                        self.name()?
                    }
                } else {
                    self.text()?
                });
            }
            self.expect(")")?;
            field
        } else {
            source.ok_or_else(|| self.err(limit()))?
        };
        let fallback = if guarded {
            self.expect("otherwise")?;
            Some(self.replacement()?)
        } else {
            None
        };
        let job = Scalar {
            source: field,
            destination,
            function,
            argument,
            fallback,
        };
        let output = job.result_type()?;
        self.extra(Transform::Scalar(job))?;
        Ok(output)
    }
}

/// A numeric replacement compares values, while a text replacement preserves
/// exact spelling, including leading zeroes in business identifiers.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Replacement {
    field: String,
    from: Literal,
    to: Literal,
}
impl Replacement {
    pub(in super::super) fn title(&self) -> String {
        format!(
            "{} · {}",
            self.field,
            tr("Werte ersetzen", "Replace values")
        )
    }
    pub(in super::super) fn apply(&self, t: &mut Table, formulas: &Formulas) -> Res<()> {
        let col = index(t, &self.field)?;
        writable(formulas, &self.field)?;
        for v in [&self.from, &self.to] {
            if let Literal::Number(raw) = v {
                if raw.len() > 256 || !raw.parse::<f64>().is_ok_and(f64::is_finite) {
                    return Err(limit().into());
                }
            }
        }
        let matches = |value: &str| match &self.from {
            Literal::Blank => value.is_empty(),
            Literal::Logical(b) => value.eq_ignore_ascii_case(if *b { "true" } else { "false" }),
            Literal::Text(text) => value == text,
            Literal::Number(n) => ordered_number(value)
                .zip(ordered_number(n))
                .is_some_and(|(x, y)| x == y),
        };
        let replacement = self.to.cell();
        let mut bytes = t.rows.iter().flatten().map(String::len).sum::<usize>();
        for row in &mut t.rows {
            if matches(&row[col]) {
                bytes = (bytes - row[col].len()).saturating_add(replacement.len());
                if bytes > MAX_EXTRA {
                    return Err(limit().into());
                }
                row[col].clone_from(&replacement);
            }
        }
        recompute(t, formulas)
    }
    pub(super) fn render(&self, p: &str) -> String {
        format!(
            "Table.ReplaceValue({p}, {}, {}, Replacer.ReplaceValue, {{{}}})",
            self.from.render(),
            self.to.render(),
            quote(&self.field)
        )
    }
}
impl Parser {
    pub(super) fn replace_value(&mut self) -> Res<()> {
        let from = self.replacement()?;
        self.expect(",")?;
        let to = self.replacement()?;
        self.expect(",")?;
        let exact = self.take("Replacer.ReplaceValue");
        if !exact {
            self.expect("Replacer.ReplaceText")?;
        }
        self.expect(",")?;
        let fields = self.names()?;
        if fields.is_empty() || fields.iter().collect::<HashSet<_>>().len() != fields.len() {
            return Err(self.err(tr(
                "Eindeutige Zielspalten angeben.",
                "Specify unique output columns.",
            )));
        }
        for field in fields {
            match (&from, &to) {
                (Literal::Text(a), Literal::Text(b)) if exact => {
                    self.extra(Transform::ReplaceExact {
                        field,
                        from: a.clone(),
                        to: b.clone(),
                    })?
                }
                (Literal::Text(a), Literal::Text(b)) => self.emit(Step::Replace {
                    field,
                    from: a.clone(),
                    to: b.clone(),
                })?,
                _ if exact => self.extra(Transform::ReplaceLiteral(Replacement {
                    field,
                    from: from.clone(),
                    to: to.clone(),
                }))?,
                _ => {
                    return Err(self.err(tr(
                        "Replacer.ReplaceText braucht Textwerte.",
                        "Replacer.ReplaceText requires text values.",
                    )))
                }
            }
        }
        Ok(())
    }
}
