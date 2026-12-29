// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! By which north the course of a hold is meant that names no station.
//!
//! The record has the figure of the chart and not whose variation is in it. A hold is turned like
//!
//! 1. the localizer of its approach, where its fix is a range on the line of that, and it has the
//!    figure of the localizer down to the tenth of a degree,
//! 2. the range that its fix is, on an approach that is flown by a radio station of any kind, and
//!    at the end of any missed approach that shares the hold with one of these,
//! 3. the leg that comes to its fix, where the hold lies on the line of that leg,
//! 4. the final course, where it lies on the line of that,
//! 5. and by the compass at the airport in all other places.
//!
//! No rule of the standard for this is known here. In the file the places of the fixes speak for
//! this one, and with it a hold that ends missed approaches has one direction on all of them, where
//! one is flown by radio. Turned like the range, many of these lie on an airway that leads to it,
//! and turned by the compass none does. Of those that only approaches by satellites have, about as
//! many lie on one the one way as the other. Where a hold at a range begins an approach by
//! satellites, the way on from it speaks for the compass.
//!
//! Where a hold has the figure of a localizer, approaches by the range have it with another figure,
//! and by both it leads the same way. A whole degree can be the figure of either, and then only a
//! chart could tell.

#[cfg(test)]
mod tests;

use alloc::collections::BTreeSet;

use avionics_base::earth::wrap_180;

use super::columns::{between, byte, direction, text};
use super::places::Places;

/// Two courses that differ by no more than this are of one line, degrees. Charts round to a whole one.
const SAME_LINE_DEG: f64 = 0.5;

/// The farthest that a range lies beside the line of a localizer that it stands on, nautical miles.
/// Basis: assumed, about the width of the course near the runway.
const ON_LOCALIZER_NM: f64 = 0.1;

/// The holds at ranges that approaches by radio have, but for those along a localizer.
#[derive(Debug, Clone, Default)]
pub(super) struct HeldByRadio(BTreeSet<Held>);

/// A hold as a chart shows it: the columns of its fix, of the side of its turns and of its course.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Held {
    fix: [u8; 9],
    side: u8,
    course: [u8; 4],
}

impl HeldByRadio {
    /// Takes the holds among the records `legs` of an approach, whose missed approach point is that
    /// of the record `last`.
    pub(super) fn take<'a>(
        &mut self,
        last: Option<&[u8]>,
        legs: impl Iterator<Item = &'a [u8]>,
        places: &Places,
    ) {
        if let Some(last) = last.filter(|last| is_by_radio(last)) {
            let by_range = legs.filter(|leg| !is_along_localizer(leg, last, places));
            self.0.extend(by_range.filter_map(Held::at_range));
        }
    }
}

impl Held {
    /// The hold of the record `leg`. None where it has none at a range, or names a station.
    fn at_range(leg: &[u8]) -> Option<Self> {
        let is_at_range = between(leg, 36, 38) == b"D ";
        if !is_at_range || !is_open(leg) {
            return None;
        }
        Some(Self {
            fix: fix(leg).try_into().ok()?,
            side: byte(leg, 43),
            course: between(leg, 70, 74).try_into().ok()?,
        })
    }
}

/// The variation that the course of the record `hold` is meant by, where a station tells it. None: that
/// of the airport, as for all that is no hold or names its station itself.
///
/// `before` is the record before it in its branch, and `last` that of the missed approach point.
/// `by_radio` has the holds of all approaches by radio.
pub(super) fn variation_deg(
    hold: &[u8],
    before: Option<&[u8]>,
    last: Option<&[u8]>,
    by_radio: &HeldByRadio,
    places: &Places,
) -> Option<f64> {
    let course = course_deg(hold).filter(|_| is_open(hold))?;
    let is_on_line = |leg: &&[u8]| {
        course_deg(leg).is_some_and(|other| {
            let off_deg = wrap_180(course - other).abs();
            off_deg.min(180.0 - off_deg) <= SAME_LINE_DEG
        })
    };
    if let Some(last) = last.filter(|last| is_along_localizer(hold, last, places)) {
        return of_its_station(last, places);
    }
    let ends_missed = text(hold, 47, 49) == "HM";
    let is_by_range =
        |held| last.is_some_and(is_by_radio) || ends_missed && by_radio.0.contains(&held);
    if Held::at_range(hold).is_some_and(is_by_range) {
        return of_station(between(hold, 29, 33), between(hold, 34, 36), places);
    }
    let to_it = before.filter(|leg| fix(leg) == fix(hold));
    let line = to_it.filter(is_on_line).or(last.filter(is_on_line));
    line.and_then(|line| of_its_station(line, places))
}

/// Whether the figure of the `hold` at a range is that of the localizer which the record `last` of
/// the missed approach point names.
fn is_along_localizer(hold: &[u8], last: &[u8], places: &Places) -> bool {
    let from_localizer = direction(between(last, 62, 66));
    let figure = direction(between(hold, 70, 74)).filter(|tenths| tenths % 10.0 > 0.5);
    let is_its_figure = figure
        .zip(from_localizer)
        .is_some_and(|(figure, from_localizer)| {
            // Both are whole tenths, and the hold can lead either way.
            (figure - from_localizer).abs() % 1_800.0 < 0.5
        });
    is_its_figure && stands_on_localizer(hold, last, places) == Some(true)
}

/// Whether the range where the `hold` is stands on the line from the localizer to the missed
/// approach point.
fn stands_on_localizer(hold: &[u8], last: &[u8], places: &Places) -> Option<bool> {
    if between(last, 78, 80) != b"PI" {
        return None;
    }
    let airport = between(last, 6, 10).try_into().ok()?;
    let place = |section: &[u8], ident, region: &[u8]| {
        places.fix(
            section.try_into().ok()?,
            ident,
            region.try_into().ok()?,
            airport,
        )
    };
    let at_fix = |leg| {
        place(
            between(leg, 36, 38),
            between(leg, 29, 34),
            between(leg, 34, 36),
        )
    };
    let localizer = place(b"PI", between(last, 50, 54), between(last, 54, 56))?;
    let line_deg = localizer.course_deg(at_fix(last)?);
    let range = Held::at_range(hold).and_then(|_| at_fix(hold))?;
    Some(range.about(localizer, line_deg).across_nm.abs() <= ON_LOCALIZER_NM)
}

/// Whether an approach with this record of its missed approach point is flown by a radio station.
fn is_by_radio(last: &[u8]) -> bool {
    !text(last, 50, 54).is_empty()
}

/// Whether a record is of a hold and names no station.
fn is_open(leg: &[u8]) -> bool {
    matches!(text(leg, 47, 49), "HA" | "HF" | "HM") && text(leg, 50, 54).is_empty()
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
