// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Finds what lies near a place, or in a box, without looking at the rest of the world.

use alloc::vec::Vec;
use core::cmp::Ordering;

use avionics_base::earth::{LatLon, wrap_360};
use libm::{asin, cos, floor, sin};

const ROWS: usize = 180;
const COLUMNS: usize = 360;
/// Nautical miles in a degree of latitude, rounded down so a box never misses its circle.
const NM_PER_DEGREE: f64 = 60.0;

/// A box of latitude and longitude. Its east edge is never west of its west edge: across
/// the 180th meridian it goes past 180 degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bounds {
    south: f64,
    north: f64,
    west: f64,
    east: f64,
}

impl Bounds {
    /// The box between a south-west and a north-east corner.
    pub(crate) fn between(sw: LatLon, ne: LatLon) -> Self {
        let width = ne.lon_deg - sw.lon_deg;
        let width = if width < 0.0 { width + 360.0 } else { width };
        Self {
            south: sw.lat_deg.clamp(-90.0, 90.0),
            north: ne.lat_deg.clamp(-90.0, 90.0),
            west: sw.lon_deg,
            east: sw.lon_deg + width.clamp(0.0, 360.0),
        }
    }

    /// The smallest box around everything within `radius_nm` of `centre`.
    pub(crate) fn around(centre: LatLon, radius_nm: f64) -> Self {
        let reach = radius_nm.max(0.0) / NM_PER_DEGREE;
        let (south, north) = (centre.lat_deg - reach, centre.lat_deg + reach);
        // A circle that reaches a pole crosses every meridian.
        let half_width = if south <= -90.0 || north >= 90.0 {
            180.0
        } else {
            let sine = sin(reach.to_radians()) / cos(centre.lat_deg.to_radians());
            asin(sine.clamp(0.0, 1.0)).to_degrees()
        };
        Self {
            south: south.max(-90.0),
            north: north.min(90.0),
            west: centre.lon_deg - half_width,
            east: centre.lon_deg + half_width,
        }
    }

    /// The smallest box around `outline`, which spans less than half the world.
    pub(crate) fn of(outline: &[LatLon]) -> Option<Self> {
        let first = outline.first()?;
        let mut bounds = Self::between(*first, *first);
        for at in outline {
            bounds.south = bounds.south.min(at.lat_deg);
            bounds.north = bounds.north.max(at.lat_deg);
            bounds.west = bounds.west.min(at.lon_deg);
            bounds.east = bounds.east.max(at.lon_deg);
        }
        Some(bounds)
    }

    /// The smallest box around all rings.
    pub(crate) fn of_rings(rings: &[Vec<LatLon>]) -> Option<Self> {
        let first = rings.iter().find_map(|ring| Self::of(ring))?;
        let mut bounds = first;
        for ring in rings {
            if let Some(other) = Self::of(ring) {
                bounds.south = bounds.south.min(other.south);
                bounds.north = bounds.north.max(other.north);
                bounds.west = bounds.west.min(other.west);
                bounds.east = bounds.east.max(other.east);
            }
        }
        Some(bounds)
    }

    /// Whether the two boxes share a place.
    pub(crate) fn meets(&self, other: &Self) -> bool {
        self.south <= other.north
            && other.south <= self.north
            && (wrap_360(other.west - self.west) <= self.east - self.west
                || wrap_360(self.west - other.west) <= other.east - other.west)
    }
}

/// Items by the one-degree cell they lie in, their numbers in one list cell after cell.
#[derive(Debug, Clone, Default)]
pub(crate) struct Grid {
    /// Where each cell's items start; the next cell's start is their end.
    starts: Vec<u32>,
    items: Vec<u32>,
}

impl Grid {
    /// A grid of numbered places.
    pub(crate) fn new(places: impl Iterator<Item = (u32, LatLon)>) -> Self {
        let mut keyed: Vec<(usize, u32)> = places
            .filter(|(_, at)| at.lat_deg.is_finite() && at.lon_deg.is_finite())
            .map(|(item, at)| (row(at.lat_deg) * COLUMNS + column(at.lon_deg), item))
            .collect();
        keyed.sort_unstable();
        let mut starts = Vec::with_capacity(ROWS * COLUMNS + 1);
        let mut seen = 0_usize;
        for cell in 0..=ROWS * COLUMNS {
            while keyed.get(seen).is_some_and(|(of, _)| *of < cell) {
                seen = seen.wrapping_add(1);
            }
            starts.push(u32::try_from(seen).unwrap_or(u32::MAX));
        }
        Self {
            starts,
            items: keyed.into_iter().map(|(_, item)| item).collect(),
        }
    }

    /// The items of every cell `bounds` touches: all that are in it, and some just outside.
    pub(crate) fn about(&self, bounds: &Bounds) -> impl Iterator<Item = u32> + '_ {
        let rows = row(bounds.south)..=row(bounds.north);
        let first = floor(bounds.west);
        let columns = ((floor(bounds.east) - first) as usize)
            .saturating_add(1)
            .min(COLUMNS);
        let first = column(first);
        rows.flat_map(move |row| {
            (0..columns).map(move |step| row * COLUMNS + (first + step) % COLUMNS)
        })
        .flat_map(|cell| self.cell(cell).iter().copied())
    }

    fn cell(&self, cell: usize) -> &[u32] {
        let edge = |at: usize| self.starts.get(at).map_or(0, |start| *start as usize);
        self.items
            .get(edge(cell)..edge(cell.wrapping_add(1)))
            .unwrap_or_default()
    }
}

/// The nearer of two items first; their numbers settle a tie.
fn nearer(a: &(f64, u32), b: &(f64, u32)) -> Ordering {
    a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
}

/// Cuts `found` to its `limit` nearest, nearest first.
pub(crate) fn keep_nearest(found: &mut Vec<(f64, u32)>, limit: usize) {
    if limit < found.len() {
        found.select_nth_unstable_by(limit, nearer);
        found.truncate(limit);
    }
    found.sort_unstable_by(nearer);
}

fn row(lat_deg: f64) -> usize {
    ((lat_deg + 90.0).max(0.0) as usize).min(ROWS - 1)
}

fn column(lon_deg: f64) -> usize {
    (wrap_360(lon_deg + 180.0) as usize).min(COLUMNS - 1)
}
