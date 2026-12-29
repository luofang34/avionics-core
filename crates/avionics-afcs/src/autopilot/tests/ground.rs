// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The airspeed that its key takes on the ground.

use super::flight::Flight;
use super::given;
use crate::installation::tests::decks::FIRST;
use crate::installation::{AirspeedOnGround, Installation};
use crate::keys::Key;
use crate::shown::Reference;

/// The airspeed that the key takes at `airspeed_kt`, on the ground or in the air.
fn taken_kt(of: Installation, airspeed_kt: f64, on_ground: bool) -> f64 {
    let mut flight = Flight::of(of);
    given::rolls(&mut flight.inputs, airspeed_kt);
    flight.inputs.airframe = given::wheels(on_ground);
    flight.step();
    flight.press(Key::Airspeed).unwrap();
    let kept = flight.shown().director.unwrap().reference;
    let Some(Reference::Airspeed(kt)) = kept else {
        panic!("{kept:?}");
    };
    kt
}

#[test]
fn the_airspeed_key_takes_the_speed_to_climb_at_until_the_aircraft_rolls() {
    let AirspeedOnGround::Fixed(climbs_at_kt) = FIRST.ranges.airspeed_on_ground else {
        panic!("another rule");
    };
    assert_eq!(taken_kt(FIRST, 2.0, true), climbs_at_kt);
    assert_eq!(taken_kt(FIRST, 40.0, true), FIRST.ranges.airspeed_kt.least);
    assert_eq!(taken_kt(FIRST, 72.4, true), 72.0);
}

/// No aircraft climbs out at less than it can hold, so the present airspeed is taken only where the
/// range has it.
#[test]
fn the_airspeed_key_takes_the_present_speed_as_far_as_the_range_goes_down() {
    let mut of = FIRST;
    of.ranges.airspeed_on_ground = AirspeedOnGround::Present;
    let least_kt = of.ranges.airspeed_kt.least;
    for (airspeed_kt, taken) in [(2.0, least_kt), (40.0, least_kt), (72.4, 72.0)] {
        for on_ground in [true, false] {
            assert_eq!(taken_kt(of, airspeed_kt, on_ground), taken, "{airspeed_kt}");
        }
    }
}
