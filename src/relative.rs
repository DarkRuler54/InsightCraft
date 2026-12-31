//! Relative page filters use the local date and include both today and the
//! first day of the window. Device time is queried once per mask, not per row.
use crate::locale::tr;
use crate::*;

pub fn day(value: &str) -> Option<i64> {
    let s = date_label(value, 4)?;
    let y = s[..4].parse::<i64>().ok()?;
    let m = s[5..7].parse::<i64>().ok()?;
    let d = s[8..].parse::<i64>().ok()?;
    Some(ordinal(y, m, d))
}
fn ordinal(y: i64, m: i64, d: i64) -> i64 {
    let year = y - i64::from(m <= 2);
    let shifted = (m + 9) % 12;
    365 * year + year / 4 - year / 100 + year / 400 + (153 * shifted + 2) / 5 + d
}
#[cfg(windows)]
pub fn today() -> i64 {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(out: *mut [u16; 8]);
    }
    let mut time = [0u16; 8];
    // SAFETY: SYSTEMTIME has eight consecutive WORD fields and the storage
    // remains valid until this synchronous call returns.
    unsafe { GetLocalTime(&mut time) };
    ordinal(time[0].into(), time[1].into(), time[3].into())
}
#[cfg(not(windows))]
pub fn today() -> i64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    ordinal(1970, 1, 1) + (secs / 86400) as i64
}
pub fn span(term: &str) -> Option<i64> {
    term.trim()
        .parse::<i64>()
        .ok()
        .filter(|n| (1..=36600).contains(n))
}
pub fn last_days(s: &str, days: i64, now: i64) -> bool {
    day(s).is_some_and(|d| (0..days).contains(&(now - d)))
}

#[derive(Default, Clone)]
pub struct Search {
    key: Option<(u64, usize, usize, String)>,
    candidates: Vec<String>,
}
impl Studio {
    pub fn filter_search(&mut self, ui: &mut Ui) {
        let t = self.filter.table;
        let col = self.filter.col;
        if !matches!(self.filter.op, 0 | 4) {
            return;
        }
        let key = (self.hub.revision, t, col, self.filter.term.clone());
        ui.collapsing(tr("Werte suchen", "Search values"), |ui| {
            let list = &mut self.designer.search;
            if list.key.as_ref() != Some(&key) {
                let needle = key.3.to_lowercase();
                let mut distinct = std::collections::BTreeSet::new();
                for row in &self.book.tables[t].rows {
                    let s = row[col].as_str();
                    if (needle.is_empty() || s.to_lowercase().contains(&needle)) && s.len() <= 4096
                    {
                        distinct.insert(s);
                        if distinct.len() == 101 {
                            break;
                        }
                    }
                }
                list.candidates = distinct.into_iter().map(str::to_owned).collect();
                list.key = Some(key);
            }
            ui.small(tr(
                "Suchtext oben eingeben und einen Eintrag wählen.",
                "Type in the value box and select a match.",
            ));
            if list.candidates.len() > 100 {
                ui.small(tr("Erste 100 Treffer", "First 100 matches"));
            }
            if list.candidates.is_empty() {
                ui.small(tr("Keine Treffer", "No matches"));
            }
            ScrollArea::vertical()
                .id_salt("choose_value")
                .max_height(122.)
                .show(ui, |ui| {
                    for value in list.candidates.iter().take(100) {
                        let label = if value.is_empty() {
                            tr("(Leer)", "(Blank)")
                        } else {
                            value
                        };
                        if ui
                            .add(
                                Button::new(label)
                                    .selected(*value == self.filter.term)
                                    .truncate(),
                            )
                            .on_hover_text(label)
                            .clicked()
                        {
                            self.filter.term.clone_from(value);
                        }
                    }
                });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relative_days_follow_gregorian_boundaries_and_exclude_future() {
        let now = day("2024-03-01").unwrap();
        assert!(last_days("01.03.2024", 1, now));
        assert!(last_days("2024-02-29", 2, now));
        assert!(!last_days("2024-02-28", 2, now));
        assert!(!last_days("2024-03-02", 7, now));
        assert!(!last_days("unknown", 7, now));
        assert_eq!(day("2025-01-01").unwrap() - day("2024-01-01").unwrap(), 366);
        assert!(today() > day("2020-01-01").unwrap());
        assert_eq!(span(" -1 "), None);
        assert_eq!(span("0"), None);
        assert_eq!(span("36601"), None);
    }
}
