// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Places on the Earth, and the arithmetic of courses between them.
//!
//! Courses and distances are great circles on a sphere of 3 440.065 nautical miles, the
//! sphere the flown plan and the drawn map share.

use libm::{asin, atan2, cos, fmod, hypot, pow, sin, sqrt};
use serde::{Deserialize, Serialize};

mod area;
#[cfg(test)]
mod tests;

pub use area::Area;

/// Radius of the navigation sphere, nautical miles.
const EARTH_RADIUS_NM: f64 = 3_440.065;
/// Metres in a nautical mile.
pub const METRES_PER_NM: f64 = 1_852.0;
/// Feet in a metre.
pub const FEET_PER_METRE: f64 = 3.280_839_895;
/// Feet in a nautical mile.
pub const FEET_PER_NM: f64 = METRES_PER_NM * FEET_PER_METRE;

/// Sine below which an angle counts as none: six millimetres on the ground, far more than the
/// arithmetic loses.
const NO_ANGLE: f64 = 1e-9;

/// A place, geodetic degrees.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LatLon {
    /// Latitude, degrees north.
    pub lat_deg: f64,
    /// Longitude, degrees east.
    pub lon_deg: f64,
}

/// Where a position lies about a course line.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AlongAcross {
    /// Distance flown along the line from its start, nautical miles.
    pub along_nm: f64,
    /// Distance off the line, nautical miles, positive to its right.
    pub across_nm: f64,
}

/// `deg` brought into 0 (inclusive) to 360 (exclusive).
#[must_use]
pub fn wrap_360(deg: f64) -> f64 {
    let rest = fmod(deg, 360.0);
    let wrapped = if rest < 0.0 { rest + 360.0 } else { rest };
    if wrapped >= 360.0 { 0.0 } else { wrapped }
}

/// `deg` brought into -180 (exclusive) to 180 (inclusive).
#[must_use]
pub fn wrap_180(deg: f64) -> f64 {
    let wrapped = wrap_360(deg);
    if wrapped > 180.0 {
        wrapped - 360.0
    } else {
        wrapped
    }
}

/// A direction from the middle of the sphere: toward latitude and longitude zero, toward 90
/// degrees east, and toward the north pole.
type Direction = [f64; 3];

fn dot([ax, ay, az]: Direction, [bx, by, bz]: Direction) -> f64 {
    ax * bx + ay * by + az * bz
}

fn cross([ax, ay, az]: Direction, [bx, by, bz]: Direction) -> Direction {
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

/// The way `start` sets out on `course_deg`, and what stands upright on the plane of that great
/// circle, to the left of the way. Both have the length one.
fn great_circle(start: LatLon, course_deg: f64) -> (Direction, Direction) {
    let (lat, lon) = (start.lat_deg.to_radians(), start.lon_deg.to_radians());
    let course = course_deg.to_radians();
    let north = [-sin(lat) * cos(lon), -sin(lat) * sin(lon), cos(lat)];
    let east = [-sin(lon), cos(lon), 0.0];
    let mixed = |north_part: f64, east_part: f64| {
        let [[nx, ny, nz], [ex, ey, ez]] = [north, east];
        [
            nx * north_part + ex * east_part,
            ny * north_part + ey * east_part,
            nz * north_part + ez * east_part,
        ]
    };
    (
        mixed(cos(course), sin(course)),
        mixed(sin(course), -cos(course)),
    )
}

impl LatLon {
    /// The place at `lat_deg` north and `lon_deg` east.
    #[must_use]
    pub const fn new(lat_deg: f64, lon_deg: f64) -> Self {
        Self { lat_deg, lon_deg }
    }

    /// Whether these are a latitude and a longitude at all.
    #[must_use]
    pub fn is_on_earth(self) -> bool {
        self.lat_deg.abs() <= 90.0 && self.lon_deg.abs() <= 180.0
    }

    /// Great-circle distance to `to`, nautical miles.
    #[must_use]
    pub fn distance_nm(self, to: Self) -> f64 {
        let (lat1, lat2) = (self.lat_deg.to_radians(), to.lat_deg.to_radians());
        let half_lat = (lat2 - lat1) / 2.0;
        let half_lon = (to.lon_deg - self.lon_deg).to_radians() / 2.0;
        let h = pow(sin(half_lat), 2.0) + cos(lat1) * cos(lat2) * pow(sin(half_lon), 2.0);
        2.0 * EARTH_RADIUS_NM * asin(sqrt(h.clamp(0.0, 1.0)))
    }

    /// Initial true course of the great circle to `to`, degrees.
    #[must_use]
    pub fn course_deg(self, to: Self) -> f64 {
        let (lat1, lat2) = (self.lat_deg.to_radians(), to.lat_deg.to_radians());
        let lon = (to.lon_deg - self.lon_deg).to_radians();
        let y = sin(lon) * cos(lat2);
        let x = cos(lat1) * sin(lat2) - sin(lat1) * cos(lat2) * cos(lon);
        wrap_360(atan2(y, x).to_degrees())
    }

    /// The place `nm` nautical miles away on the true course `course_deg`.
    #[must_use]
    pub fn moved(self, course_deg: f64, nm: f64) -> Self {
        let (lat1, course) = (self.lat_deg.to_radians(), course_deg.to_radians());
        let arc = nm / EARTH_RADIUS_NM;
        let sin_lat = sin(lat1) * cos(arc) + cos(lat1) * sin(arc) * cos(course);
        let lat2 = asin(sin_lat.clamp(-1.0, 1.0));
        // Both parts without the factor that is nothing at a pole and would take the course away.
        let (y, x) = (
            sin(course) * sin(arc),
            cos(lat1) * cos(arc) - sin(lat1) * sin(arc) * cos(course),
        );
        let lon = self.lon_deg.to_radians() + atan2(y, x);
        Self::new(lat2.to_degrees(), wrap_180(lon.to_degrees()))
    }

    /// The place where the great circle that leaves here on `course_deg` meets the one that
    /// leaves `other` on `other_course_deg`. Both courses are true, as in [`moved`](Self::moved):
    /// who has magnetic radials turns them into true courses first.
    ///
    /// Two great circles meet twice, at places opposite each other. Ahead of a start is what is
    /// reached on its course in less than half the way around the Earth, so of the two places one
    /// at most is ahead of both starts, and it is the one returned, however far away. The order
    /// of the starts does not matter.
    ///
    /// None when neither place is ahead of both starts. A place at a start, or opposite it, is
    /// not ahead of it, so there is none for two starts at one place. None also when both courses
    /// follow the same great circle, and when a value is not finite.
    #[must_use]
    pub fn crossing(self, course_deg: f64, other: Self, other_course_deg: f64) -> Option<Self> {
        let (way, upright) = great_circle(self, course_deg);
        let (other_way, other_upright) = great_circle(other, other_course_deg);
        let [x, y, z] = cross(upright, other_upright);
        let length = sqrt(dot([x, y, z], [x, y, z]));
        if length <= NO_ANGLE {
            return None;
        }
        let place = [x / length, y / length, z / length];
        // A value that is not finite makes both of these no number, which is not ahead.
        let ahead = [dot(place, way), dot(place, other_way)];
        let side = if ahead.iter().all(|sine| *sine > NO_ANGLE) {
            1.0
        } else if ahead.iter().all(|sine| *sine < -NO_ANGLE) {
            -1.0
        } else {
            return None;
        };
        let [x, y, z] = place.map(|part| part * side);
        let (lat, lon) = (atan2(z, hypot(x, y)), atan2(y, x));
        Some(Self::new(lat.to_degrees(), wrap_180(lon.to_degrees())))
    }

    /// Where this place lies about the course line that leaves `start` on `course_deg`.
    #[must_use]
    pub fn about(self, start: Self, course_deg: f64) -> AlongAcross {
        let arc = start.distance_nm(self) / EARTH_RADIUS_NM;
        let off = (start.course_deg(self) - course_deg).to_radians();
        let across = asin((sin(arc) * sin(off)).clamp(-1.0, 1.0));
        let along = atan2(sin(arc) * cos(off), cos(arc));
        AlongAcross {
            along_nm: along * EARTH_RADIUS_NM,
            across_nm: across * EARTH_RADIUS_NM,
        }
    }
}
