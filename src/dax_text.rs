//! Text operations are intermediate expressions. Final metrics remain numeric.
//! Character indexes are 1-based Unicode scalar positions.
use super::*;

const TEXT_LIMIT: usize = 1 << 20;
fn checked_size(n: usize) -> Res<()> {
    if n > TEXT_LIMIT {
        Err(complex())
    } else {
        Ok(())
    }
}
fn character_index(value: &Value<'_>) -> Res<usize> {
    let n = value.numeric().ok_or_else(invalid)?;
    if n.fract() != 0. || !(0. ..=i32::MAX as f64).contains(&n) {
        return Err(invalid());
    }
    Ok(n as usize)
}
fn at(text: &str, offset: usize) -> usize {
    text.char_indices()
        .nth(offset)
        .map_or(text.len(), |(i, _)| i)
}
impl Value<'_> {
    fn display_text(&self) -> Res<String> {
        match self {
            Self::Number(n) => Ok(n.to_string()),
            Self::Day(Date(y, m, d)) => Ok(format!("{y:04}-{m:02}-{d:02}")),
            Self::Blank => Ok(String::new()),
            Self::Data(..) => Err(invalid()),
            _ => Ok(self.text().unwrap_or_default().into()),
        }
    }
}

impl Program<'_> {
    // Search simultaneously from every character. The state stores the
    // earliest start reaching each pattern position. No regex backtracking.
    fn search_pattern(&self, text: &str, pattern: &str) -> Res<Option<usize>> {
        #[derive(Clone, Copy)]
        enum Part {
            Star,
            Single,
            Literal(char),
        }
        if text.is_ascii() && pattern.is_ascii() && !pattern.contains(['*', '?', '~']) {
            return Ok(text
                .to_ascii_lowercase()
                .find(&pattern.to_ascii_lowercase()));
        }
        let mut parts = Vec::new();
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            parts.push(match c {
                '~' if matches!(chars.peek(), Some('?' | '*' | '~')) => {
                    Part::Literal(chars.next().ok_or_else(invalid)?)
                }
                '?' => Part::Single,
                '*' => Part::Star,
                _ => Part::Literal(c),
            });
        }
        let len = parts.len();
        if len == 0 {
            return Ok(Some(0));
        }
        self.charge((len + 1).saturating_mul(text.chars().count() + 1))?;
        let mut state = vec![usize::MAX; len + 1];
        state[0] = 0;
        for (i, p) in parts.iter().enumerate() {
            if matches!(p, Part::Star) {
                state[i + 1] = state[i];
            }
        }
        let mut best = state[len];
        for (j, c) in text.chars().enumerate() {
            let mut old = state[0];
            state[0] = j + 1;
            for (i, p) in parts.iter().enumerate() {
                let next = match p {
                    Part::Star => state[i + 1].min(state[i]),
                    Part::Single => old,
                    Part::Literal(want) if c.to_lowercase().eq(want.to_lowercase()) => old,
                    _ => usize::MAX,
                };
                old = state[i + 1];
                state[i + 1] = next;
            }
            best = best.min(state[len]);
            if best == 0 {
                break;
            }
        }
        Ok((best != usize::MAX).then_some(best))
    }
    fn string_result<'b>(&self, s: String) -> Res<Value<'b>> {
        checked_size(s.len())?;
        self.charge(s.len())?;
        Ok(Value::Owned(s.into()))
    }
    fn string_arg(&self, v: &Value<'_>) -> Res<String> {
        let len = v.text().map_or(0, str::len);
        checked_size(len)?;
        self.charge(len)?;
        v.display_text()
    }
    pub(super) fn text_function<'b>(
        &'b self,
        op: &str,
        a: &'b [Node],
        rows: &[usize],
        row: Option<usize>,
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        macro_rules! arg {
            ($i:expr) => {
                self.eval(&a[$i], rows, row, vars)?
            };
        }
        macro_rules! text {
            ($i:expr) => {
                self.string_arg(&arg!($i))?
            };
        }
        macro_rules! index {
            ($i:expr) => {
                character_index(&arg!($i))?
            };
        }
        if op == "CONCATENATEX" {
            let sep = if a.len() >= 3 {
                text!(2)
            } else {
                String::new()
            };
            let source = a[0].source().unwrap_or(self.current.get());
            return self.in_table(source, rows, |r| {
                let mut items = self.materialize(&a[0], r, vars)?;
                if a.len() >= 4 {
                    items = self.ordered(items, &a[3..], usize::MAX, vars)?;
                }
                let mut out = String::new();
                for (i, item) in items.iter().enumerate() {
                    let part = self.string_arg(&self.row_value(&a[1], item, vars)?)?;
                    checked_size(out.len() + part.len() + if i > 0 { sep.len() } else { 0 })?;
                    if i > 0 {
                        out.push_str(&sep);
                    }
                    out.push_str(&part);
                }
                self.string_result(out)
            });
        }
        let input = arg!(0);
        match op {
            "ISTEXT" | "ISNONTEXT" => {
                return Ok(Value::from_bool(input.text().is_some() == (op == "ISTEXT")))
            }
            "ISNUMBER" => return Ok(Value::from_bool(matches!(input, Value::Number(_)))),
            "VALUE" => return input.numeric().map(Value::Number).ok_or_else(invalid),
            "UNICHAR" => {
                let c = char::from_u32(character_index(&input)? as u32)
                    .filter(|c| *c != '\0')
                    .ok_or_else(invalid)?;
                return self.string_result(c.to_string());
            }
            _ => {}
        }
        let x = self.string_arg(&input)?;
        let result = match op {
            "LEN" => return Ok(Value::Number(x.chars().count() as f64)),
            "UNICODE" => {
                return Ok(Value::Number(
                    x.chars().next().ok_or_else(invalid)? as u32 as f64
                ))
            }
            "EXACT" => return Ok(Value::from_bool(x == text!(1))),
            "CONTAINSSTRINGEXACT" => return Ok(Value::from_bool(x.contains(&text!(1)))),
            "CONTAINSSTRING" => {
                return Ok(Value::from_bool(
                    self.search_pattern(&x, &text!(1))?.is_some(),
                ))
            }
            "LOWER" => x.to_lowercase(),
            "UPPER" => x.to_uppercase(),
            "TRIM" => x
                .split(' ')
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
            "LEFT" | "RIGHT" => {
                let n = if a.len() > 1 { index!(1) } else { 1 };
                if op == "LEFT" {
                    x[..at(&x, n)].to_string()
                } else {
                    x[at(&x, x.chars().count().saturating_sub(n))..].to_string()
                }
            }
            "MID" | "REPLACE" => {
                let start = index!(1).checked_sub(1).ok_or_else(invalid)?;
                let n = index!(2);
                let from = at(&x, start);
                let to = at(&x, start + n);
                if op == "MID" {
                    x[from..to].to_string()
                } else {
                    format!("{}{}{}", &x[..from], text!(3), &x[to..])
                }
            }
            "REPT" => {
                let n = index!(1);
                checked_size(x.len().saturating_mul(n))?;
                if x.chars().count().saturating_mul(n) > 32767 {
                    return Err(invalid());
                }
                if x.is_empty() {
                    String::new()
                } else {
                    x.repeat(n)
                }
            }
            "CONCATENATE" | "&" => x + &text!(1),
            "SUBSTITUTE" => {
                let old = text!(1);
                let new = text!(2);
                if old.is_empty() {
                    return Err(invalid());
                }
                if a.len() == 4 {
                    let n = index!(3).checked_sub(1).ok_or_else(invalid)?;
                    if let Some((i, _)) = x.match_indices(&old).nth(n) {
                        format!("{}{}{}", &x[..i], new, &x[i + old.len()..])
                    } else {
                        x
                    }
                } else {
                    let count = x.matches(&old).count();
                    checked_size(x.len().saturating_add(
                        count.saturating_mul(new.len().saturating_sub(old.len())),
                    ))?;
                    x.replace(&old, &new)
                }
            }
            "FIND" | "SEARCH" => {
                let hay = text!(1);
                let start = if a.len() >= 3 {
                    index!(2).checked_sub(1).ok_or_else(invalid)?
                } else {
                    0
                };
                let text = &hay[at(&hay, start)..];
                let pos = if start > hay.chars().count() {
                    None
                } else if op == "SEARCH" {
                    self.search_pattern(text, &x)?
                } else {
                    text.find(&x).map(|p| text[..p].chars().count())
                };
                if let Some(p) = pos {
                    return Ok(Value::Number((p + start + 1) as f64));
                }
                if a.len() == 4 {
                    return Ok(arg!(3));
                }
                return Err(invalid());
            }
            _ => return Err(invalid()),
        };
        self.string_result(result)
    }
}
