// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When the envelope protection levels the aircraft.

use avionics_base::time::STEP;

use super::flight::Flight;
use super::given;
use crate::installation::tests::decks::FIRST;
use crate::installation::{InFlight, Installation, Stability};
use crate::modes::Lateral;

/// The first deck with other rules for the protection.
fn with(change: impl FnOnce(&mut Stability)) -> Installation {
    let mut of = FIRST;
    change(of.stability.as_mut().unwrap());
    of
}

/// The pilot holds a bank too steep for longer than the servos push for. Whether the aircraft is
/// levelled then.
fn is_levelled(of: Installation, knows_height: bool) -> bool {
    let mut flight = Flight::of(of);
    given::banks(&mut flight.inputs, 50.0);
    if !knows_height {
        flight.inputs.above_ground = None;
    }
    let pushes_for = of.stability.unwrap().level.after;
    let mut held_for = STEP;
    while held_for < pushes_for {
        flight.step();
        assert!(flight.autopilot.demand().push.roll.is_some());
        assert!(!flight.shown().is_engaged);
        held_for += STEP;
    }
    for _ in 0..3 {
        flight.step();
    }
    let shown = flight.shown();
    let levels = |director: crate::shown::Director| director.lateral == Lateral::Level;
    shown.is_engaged && shown.director.is_some_and(levels)
}

#[test]
fn without_a_height_only_a_deck_whom_none_limits_is_levelled() {
    let mut anywhere = FIRST;
    anywhere.stability.as_mut().unwrap().level.heights = None;
    for (of, knows_height, levels) in [
        (FIRST, true, true),
        (FIRST, false, false),
        (anywhere, true, true),
        (anywhere, false, true),
    ] {
        let heights = of.stability.unwrap().level.heights;
        assert_eq!(
            is_levelled(of, knows_height),
            levels,
            "{heights:?} {knows_height}"
        );
    }
}

/// 190-02177-03_b, section 8.11: it works in flight only, which the speed over the ground or that
/// through the air shows.
#[test]
fn a_deck_that_names_speeds_is_protected_above_one_of_them() {
    let by_speed = with(|rules| {
        rules.in_flight = Some(InFlight {
            ground_speed_kt: 30.0,
            true_airspeed_kt: 50.0,
        });
    });
    for (of, over_ground_kt, through_air_kt, pushes) in [
        (by_speed, Some(31.0), 50.0, true),
        (by_speed, Some(30.0), 51.0, true),
        (by_speed, None, 51.0, true),
        (by_speed, Some(30.0), 50.0, false),
        (by_speed, None, 50.0, false),
        (FIRST, Some(30.0), 50.0, true),
        (FIRST, None, 50.0, true),
    ] {
        let mut flight = Flight::of(of);
        given::banks(&mut flight.inputs, 50.0);
        given::speeds(&mut flight.inputs, over_ground_kt, through_air_kt);
        flight.step();
        let case = (of == FIRST, over_ground_kt, through_air_kt);
        assert_eq!(flight.shown().protection.watches, pushes, "{case:?}");
        assert_eq!(
            flight.autopilot.demand().push.roll.is_some(),
            pushes,
            "{case:?}"
        );
    }
}
