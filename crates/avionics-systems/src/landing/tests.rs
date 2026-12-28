// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use super::*;

const RUNWAY: Landing = Landing {
    at: LatLon::new(39.0, -75.5),
    elevation: Some(Feet(74.0)),
};
const AIRPORT: Landing = Landing {
    at: LatLon::new(40.0, -75.0),
    elevation: Some(Feet(300.0)),
};

#[test]
fn the_runway_of_the_approach_goes_before_the_destination() {
    let above = Landing::called_above;
    assert_eq!(above(Some(RUNWAY), Some(AIRPORT)), Some(RUNWAY));
    assert_eq!(above(Some(RUNWAY), None), Some(RUNWAY));
    assert_eq!(above(None, Some(AIRPORT)), Some(AIRPORT));
    assert_eq!(above(None, None), None);
}

#[test]
fn a_runway_without_an_elevation_does_not_take_that_of_another_airport() {
    let unknown = Landing {
        elevation: None,
        ..RUNWAY
    };
    let above = Landing::called_above(Some(unknown), Some(AIRPORT));
    assert_eq!(above, Some(unknown));
}
