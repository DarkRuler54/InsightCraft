//! Derived numeric and categorical columns. The table owns the strings. Its weak handle
//! detects copy-on-write edits and never keeps source data alive on its own.
use super::{number, Table};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{Arc, Weak};

const CACHE_VALUES: usize = 160 * 1024 * 1024 / std::mem::size_of::<f64>();
const CACHE_COLUMNS: usize = 32;
struct Entry {
    table: Weak<Table>,
    col: usize,
    values: Arc<[f64]>,
}
thread_local! {
    static CACHE:RefCell<VecDeque<Entry>>=const{RefCell::new(VecDeque::new())};
}
pub fn clear_column_cache() {
    CACHE.with_borrow_mut(|entries| entries.clear());
    TEXT.with_borrow_mut(|entries| entries.clear());
}
/// NaN encodes blanks and non-numeric text. The parser never returns NaN.
/// For small or unusually large tables fall back to per-visible-row parsing.
pub(super) fn column(t: &Arc<Table>, col: usize) -> Option<Arc<[f64]>> {
    if !(1024..=crate::import::MAX_ROWS).contains(&t.rows.len()) {
        return None;
    }
    let table = Arc::downgrade(t);
    Some(CACHE.with_borrow_mut(|entries| {
        entries.retain(|e| e.table.strong_count() > 0);
        if let Some(i) = entries
            .iter()
            .position(|e| e.col == col && e.table.ptr_eq(&table))
        {
            let hit = entries.remove(i).unwrap();
            let values = hit.values.clone();
            entries.push_front(hit);
            return values;
        }
        let mut size = entries.iter().map(|e| e.values.len()).sum::<usize>();
        while entries.len() >= CACHE_COLUMNS || size + t.rows.len() > CACHE_VALUES {
            let removed = entries.pop_back().unwrap();
            size -= removed.values.len();
        }
        let mut values: Arc<[f64]> = vec![f64::NAN; t.rows.len()].into();
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8)
            .min(t.rows.len().div_ceil(128_000));
        let out = Arc::get_mut(&mut values).unwrap();
        let parse = |rows: &[Vec<String>], slice: &mut [f64]| {
            for (row, v) in rows.iter().zip(slice) {
                *v = number(&row[col]).unwrap_or(f64::NAN);
            }
        };
        if workers == 1 {
            parse(&t.rows, out);
        } else {
            let block = out.len().div_ceil(workers);
            std::thread::scope(|scope| {
                for (rows, values) in t.rows.chunks(block).zip(out.chunks_mut(block)) {
                    scope.spawn(move || parse(rows, values));
                }
            });
        }
        entries.push_front(Entry {
            table,
            col,
            values: values.clone(),
        });
        values
    }))
}
#[cfg(test)]
pub(super) fn size() -> (usize, usize) {
    CACHE.with_borrow(|e| (e.len(), e.iter().map(|v| v.values.len()).sum()))
}

// Repeated text and date columns need one predicate evaluation per distinct
// value. Keep representative row numbers only, never copies of source labels.
struct Codes {
    rows: Vec<u32>,
    ids: Vec<u16>,
}
impl Codes {
    fn build(table: &Table, col: usize) -> Option<Self> {
        let mut lookup = std::collections::HashMap::new();
        let mut rows = Vec::new();
        let mut ids = Vec::with_capacity(table.rows.len().min(8192));
        for (i, row) in table.rows.iter().enumerate() {
            let candidate = lookup.len();
            let code = *lookup.entry(row[col].as_str()).or_insert_with(|| {
                rows.push(i as u32);
                candidate
            });
            if code >= 4096 {
                return None;
            }
            if i == 8192 {
                ids.reserve_exact(table.rows.len() - i);
            }
            ids.push(code as u16);
        }
        Some(Self { rows, ids })
    }
}
struct TextEntry {
    table: Weak<Table>,
    col: usize,
    // Also remember that a column has too many distinct values.
    codes: Option<Codes>,
}
thread_local! {
    static TEXT:RefCell<VecDeque<TextEntry>>=const{RefCell::new(VecDeque::new())};
}
pub(super) fn filter_text(t: &Arc<Table>, f: &super::Filter, mask: &mut [bool]) -> bool {
    if !(8192..=crate::import::MAX_ROWS).contains(&t.rows.len()) {
        return false;
    }
    let table = Arc::downgrade(t);
    TEXT.with_borrow_mut(|items| {
        items.retain(|entry| entry.table.strong_count() > 0);
        let entry = if let Some(i) = items
            .iter()
            .position(|entry| entry.table.ptr_eq(&table) && entry.col == f.col)
        {
            items.remove(i).unwrap()
        } else {
            let codes = Codes::build(t, f.col);
            let mut size = items
                .iter()
                .filter_map(|entry| entry.codes.as_ref())
                .map(|codes| codes.ids.len())
                .sum::<usize>();
            let cost = codes.as_ref().map_or(0, |c| c.ids.len());
            while items.len() >= 16 || size + cost > 24 * 1024 * 1024 {
                if let Some(codes) = items.pop_back().unwrap().codes {
                    size -= codes.ids.len();
                }
            }
            TextEntry {
                table,
                col: f.col,
                codes,
            }
        };
        let supported = if let Some(codes) = entry.codes.as_ref() {
            let matched: Vec<bool> = codes
                .rows
                .iter()
                .map(|&i| f.matches(&t.rows[i as usize][f.col]))
                .collect();
            for (hit, &code) in mask.iter_mut().zip(&codes.ids) {
                *hit &= matched[usize::from(code)];
            }
            true
        } else {
            false
        };
        items.push_front(entry);
        supported
    })
}
#[cfg(test)]
#[test]
fn text_codes_apply_all_predicates_and_follow_edits() {
    clear_column_cache();
    let mut t = Arc::new(Table {
        name: "Belege".into(),
        columns: vec!["Ort".into()],
        rows: (0..9000)
            .map(|i| vec![["Köln", "Zürich", "", "2025-03-10", "2024-01-01"][i % 5].into()])
            .collect(),
    });
    for (op, term) in [
        (0, "Köln"),
        (1, "ÖL"),
        (4, "Köln"),
        (5, ""),
        (6, ""),
        (7, "2025"),
        (9, "2024-01"),
    ] {
        let f = super::Filter {
            table: 0,
            col: 0,
            op,
            term: term.into(),
        };
        let mut mask: Vec<bool> = (0..9000).map(|i| i % 3 != 0).collect();
        let raw: Vec<bool> = mask
            .iter()
            .zip(&t.rows)
            .map(|(&on, row)| on && f.matches(&row[0]))
            .collect();
        assert!(filter_text(&t, &f, &mut mask));
        assert_eq!(mask, raw);
    }
    let f = super::Filter {
        table: 0,
        col: 0,
        op: 0,
        term: "Köln".into(),
    };
    Arc::make_mut(&mut t).rows[0][0] = "Berlin".into();
    let mut mask = vec![true; 9000];
    assert!(filter_text(&t, &f, &mut mask));
    assert!(!mask[0] && mask[5]);
    for (i, row) in Arc::make_mut(&mut t).rows.iter_mut().enumerate() {
        row[0] = i.to_string();
    }
    assert!(!filter_text(&t, &f, &mut mask));
    clear_column_cache();
}
