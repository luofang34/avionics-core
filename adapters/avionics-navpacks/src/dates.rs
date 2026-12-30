// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How long the data of a pack are good.

use alloc::format;
use alloc::string::String;

use avionics_base::navdata::{Edition, Holds};
use flightbag_core::AiracCycle;

#[cfg(test)]
mod tests;

const DAY_S: i64 = 86_400;
const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

/// The dates of an American edition, which is good for 28 days.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dates {
    cycle: String,
    effective: String,
    expires: String,
    span_utc_s: (i64, i64),
}

/// Days from 1970 to the day `[year, month, day]` of the civil calendar.
fn days(ymd: [u16; 3]) -> i64 {
    let [year, month, day] = ymd.map(i64::from);
    // A year that begins in March has its leap day at the end.
    let year = if month <= 2 { year - 1 } else { year };
    let month = (month + 9) % 12;
    let of_year = (153 * month + 2) / 5 + day - 1;
    365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + of_year
        - 719_468
}

/// The civil calendar's day `days` after 1970: the reverse of [`days`].
fn civil(days: i64) -> [i64; 3] {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let (month, later) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    [era * 400 + year + later, month, day]
}

/// `26-NOV-2026`.
fn written(utc_s: i64) -> String {
    let [year, month, day] = civil(utc_s.div_euclid(DAY_S));
    let month = usize::try_from(month - 1)
        .ok()
        .and_then(|at| MONTHS.get(at));
    format!("{day:02}-{}-{year}", month.unwrap_or(&"???"))
}

impl Dates {
    /// Those of the edition that begins on `ymd`. None if none begins on that day.
    pub(crate) fn beginning(ymd: [u16; 3]) -> Option<Self> {
        let first = days(ymd);
        // An edition begins in the morning, so the one of a day is in force at its end.
        let cycle = AiracCycle::active_at_unix_seconds((first + 1) * DAY_S - 1);
        let span_utc_s = cycle.effective_unix_seconds();
        if span_utc_s.0.div_euclid(DAY_S) != first {
            return None;
        }
        let [year, _, _] = civil(first);
        let of_year = first - days([u16::try_from(year).ok()?, 1, 1]);
        Some(Self {
            cycle: format!("{:02}{:02}", year.rem_euclid(100), of_year / 28 + 1),
            effective: written(span_utc_s.0),
            expires: written(span_utc_s.1),
            span_utc_s,
        })
    }

    /// Those of the cycle `[year, number]`, both of two figures. None if the year has no cycle of
    /// that number.
    pub(crate) fn of_cycle([year, number]: [u16; 2]) -> Option<Self> {
        let new_year = days([year.checked_add(2000)?, 1, 1]);
        let active = AiracCycle::active_at_unix_seconds((new_year + 1) * DAY_S - 1);
        let (from, to) = active.effective_unix_seconds();
        let from = from.div_euclid(DAY_S);
        let first = if from == new_year {
            from
        } else {
            to.div_euclid(DAY_S)
        };
        let before = i64::from(number.checked_sub(1)?);
        let [y, m, d] = civil(first + 28 * before).map(u16::try_from);
        let dates = Self::beginning([y.ok()?, m.ok()?, d.ok()?])?;
        (dates.cycle == format!("{year:02}{number:02}")).then_some(dates)
    }

    /// From when until when it is in force, seconds from 1970.
    pub(crate) const fn window_utc_s(&self) -> [i64; 2] {
        [self.span_utc_s.0, self.span_utc_s.1]
    }

    pub(crate) fn edition<'a>(&'a self, coverage: &'a str) -> Edition<'a> {
        Edition {
            holds: Holds::Navigation,
            coverage,
            // bounded: a field with this name, not the iterator.
            cycle: &self.cycle,
            effective: &self.effective,
            effective_utc_s: Some(self.span_utc_s.0),
            expires: &self.expires,
            expires_utc_s: Some(self.span_utc_s.1),
        }
    }
}

/// The edition of a pack of which nobody can tell how long it is good.
pub(crate) fn undated(coverage: &str) -> Edition<'_> {
    Edition {
        coverage,
        ..Edition::default()
    }
}

/// Parses three numeric parts separated by `between`.
fn numbers(text: &str, between: char) -> Option<[u16; 3]> {
    let mut parts = text.split(between).map(str::parse::<u16>);
    match [parts.next(), parts.next(), parts.next(), parts.next()] {
        [Some(Ok(first)), Some(Ok(second)), Some(Ok(third)), None] => Some([first, second, third]),
        _ => None,
    }
}

/// Noon UTC in seconds from 1970 of a day written `MM/DD/YY`.
fn noon_of(month_day_year: &str) -> Option<i64> {
    let [month, day, year] = numbers(month_day_year, '/')?;
    let full_year = 2_000_u16.checked_add(year)?;
    let is_valid = (1..=12).contains(&month) && (1..=31).contains(&day);
    is_valid.then(|| days([full_year, month, day]) * DAY_S + DAY_S / 2)
}

/// Converts a day written `YYYY/MM/DD` into `MM/DD/YY`.
pub(crate) fn month_first(year_first: &str) -> String {
    let mut parts = year_first.splitn(3, '/');
    match [parts.next(), parts.next(), parts.next()] {
        [Some(year), Some(month), Some(day)] => {
            format!("{month}/{day}/{}", year.get(2..).unwrap_or_default())
        }
        _ => String::new(),
    }
}

impl Dates {
    /// Those of a database issued on `month_day_year` (`MM/DD/YY`) that is good for `days_good`
    /// days.
    pub(crate) fn good_for(month_day_year: &str, days_good: i64) -> Option<Self> {
        let noon = noon_of(month_day_year)?;
        let until = noon.checked_add(days_good.checked_mul(DAY_S)?)?;
        Some(Self {
            cycle: String::new(),
            effective: written(noon),
            expires: written(until),
            span_utc_s: (noon, until),
        })
    }

    /// Those of a database issued for a cycle and dated `month_day_year` (`MM/DD/YY`), where
    /// `beside` names the cycle of the set it came with.
    pub(crate) fn of_issue(month_day_year: &str, beside: Option<&str>) -> Option<Self> {
        let set_cycle = beside.and_then(|code| {
            let year = code.get(..2)?.parse::<u16>().ok()?;
            let ordinal = code.get(2..)?.parse::<u16>().ok()?;
            Self::of_cycle([year, ordinal])
        });
        let Some(noon) = noon_of(month_day_year) else {
            return set_cycle;
        };
        let own = AiracCycle::active_at_unix_seconds(noon);
        let (begins, _) = own.effective_unix_seconds();
        let ahead = noon - begins >= DAY_S;
        let chosen = match set_cycle {
            Some(ref set) if ahead && set.span_utc_s.0 > begins => set.clone(),
            _ => {
                let [y, m, d] = civil(begins.div_euclid(DAY_S)).map(u16::try_from);
                Self::beginning([y.ok()?, m.ok()?, d.ok()?])?
            }
        };
        Some(Self {
            effective: written(noon),
            span_utc_s: (noon, chosen.span_utc_s.1),
            ..chosen
        })
    }
}
