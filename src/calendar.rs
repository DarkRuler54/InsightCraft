//! Gregorian windows for date measures, based on the visible date range.
//! Dates are independent of the workstation clock and locale.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Date(pub i32, pub i32, pub i32);
impl Date {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let day = date_label(text, 4)?;
        Some(Self(
            day[..4].parse().ok()?,
            day[5..7].parse().ok()?,
            day[8..].parse().ok()?,
        ))
    }
    pub(super) fn days(self) -> i32 {
        match self.1 {
            2 if self.0 % 4 == 0 && (self.0 % 100 != 0 || self.0 % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }
    // Number of unit boundaries since 0001-01-01, a Monday.
    pub(super) fn index(self, unit: &str) -> i32 {
        let year = self.0 - 1;
        match unit.to_ascii_uppercase().as_str() {
            "YEAR" => year,
            "QUARTER" => year * 4 + (self.1 - 1) / 3,
            "MONTH" => year * 12 + self.1 - 1,
            "WEEK" => (self.index("DAY") + 1) / 7,
            _ => {
                365 * year + year / 4 - year / 100
                    + year / 400
                    + (1..self.1).map(|m| Self(self.0, m, 1).days()).sum::<i32>()
                    + self.2
                    - 1
            }
        }
    }
    pub(super) fn months(self, delta: i32) -> Self {
        let index = self.0 * 12 + self.1 - 1 + delta;
        let mut d = Self(index.div_euclid(12), index.rem_euclid(12) + 1, self.2);
        d.2 = d.2.min(d.days());
        d
    }
    pub(super) fn iso_week(self) -> i32 {
        // ISO 8601 assigns each week to the year containing its Thursday.
        let thursday = self.shift_day(3 - self.index("DAY").rem_euclid(7));
        1 + (thursday.index("DAY") - Self(thursday.0, 1, 1).index("DAY")).div_euclid(7)
    }
    pub(super) fn shift_day(mut self, mut n: i32) -> Self {
        while n > 0 {
            let left = self.days() - self.2;
            if n <= left {
                self.2 += n;
                return self;
            }
            n -= left + 1;
            self.2 = 1;
            self = self.months(1);
        }
        while n < 0 {
            if self.2 + n > 0 {
                self.2 += n;
                return self;
            }
            n += self.2;
            self = self.months(-1);
            self.2 = self.days();
        }
        self
    }
    pub(super) fn bounds(self, period: usize) -> (Self, Self) {
        let first = match period {
            1 => 1,
            2 => (self.1 - 1) / 3 * 3 + 1,
            3 => self.1,
            _ => return (self, self),
        };
        let lo = Self(self.0, first, 1);
        let mut hi = lo.months(match period {
            1 => 11,
            2 => 2,
            _ => 0,
        });
        hi.2 = hi.days();
        (lo, hi)
    }
}
impl Node {
    // Locale-independent fiscal closing date. Decimal dots use German D.M
    // order, while slash/hyphen use M/D. A supplied year is ignored.
    pub(in super::super) fn year_end(&self) -> Res<(i32, i32)> {
        let Self::Text(text) = self else {
            return Err(invalid());
        };
        let raw = text.trim();
        let sep = if raw.contains('.') {
            '.'
        } else if raw.contains('/') {
            '/'
        } else {
            '-'
        };
        let mut parts = raw.split(sep);
        let mut integer = || {
            parts
                .next()
                .and_then(|n| n.parse::<i32>().ok())
                .ok_or_else(invalid)
        };
        let (a, b) = (integer()?, integer()?);
        let (month, day) = if sep == '.' { (b, a) } else { (a, b) };
        if let Some(year) = parts.next() {
            if year.parse::<u16>().is_err() || parts.next().is_some() {
                return Err(invalid());
            }
        }
        if !(1..=12).contains(&month) || !(1..=Date(2000, month, 1).days()).contains(&day) {
            return Err(invalid());
        }
        Ok((month, day))
    }
}
pub(super) enum Window {
    Fiscal((i32, i32)),
    Between(Date, Date),
    ToDate(usize),
    Adjacent(i32, usize),
    Months(i32),
    Days(i32),
    Daily(i32),
    Parallel(i32, usize),
    Balance(bool, usize),
}
impl Window {
    pub(super) fn period(anchor: Date, n: i32, unit: &str) -> Self {
        let edge = match unit.to_ascii_uppercase().as_str() {
            "YEAR" => anchor.months(n * 12),
            "QUARTER" => anchor.months(n * 3),
            "MONTH" => anchor.months(n),
            _ => anchor.shift_day(n),
        };
        if n < 0 {
            Self::Between(edge.shift_day(1), anchor)
        } else {
            Self::Between(anchor, edge.shift_day(-1))
        }
    }
    pub(super) fn new(name: &str, n: i32, unit: &str) -> Self {
        match name {
            "TOTALYTD" | "DATESYTD" => Self::ToDate(1),
            "TOTALQTD" | "DATESQTD" => Self::ToDate(2),
            "TOTALMTD" | "DATESMTD" => Self::ToDate(3),
            "PREVIOUSMONTH" => Self::Adjacent(-1, 3),
            "PREVIOUSQUARTER" => Self::Adjacent(-3, 2),
            "PREVIOUSYEAR" => Self::Adjacent(-12, 1),
            "NEXTMONTH" => Self::Adjacent(1, 3),
            "NEXTQUARTER" => Self::Adjacent(3, 2),
            "NEXTYEAR" => Self::Adjacent(12, 1),
            "SAMEPERIODLASTYEAR" => Self::Months(-12),
            "PREVIOUSDAY" => Self::Daily(-1),
            "NEXTDAY" => Self::Daily(1),
            "PARALLELPERIOD" => match unit.to_ascii_uppercase().as_str() {
                "YEAR" => Self::Parallel(n * 12, 1),
                "QUARTER" => Self::Parallel(n * 3, 2),
                _ => Self::Parallel(n, 3),
            },
            "OPENINGBALANCEMONTH" | "CLOSINGBALANCEMONTH" => {
                Self::Balance(name.starts_with("OPENING"), 3)
            }
            "OPENINGBALANCEQUARTER" | "CLOSINGBALANCEQUARTER" => {
                Self::Balance(name.starts_with("OPENING"), 2)
            }
            "OPENINGBALANCEYEAR" | "CLOSINGBALANCEYEAR" => {
                Self::Balance(name.starts_with("OPENING"), 1)
            }
            _ => match unit.to_ascii_uppercase().as_str() {
                "YEAR" => Self::Months(n * 12),
                "QUARTER" => Self::Months(n * 3),
                "MONTH" => Self::Months(n),
                _ => Self::Days(n),
            },
        }
    }
    pub(super) fn span<'a>(
        &self,
        dates_in: impl Iterator<Item = Res<Option<&'a str>>>,
        level: usize,
    ) -> Res<Option<(Date, Date)>> {
        if let Self::Between(lo, hi) = *self {
            return Ok(Some((lo, hi)));
        }
        let mut dates = None;
        for item in dates_in {
            let Some(raw) = item? else {
                continue;
            };
            if raw.trim().is_empty() {
                continue;
            }
            let date = Date::parse(raw).ok_or(tr(
                "Zeitberechnungen benötigen ein gültiges Datum.",
                "Time calculations require valid dates.",
            ))?;
            let (lo, hi) = dates.unwrap_or((date, date));
            dates = Some((lo.min(date), hi.max(date)));
        }
        let Some((lo, hi)) = dates else {
            return Ok(None);
        };
        let (start, end) = (lo.bounds(level).0, hi.bounds(level).1);
        Ok(Some(match *self {
            Self::Between(lo, hi) => (lo, hi),
            Self::Fiscal((m, d)) => {
                let cutoff = |y| Date(y, m, d.min(Date(y, m, 1).days()));
                let closing = if hi <= cutoff(hi.0) {
                    cutoff(hi.0 - 1)
                } else {
                    cutoff(hi.0)
                };
                (closing.shift_day(1), hi)
            }
            Self::ToDate(period) => (hi.bounds(period).0, hi),
            Self::Adjacent(m, period) => (if m > 0 { hi } else { lo }).months(m).bounds(period),
            Self::Months(n) => {
                let mut last = end.months(n);
                if matches!(level, 1..=3) {
                    last.2 = last.days();
                }
                (start.months(n), last)
            }
            Self::Days(n) => (start.shift_day(n), end.shift_day(n)),
            Self::Daily(n) => {
                let d = if n < 0 { lo } else { hi }.shift_day(n);
                (d, d)
            }
            Self::Parallel(n, p) => (start.months(n).bounds(p).0, end.months(n).bounds(p).1),
            Self::Balance(opening, p) => {
                let d = if opening {
                    lo.bounds(p).0.shift_day(-1)
                } else {
                    hi.bounds(p).1
                };
                (d, d)
            }
        }))
    }
}

impl Book {
    /// Cover every day of every year in the selected column. Keep the
    /// exact original spelling for joins and a canonical date for analysis.
    pub fn calendar_table(&self, table: usize, col: usize, start: i32) -> Res<Table> {
        if !(1..=12).contains(&start) || !self.field(table, col) {
            return Err(invalid());
        }
        let mut keys = std::collections::BTreeMap::new();
        for (i, row) in self.tables[table].rows.iter().enumerate() {
            let raw = &row[col];
            let date = Date::parse(raw).ok_or_else(|| {
                format!(
                    "{} · {}",
                    tr("Kein Datum in Zeile", "Invalid date in row"),
                    i + 1
                )
            })?;
            if keys.insert(date, raw).is_some_and(|prior| prior != raw) {
                return Err(tr("Ein Kalendertag hat mehrere Schreibweisen oder Uhrzeiten. Zuerst eine einheitliche Datumsspalte bilden.","One day has multiple spellings or timestamps. Normalize the date column first.").into());
            }
        }
        let lo = keys.first_key_value().ok_or_else(invalid)?.0 .0;
        let hi = keys.last_key_value().ok_or_else(invalid)?.0 .0;
        if hi - lo >= 200 || lo < 1 || hi > 9999 {
            return Err(tr(
                "Der Kalender unterstützt bis zu 200 Jahre.",
                "Calendar supports up to 200 years.",
            )
            .into());
        }
        let mut t = Table {
            name: tr("Kalender", "Calendar").into(),
            columns: [
                tr("Schlüssel", "Key"),
                tr("Datum", "Date"),
                tr("Jahr", "Year"),
                tr("Quartal", "Quarter"),
                tr("Monat", "Month"),
                tr("Tag", "Day"),
                tr("ISO-Woche", "ISO week"),
                tr("Wochentag", "Weekday"),
                tr("Geschäftsjahr", "Fiscal year"),
                tr("GJ-Quartal", "Fiscal quarter"),
                tr("GJ-Monat", "Fiscal month"),
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            rows: vec![],
        };
        let mut d = Date(lo, 1, 1);
        while d.0 <= hi {
            let Date(y, m, day) = d;
            let canonical = format!("{y:04}-{m:02}-{day:02}");
            let key = keys.get(&d).copied().unwrap_or(&canonical).clone();
            let fm = (m - start).rem_euclid(12);
            let fy = y + i32::from(start != 1 && m >= start);
            let weekday = d.index("DAY").rem_euclid(7);
            let thursday = d.shift_day(3 - weekday);
            t.rows.push(vec![
                key,
                canonical,
                y.to_string(),
                format!("{y:04} Q{}", (m - 1) / 3 + 1),
                format!("{y:04}-{m:02}"),
                day.to_string(),
                format!("{:04}-W{:02}", thursday.0, d.iso_week()),
                (weekday + 1).to_string(),
                fy.to_string(),
                format!("{fy:04} Q{}", fm / 3 + 1),
                format!("{fy:04}-{:02}", fm + 1),
            ]);
            d = d.shift_day(1);
        }
        Ok(t)
    }
}
