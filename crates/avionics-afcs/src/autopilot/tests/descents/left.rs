// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When an aircraft that has come down to the end of a descent flies the same one again.

use super::*;

/// The crew climbs away from the end of a descent, by either key, and flies the same one again. The
/// guide does not have the case.
#[test]
fn a_descent_is_met_again_after_a_climb_away_from_its_end() {
    let mut of: Installation = FIRST;
    of.rules.descent.arms_next = true;
    for key in [Key::VerticalSpeed, Key::Airspeed] {
        let climbs = || {
            let mut flight = capturing(of, true);
            given::climbs(&mut flight.inputs, 2_045.0, -200.0);
            flight.step();
            flight.press(key).unwrap();
            given::climbs(&mut flight.inputs, 4_000.0, 0.0);
            lead(&mut flight, |path| path.above_ft = None);
            let director = flight.shown().director.unwrap();
            assert_ne!(director.vertical, Vertical::Altitude);
            assert!(director.vertical_armed.descent);
            flight
        };
        let captures = (Vertical::DescentCapture, true);
        // Along its path.
        let mut flight = climbs();
        fly_above(&mut flight, 0.0);
        assert_eq!(vertical(&flight), (Vertical::Descent, false), "{key:?}");
        given::climbs(&mut flight.inputs, 2_130.0, -800.0);
        flight.step();
        assert_eq!(vertical(&flight), captures, "{key:?}");
        // Beside its path, down to its altitude, which lies above the one that is selected.
        let mut flight = climbs();
        given::climbs(&mut flight.inputs, 2_130.0, -800.0);
        flight.step();
        assert_eq!(vertical(&flight), captures, "{key:?}");
    }
}

/// An aircraft that begins to capture the altitude of 2,000 ft out of a steep descent, 630 ft above
/// that. The next descent is armed.
fn capturing_early() -> Flight {
    let mut of: Installation = FIRST;
    of.rules.descent.arms_next = true;
    let mut flight = descending(of);
    given::climbs(&mut flight.inputs, 2_630.0, -3_900.0);
    lead(&mut flight, |path| path.goes_on = true);
    assert_eq!(vertical(&flight), (Vertical::DescentCapture, true));
    flight
}

/// The aircraft flies at `altitude_ft`, so far above the path to the end that it has reached.
fn flies_at(flight: &mut Flight, altitude_ft: f64, above_ft: Option<f64>) -> (Vertical, bool) {
    given::climbs(&mut flight.inputs, altitude_ft, 0.0);
    lead(flight, |path| path.above_ft = above_ft);
    fly_for(flight, Duration::from_secs(1));
    vertical(flight)
}

/// The path that the aircraft has come down is told until its end is passed. What is near the end of
/// it is no new descent.
#[test]
fn a_descent_is_not_met_again_about_its_end() {
    let climbs = (Vertical::VerticalSpeed, true);
    // Out of scale on either side, or not told.
    for away in [Some(501.0), Some(-501.0), None] {
        let mut flight = capturing_early();
        fly_for(&mut flight, Duration::from_secs(1));
        assert_eq!(vertical(&flight), (Vertical::DescentCapture, true));
        // The hold of the altitude, with the aircraft carried away from it and back.
        for altitude_ft in [2_045.0, 2_600.0, 2_000.0] {
            let holds = flies_at(&mut flight, altitude_ft, away);
            assert_eq!(holds, (Vertical::Altitude, true), "{altitude_ft}");
        }
        // Another mode, as long as the aircraft is about there or on the path.
        flight.press(Key::VerticalSpeed).unwrap();
        for (altitude_ft, above_ft) in [
            (2_490.0, away),
            (2_490.0, Some(10.0)),
            (2_510.0, Some(500.0)),
            (2_510.0, Some(10.0)),
            (2_510.0, away),
        ] {
            let flown = flies_at(&mut flight, altitude_ft, above_ft);
            assert_eq!(flown, climbs, "{altitude_ft} {above_ft:?}");
        }
        // It comes back.
        let flown = flies_at(&mut flight, 2_510.0, Some(10.0));
        assert_eq!(flown, (Vertical::Descent, false), "{away:?}");
    }
}

/// The crew climbs out of a capture that has just begun, with the path still under the aircraft.
#[test]
fn a_climb_out_of_an_early_capture_leaves_the_descent_armed() {
    let mut flight = capturing_early();
    flight.press(Key::VerticalSpeed).unwrap();
    for (altitude_ft, above_ft) in [
        (2_630.0, 5.0),
        (2_700.0, 90.0),
        (2_900.0, 340.0),
        (3_100.0, 590.0),
        (4_000.0, 1_700.0),
    ] {
        let flown = flies_at(&mut flight, altitude_ft, Some(above_ft));
        assert_eq!(flown, (Vertical::VerticalSpeed, true), "{altitude_ft}");
    }
}
