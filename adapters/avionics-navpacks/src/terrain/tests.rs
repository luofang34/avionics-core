// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo

use avionics_base::earth::LatLon;

use super::{TerrainHeights, ellipsoidal_to_msl_ft, is_ground};

const WILMINGTON: LatLon = LatLon::new(39.679, -75.607);

#[test]
fn an_ellipsoidal_height_is_taken_to_mean_sea_level() {
    // The geoid lies about 33.5 m below the ellipsoid at Wilmington, Delaware.
    let height = ellipsoidal_to_msl_ft(WILMINGTON, 0.0);
    assert!((height - 110.0).abs() < 5.0, "{height} ft");
}

#[test]
fn ground_that_is_not_loaded_is_unknown() {
    let missing = |_: LatLon| None;
    assert_eq!(missing.height_msl_ft(WILMINGTON), None);
}

#[test]
fn heights_below_all_dry_land_are_not_ground() {
    assert!(!is_ground(-2_000.0));
    assert!(!is_ground(f64::NAN));
    assert!(is_ground(-1_440.0));
    assert!(is_ground(0.0));
}
