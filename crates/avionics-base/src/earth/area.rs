// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Areas on the ground, by their outlines.
//!
//! The arithmetic is flat, on a plane that touches the Earth at the place that is asked about, with
//! straight edges between the points as they are published. Near that place it is right. A hundred
//! nautical miles away it is wrong by about one of them.

use libm::{cos, hypot, sin};

use super::{EARTH_RADIUS_NM, LatLon, wrap_180};

#[cfg(test)]
mod tests;

/// The closed outlines of an area, those of its holes among them. Whether the last point of one is
/// its first again does not matter, nor in which direction it runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area<'a>(pub &'a [&'a [LatLon]]);

/// A place on the plane: so far east and so far north of the one asked about, nautical miles.
type Flat = [f64; 2];

fn cross([ax, ay]: Flat, [bx, by]: Flat) -> f64 {
    ax * by - ay * bx
}

impl Area<'_> {
    /// Whether the area is around `at`, and that is not in a hole.
    #[must_use]
    pub fn holds(&self, at: LatLon) -> bool {
        let mut is_inside = false;
        // Whoever leaves the area to the east crosses one edge more than it enters by.
        self.edges(at, |[ax, ay], [bx, by]| {
            if (ay > 0.0) != (by > 0.0) && ax - ay * (bx - ax) / (by - ay) > 0.0 {
                is_inside = !is_inside;
            }
        });
        is_inside
    }

    /// How far it is from `at` to the nearest edge, nautical miles. None: the area has no edge.
    #[must_use]
    pub fn edge_nm(&self, at: LatLon) -> Option<f64> {
        let mut nearest = f64::INFINITY;
        self.edges(at, |[ax, ay], [bx, by]| {
            let (east, north) = (bx - ax, by - ay);
            let long = east * east + north * north;
            let part = if long > 0.0 {
                (-(ax * east + ay * north) / long).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let away = hypot(ax + part * east, ay + part * north);
            // One that is no number is not nearer.
            if away < nearest {
                nearest = away;
            }
        });
        nearest.is_finite().then_some(nearest)
    }

    /// How far ahead of `from` on the true course `course_deg` the first edge is, nautical miles.
    /// None: there is none within `most_nm`. A way that only touches the area need not meet it.
    #[must_use]
    pub fn edge_ahead_nm(&self, from: LatLon, course_deg: f64, most_nm: f64) -> Option<f64> {
        let course = course_deg.to_radians();
        let way = [sin(course), cos(course)];
        let mut first = None;
        let mut most = most_nm;
        self.edges(from, |a, b| {
            // Each corner is on one side of the way for both of its edges, so that the way cannot
            // slip through between them.
            let (one, other) = (cross(way, a), cross(way, b));
            if (one > 0.0) == (other > 0.0) {
                return;
            }
            let edge = [b[0] - a[0], b[1] - a[1]];
            let ahead = cross(a, edge) / (other - one);
            if (0.0..=most).contains(&ahead) {
                most = ahead;
                first = Some(ahead);
            }
        });
        first
    }

    /// Goes along every edge, as it lies about `at`.
    fn edges(&self, at: LatLon, mut each: impl FnMut(Flat, Flat)) {
        let nm_of_degree = EARTH_RADIUS_NM.to_radians();
        let narrow = cos(at.lat_deg.to_radians());
        for ring in self.0 {
            let Some(start) = ring.first() else {
                continue;
            };
            let flat = |point: &LatLon, east_deg: f64| {
                [
                    east_deg * narrow * nm_of_degree,
                    (point.lat_deg - at.lat_deg) * nm_of_degree,
                ]
            };
            // From point to point, so that a ring across the 180th meridian stays in one piece.
            let mut east_deg = wrap_180(start.lon_deg - at.lon_deg);
            let mut before = (start, flat(start, east_deg));
            for point in ring.iter().skip(1).chain([start]) {
                east_deg += wrap_180(point.lon_deg - before.0.lon_deg);
                let here = flat(point, east_deg);
                each(before.1, here);
                before = (point, here);
            }
        }
    }
}
