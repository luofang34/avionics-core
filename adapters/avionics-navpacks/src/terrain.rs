// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Where terrain heights come from.

#[cfg(test)]
mod tests;

use avionics_base::earth::{FEET_PER_METRE, LatLon};

/// Below all dry land: the shore of the Dead Sea lies 1,440 feet under the level of the seas.
pub const BELOW_ALL_LAND_FT: f64 = -1_500.0;

/// Whether ground can lie at `ft` above mean sea level. What is lower is a hole in the heights
/// of whoever measured them, and a terrain alert would go quiet over it.
#[must_use]
pub fn is_ground(ft: f64) -> bool {
    ft.is_finite() && ft >= BELOW_ALL_LAND_FT
}

/// Terrain heights above mean sea level. A closure is one, so a host can pass whatever it
/// already draws and flies over:
///
/// ```
/// use avionics_base::earth::LatLon;
/// use avionics_navpacks::TerrainHeights;
///
/// let plateau = |_: LatLon| Some(5_280.0);
/// assert_eq!(plateau.height_msl_ft(LatLon::new(39.7, -75.6)), Some(5_280.0));
/// ```
pub trait TerrainHeights: Send + Sync {
    /// Height of the ground at `at` above mean sea level, feet, or `None` where it is not
    /// known. Unknown ground is never sea level: a terrain alert would go quiet over it.
    fn height_msl_ft(&self, at: LatLon) -> Option<f64>;
}

impl<F: Fn(LatLon) -> Option<f64> + Send + Sync> TerrainHeights for F {
    fn height_msl_ft(&self, at: LatLon) -> Option<f64> {
        self(at)
    }
}

/// Converts a height above the WGS84 ellipsoid at `at` (metres) to feet above mean sea level
/// using the EGM96 geoid undulation.
#[must_use]
pub fn ellipsoidal_to_msl_ft(at: LatLon, ellipsoidal_m: f64) -> f64 {
    let geoid_m = flightbag_core::egm96_undulation_deg(at.lat_deg, at.lon_deg);
    (ellipsoidal_m - geoid_m) * FEET_PER_METRE
}
