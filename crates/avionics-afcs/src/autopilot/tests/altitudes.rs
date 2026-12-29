// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Whether a slow climb or descent meets the selected altitude, or flies through it.

use super::flight::Flight;
use super::given::{self, along_plan, with_descent};
use crate::installation::tests::decks::FIRST;
use crate::keys::Key;
use crate::modes::Vertical;

const SELECTED_FT: f64 = 3_000.0;
/// As near as this the aircraft is at the altitude.
const AT_FT: f64 = 20.0;

/// The modes that climb or descend to the selected altitude.
const SEEKING: [Vertical; 6] = [
    Vertical::Pitch,
    Vertical::VerticalSpeed,
    Vertical::Airspeed,
    Vertical::Takeoff,
    Vertical::GoAround,
    Vertical::Descent,
];

/// The aircraft flies at `from_ft` and climbs so fast, in feet a minute, as `mode` begins.
fn begun(mode: Vertical, from_ft: f64, vs_fpm: f64) -> Flight {
    let mut flight = Flight::of(FIRST);
    if mode == Vertical::Descent {
        flight.inputs = with_descent(along_plan(0.0), Some(0.0), SELECTED_FT);
    }
    flight.inputs.selected.altitude_ft = Some(SELECTED_FT);
    given::climbs(&mut flight.inputs, from_ft, vs_fpm);
    let keys: &[Key] = match mode {
        Vertical::VerticalSpeed => &[Key::VerticalSpeed],
        Vertical::Airspeed => &[Key::Airspeed],
        Vertical::Takeoff | Vertical::GoAround => &[Key::TakeoffGoAround],
        Vertical::Descent => &[Key::Navigation, Key::Descent],
        _ => &[Key::Director],
    };
    flight.inputs.airframe = given::wheels(mode == Vertical::Takeoff);
    for key in keys {
        flight.press(*key).unwrap();
    }
    flight.inputs.airframe = given::wheels(false);
    flight
}

/// The aircraft goes on to `to_ft` by a foot at a step. Whether the altitude was captured on the
/// way.
fn is_captured(flight: &mut Flight, from_ft: f64, to_ft: f64, vs_fpm: f64) -> bool {
    let mut at_ft = from_ft;
    loop {
        given::climbs(&mut flight.inputs, at_ft, vs_fpm);
        flight.step();
        let vertical = flight.shown().director.unwrap().vertical;
        if matches!(vertical, Vertical::SelectedCapture | Vertical::Altitude) {
            return true;
        }
        if (to_ft - at_ft) * vs_fpm <= 0.0 {
            return false;
        }
        at_ft += vs_fpm.signum();
    }
}

/// Only a mode that begins at the altitude leaves it. One that begins farther off and comes nearer
/// is there to reach it, however slowly.
#[test]
fn no_slow_mode_flies_through_the_selected_altitude() {
    for mode in SEEKING {
        for above in [true, false] {
            // No descent of a plan climbs.
            if mode == Vertical::Descent && !above {
                continue;
            }
            let side = if above { 1.0 } else { -1.0 };
            for off_ft in (0..=60).map(f64::from) {
                for fpm in [10.0, 40.0, 100.0, 150.0, 190.0] {
                    let (from_ft, vs_fpm) = (SELECTED_FT + side * off_ft, -side * fpm);
                    let mut flight = begun(mode, from_ft, vs_fpm);
                    let is_met = is_captured(&mut flight, from_ft, SELECTED_FT, vs_fpm);
                    let case = (mode, side * off_ft, vs_fpm);
                    assert_eq!(is_met, off_ft >= AT_FT, "{case:?}");
                }
            }
        }
    }
}

/// A mode that has left the altitude is as good as one that begins elsewhere. A gust that takes the
/// aircraft back by a few feet on its way does not end it.
#[test]
fn an_altitude_that_was_left_is_met_again() {
    let mut flight = begun(Vertical::VerticalSpeed, SELECTED_FT, 100.0);
    let mut flies = |from_ft, to_ft, vs_fpm| {
        let [from_ft, to_ft] = [from_ft, to_ft].map(|up_ft: f64| SELECTED_FT + up_ft);
        is_captured(&mut flight, from_ft, to_ft, vs_fpm)
    };
    assert!(!flies(0.0, 24.0, 100.0));
    assert!(!flies(24.0, 16.0, -50.0));
    assert!(!flies(16.0, 32.0, 100.0));
    assert!(flies(32.0, 0.0, -50.0));
}
