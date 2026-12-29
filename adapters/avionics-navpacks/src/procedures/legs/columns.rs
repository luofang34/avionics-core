// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What stands in the columns of a line.
//!
//! Every field fills its columns to the last one, so that a blank among figures is a figure lost.

use avionics_base::legs::{Length, Side};

/// Something stands in columns that they cannot have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::procedures) struct Damaged;

/// What `read` makes of `columns`: nothing where they are blank.
pub(super) fn filled<T>(
    columns: &[u8],
    read: impl FnOnce(&[u8]) -> Option<T>,
) -> Result<Option<T>, Damaged> {
    if columns.iter().all(|byte| *byte == b' ') {
        return Ok(None);
    }
    read(columns).map(Some).ok_or(Damaged)
}

/// Whether the `record` of a leg says that it is the first of its lines, or the only one.
pub(super) fn is_first_line(record: &[u8]) -> bool {
    matches!(byte(record, 38), b'0' | b'1')
}

/// The columns of a line from `first` up to `end`, counted from zero.
pub(super) fn between(line: &[u8], first: usize, end: usize) -> &[u8] {
    line.get(first..end).unwrap_or_default()
}

/// The byte in a column counted from zero; a blank where the line is shorter.
pub(in crate::procedures) fn byte(line: &[u8], column: usize) -> u8 {
    line.get(column).copied().unwrap_or(b' ')
}

/// The text between two columns counted from zero, without the blanks around it. Nothing where the
/// line is shorter.
pub(in crate::procedures) fn text(line: &[u8], first: usize, end: usize) -> &str {
    let columns = between(line, first, end);
    core::str::from_utf8(columns).unwrap_or_default().trim()
}

/// A number of figures alone.
pub(in crate::procedures) fn figures(columns: &[u8]) -> Option<f64> {
    if columns.is_empty() {
        return None;
    }
    columns.iter().try_fold(0.0, |number, figure| {
        let figure = char::from(*figure).to_digit(10)?;
        Some(number * 10.0 + f64::from(figure))
    })
}

/// A height, `00100` or `-0012`.
pub(super) fn height(columns: &[u8]) -> Option<f64> {
    match columns.split_first()? {
        (b'-', below) => figures(below).map(|number| -number),
        _ => figures(columns),
    }
}

/// An altitude in feet, `02000`, `-0054` or `FL180`.
pub(super) fn altitude_ft(columns: &[u8]) -> Option<f64> {
    match columns.strip_prefix(b"FL") {
        Some(level) => figures(level).map(|level| level * 100.0),
        None => height(columns),
    }
}

/// A direction in tenths of a degree.
pub(super) fn direction(columns: &[u8]) -> Option<f64> {
    figures(columns).filter(|tenths| *tenths <= 3_600.0)
}

/// An angle in degrees, `-300` for three degrees down. One that leads up has no sign.
pub(in crate::procedures) fn slope_deg(columns: &[u8]) -> Option<f64> {
    let (sign, size) = columns.split_first()?;
    let degrees = figures(size)? / 100.0;
    match sign {
        b'-' => Some(-degrees),
        b' ' | b'+' => Some(degrees),
        _ => None,
    }
}

/// `0065` is 6.5 nautical miles, `T010` one minute.
pub(super) fn length(columns: &[u8]) -> Option<Length> {
    match columns.strip_prefix(b"T") {
        Some(tenths) => Some(Length::Time(figures(tenths)? * 6.0)),
        None => Some(Length::Distance(figures(columns)? / 10.0)),
    }
}

/// `031` is 0.3 nautical miles: two digits, and how many times to divide them by ten.
pub(super) fn required_nm(columns: &[u8]) -> Option<f64> {
    let (times, digits) = columns.split_last()?;
    let times = char::from(*times).to_digit(10)?;
    let parts = (0..times).fold(1.0, |parts, _| parts * 10.0);
    Some(figures(digits)? / parts)
}

/// Which way to turn. None within: the file leaves it open.
pub(super) const fn side(columns: &[u8]) -> Option<Option<Side>> {
    match columns {
        b"L" => Some(Some(Side::Left)),
        b"R" => Some(Some(Side::Right)),
        b"E" => Some(None),
        _ => None,
    }
}

/// `W0110`: tenths of a degree, east positive. `T` is a zero set to true north.
pub(super) fn variation_deg(columns: &[u8]) -> Option<f64> {
    let (side, tenths) = columns.split_first()?;
    let size = direction(tenths)? / 10.0;
    match side {
        b'E' => Some(size),
        b'W' => Some(-size),
        b'T' => Some(0.0),
        _ => None,
    }
}

/// The frequency of a range or a localizer in kilohertz, `11170` for 111.7 megahertz.
pub(in crate::procedures) fn vhf_khz(columns: &[u8]) -> Option<u32> {
    five_figures(columns)?.checked_mul(10)
}

/// That of a beacon, which has tenths of kilohertz.
pub(super) fn beacon_khz(columns: &[u8]) -> Option<u32> {
    five_figures(columns).map(|tenths| tenths / 10)
}

pub(super) fn five_figures(columns: &[u8]) -> Option<u32> {
    let figures = <[u8; 5]>::try_from(columns).ok()?;
    figures.iter().try_fold(0_u32, |number, figure| {
        let figure = char::from(*figure).to_digit(10)?;
        number.checked_mul(10)?.checked_add(figure)
    })
}
