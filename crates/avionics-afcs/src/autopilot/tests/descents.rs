// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When a descent of the plan is met again, and what ends it.

use core::time::Duration;

use avionics_base::time::STEP;

use super::flight::Flight;
use super::given;
use crate::inputs::DescentPath;
use crate::installation::tests::decks::FIRST;
use crate::installation::{DescentMet, Installation};
use crate::keys::Key;
use crate::modes::Vertical;

/// How the guide 190-02177-03_b has it in section 7.4.
const AFTER_TIME: DescentMet = DescentMet {
    after: Some(Duration::from_secs(10)),
    beyond_ft: 250.0,
    within_ft: 200.0,
};

/// An aircraft on a descent along its plan, with the selected altitude below the end of that.
fn descending(of: Installation) -> Flight {
    let mut flight = Flight::of(of);
    flight.inputs = given::with_descent(given::along_plan(0.0), Some(0.0), 1_500.0);
    flight.press(Key::Navigation).unwrap();
    flight.press(Key::Descent).unwrap();
    flight.step();
    assert_eq!(vertical(&flight), (Vertical::Descent, false));
    flight
}

/// What the director flies up and down, and whether a descent is armed.
fn vertical(flight: &Flight) -> (Vertical, bool) {
    let director = flight.shown().director.unwrap();
    (director.vertical, director.vertical_armed.descent)
}

/// Changes what is told of the path, and flies on by a step.
fn lead(flight: &mut Flight, change: impl FnOnce(&mut DescentPath)) {
    let descent = flight.inputs.descent.as_mut().unwrap();
    change(descent.path.as_mut().unwrap());
    flight.step();
}

/// The aircraft is so far above the path from now on.
fn fly_above(flight: &mut Flight, feet: f64) {
    lead(flight, |path| path.above_ft = Some(feet));
}

fn fly_for(flight: &mut Flight, time: Duration) {
    let steps = time.as_micros() / STEP.as_micros();
    for _ in 0..steps {
        flight.step();
    }
}

#[test]
fn an_interrupted_descent_is_met_again_after_its_time_and_from_far_enough() {
    let mut of: Installation = FIRST;
    for (after, farthest_ft, seconds, is_met) in [
        (None, 260.0, 0, true),
        (None, 240.0, 12, false),
        (AFTER_TIME.after, 260.0, 9, false),
        (AFTER_TIME.after, 260.0, 10, true),
        (AFTER_TIME.after, -260.0, 10, true),
        (AFTER_TIME.after, 240.0, 12, false),
    ] {
        of.rules.descent.met_again = DescentMet {
            after,
            ..AFTER_TIME
        };
        let mut flight = descending(of);
        flight.press(Key::VerticalSpeed).unwrap();
        fly_above(&mut flight, farthest_ft);
        fly_for(&mut flight, Duration::from_secs(seconds));
        fly_above(&mut flight, 201.0);
        assert_eq!(vertical(&flight), (Vertical::VerticalSpeed, true));
        fly_above(&mut flight, 199.0);
        let met = (Vertical::Descent, false);
        let expected = if is_met {
            met
        } else {
            (Vertical::VerticalSpeed, true)
        };
        let case = (after, farthest_ft, seconds);
        assert_eq!(vertical(&flight), expected, "{case:?}");
        // The key pressed twice does not wait.
        if !is_met {
            flight.press(Key::Descent).unwrap();
            flight.press(Key::Descent).unwrap();
            flight.step();
            assert_eq!(vertical(&flight), met, "{case:?}");
        }
    }
}
