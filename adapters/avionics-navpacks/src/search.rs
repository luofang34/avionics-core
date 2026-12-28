// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How the entries of a pack are searched, whatever they are.

use alloc::vec::Vec;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{Count, NavDbError, PointKind};

/// What is asked for of the points of a pack.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Wanted<'a> {
    /// Those with exactly this identifier.
    Named(&'a str),
    /// Those whose identifier starts so.
    StartingWith(&'a str),
    /// Those with this in their name.
    Called(&'a str),
    /// Those with this in the name of their city.
    InCity(&'a str),
    /// Those of a kind.
    Of(PointKind),
}

/// `all`, the nearest to `near` first, and how far away each is.
pub(crate) fn nearest_first<R>(
    all: impl Iterator<Item = R>,
    near: LatLon,
    place: impl Fn(&R) -> LatLon,
) -> Result<impl Iterator<Item = (f64, R)>, NavDbError> {
    if !near.is_on_earth() {
        return Err(NavDbError::NotCovered);
    }
    let mut found: Vec<_> = all
        .map(|record| (place(&record).distance_nm(near), record))
        .collect();
    found.sort_by(|(one, _), (other, _)| one.total_cmp(other));
    Ok(found.into_iter())
}

/// Two searches of which each gives the nearest first, as one that does.
pub(crate) fn nearer_first<T>(
    one: impl Iterator<Item = (f64, T)>,
    other: impl Iterator<Item = (f64, T)>,
) -> impl Iterator<Item = (f64, T)> {
    let (mut one, mut other) = (one.peekable(), other.peekable());
    core::iter::from_fn(move || {
        let is_first = match (one.peek(), other.peek()) {
            (Some((here, _)), Some((there, _))) => here.total_cmp(there).is_le(),
            (here, _) => here.is_some(),
        };
        if is_first { one.next() } else { other.next() }
    })
}

/// Gives `records` in turn as `told` puts them, and leaves out those it cannot put. It says that
/// there may be more than the pack has.
pub(crate) fn give<R, T>(
    records: impl Iterator<Item = R>,
    told: impl Fn(R) -> Option<T>,
    most: usize,
    each: &mut dyn FnMut(&T) -> ControlFlow<()>,
) -> Count {
    let mut count = Count::of(most);
    count.uncovered();
    for record in records {
        let Some(told) = told(record) else {
            count.leave_out();
            continue;
        };
        if count.give(|| each(&told)).is_break() {
            break;
        }
    }
    count
}

/// Whether `place` lies between the south-west and north-east corners, which may have the date
/// line between them.
pub(crate) fn between(place: LatLon, [south_west, north_east]: [LatLon; 2]) -> bool {
    let (west, east) = (south_west.lon_deg, north_east.lon_deg);
    let lon = place.lon_deg;
    let across = if west <= east {
        lon >= west && lon <= east
    } else {
        lon >= west || lon <= east
    };
    across && place.lat_deg >= south_west.lat_deg && place.lat_deg <= north_east.lat_deg
}

/// Whether `text` has `part` in it, small or large letters alike.
pub(crate) fn has_in_it(text: &str, part: &str) -> bool {
    text.to_uppercase().contains(&part.to_uppercase())
}
