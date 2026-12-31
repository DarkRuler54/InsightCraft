//! Deterministic local text matching. Only the unique nearest qualifying
//! row wins. Empty values and ties deliberately never match.
use super::*;

fn large() -> String {
    tr(
        "Zu viele oder zu lange Vergleichstexte. Bitte die Tabellen vor dem Textvergleich filtern.",
        "Too many or overly long text keys. Filter both tables before matching.",
    )
    .into()
}
fn normalized(s: &str) -> Res<Vec<char>> {
    if s.len() > 1024 {
        return Err(large());
    }
    let chars: Vec<_> = s
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if chars.len() > 128 {
        return Err(large());
    }
    Ok(chars)
}
/// Levenshtein distance with linear space. Compare ratios using integer
/// products so ties never depend on rounding or table order.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut previous = [0usize; 129];
    for (i, p) in previous.iter_mut().take(b.len() + 1).enumerate() {
        *p = i;
    }
    for (i, x) in a.iter().enumerate() {
        let mut diag = previous[0];
        previous[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = previous[j + 1];
            previous[j + 1] = (diag + usize::from(x != y)).min(1 + above.min(previous[j]));
            diag = above;
        }
    }
    previous[b.len()]
}
fn closest(
    key: &[char],
    candidates: &[Vec<char>],
    threshold: u8,
    budget: &mut usize,
) -> Res<Option<usize>> {
    if key.is_empty() {
        return Ok(None);
    }
    let mut winner = None;
    let mut best = (2usize, 1usize);
    for (i, candidate) in candidates.iter().enumerate() {
        *budget = budget.checked_sub(1).ok_or_else(large)?;
        if candidate.is_empty() {
            continue;
        }
        let width = key.len().max(candidate.len());
        let allowed = (100 - threshold as usize) * width;
        if key.len().abs_diff(candidate.len()) * 100 > allowed {
            continue;
        }
        *budget = budget
            .checked_sub(key.len() * candidate.len())
            .ok_or_else(large)?;
        let d = distance(key, candidate);
        if d * 100 > allowed {
            continue;
        }
        match (d * best.1).cmp(&(best.0 * width)) {
            std::cmp::Ordering::Less => {
                best = (d, width);
                winner = Some(i);
            }
            std::cmp::Ordering::Equal => winner = None,
            std::cmp::Ordering::Greater => {}
        }
    }
    Ok(winner)
}
pub(super) fn populate(
    out: &mut Output,
    a: &Table,
    b: &Table,
    keys: (usize, usize),
    fields: &[usize],
    threshold: u8,
    inner: bool,
) -> Res<()> {
    if b.rows.len() > 100_000 || a.rows.len() > 250_000 {
        return Err(large());
    }
    let candidates = b
        .rows
        .iter()
        .map(|r| normalized(&r[keys.1]))
        .collect::<Res<Vec<_>>>()?;
    let mut cache = HashMap::<Vec<char>, Option<usize>>::new();
    let mut budget = 40_000_000;
    for row in &a.rows {
        let text = normalized(&row[keys.0])?;
        let matched = if let Some(value) = cache.get(&text) {
            *value
        } else {
            let value = closest(&text, &candidates, threshold, &mut budget)?;
            cache.insert(text, value);
            value
        };
        if matched.is_none() && inner {
            continue;
        }
        let mut result = row.clone();
        result.extend(fields.iter().map(|&field| {
            matched
                .map(|i| b.rows[i][field].clone())
                .unwrap_or_default()
        }));
        out.push(result)?;
    }
    Ok(())
}
