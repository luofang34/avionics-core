// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! By which north the course of a hold is meant that names no station.
//!
//! The record has the figure of the chart and not whose variation is in it. A hold is turned like
//!
//! 1. the range that its fix is, on an approach that is flown by a radio station of any kind,
//! 2. the leg that comes to its fix, where the hold lies on the line of that leg,
//! 3. the final course, where it lies on the line of that,
//! 4. and by the compass at the airport in all other places.
//!
//! No rule of the standard for this is known here. In the file the places of the fixes speak for
//! this one, and with it a hold at a range has one direction on all approaches by radio. Where a
//! hold at a range begins an approach by satellites, the way on from it speaks for the compass.

#[cfg(test)]
mod tests;

use avionics_base::earth::wrap_180;

use super::columns::{between, direction, text};
use super::places::Places;

/// Two courses that differ by no more than this are of one line, degrees. Charts round to a whole one.
const SAME_LINE_DEG: f64 = 0.5;

/// The variation that the course of the record `hold` is meant by, where a station tells it. None: that
/// of the airport, as for all that is no hold or names its station itself.
///
/// `before` is the record before it in its branch, and `last` that of the missed approach point.
pub(super) fn variation_deg(
    hold: &[u8],
    before: Option<&[u8]>,
    last: Option<&[u8]>,
    places: &Places,
) -> Option<f64> {
    let is_open = matches!(text(hold, 47, 49), "HA" | "HF" | "HM") && text(hold, 50, 54).is_empty();
    let course = course_deg(hold).filter(|_| is_open)?;
    let is_on_line = |leg: &&[u8]| {
        course_deg(leg).is_some_and(|other| {
            let off_deg = wrap_180(course - other).abs();
            off_deg.min(180.0 - off_deg) <= SAME_LINE_DEG
        })
    };
    let is_by_radio = last.is_some_and(|last| !text(last, 50, 54).is_empty());
    let is_at_range = between(hold, 36, 38) == b"D ";
    if is_by_radio && is_at_range {
        return of_station(between(hold, 29, 33), between(hold, 34, 36), places);
    }
    let to_it = before.filter(|leg| fix(leg) == fix(hold));
    let line = to_it.filter(is_on_line).or(last.filter(is_on_line));
    line.and_then(|line| of_its_station(line, places))
}

/// As published, degrees.
fn course_deg(leg: &[u8]) -> Option<f64> {
    direction(between(leg, 70, 74)).map(|tenths| tenths / 10.0)
}

/// The fix of a record with its region and its section.
fn fix(leg: &[u8]) -> &[u8] {
    between(leg, 29, 38)
}

/// The variation of the station that a leg is flown by.
fn of_its_station(leg: &[u8], places: &Places) -> Option<f64> {
    of_station(between(leg, 50, 54), between(leg, 54, 56), places)
}

fn of_station(ident: &[u8], region: &[u8], places: &Places) -> Option<f64> {
    let station = places.station(ident.try_into().ok()?, region.try_into().ok()?)?;
    station.ok()?.variation_deg
}
