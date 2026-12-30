// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What ends a go-around, and for which axis.

use super::flight::Flight;
use super::given;
use crate::inputs::Inputs;
use crate::installation::Installation;
use crate::installation::tests::decks::FIRST;
use crate::keys::{Key, Refusal};
use crate::modes::{Lateral, Vertical};

/// An aircraft that goes around with the autopilot engaged, where `inputs` are read.
fn around(is_one_mode: bool, inputs: Inputs) -> Flight {
    let mut of: Installation = FIRST;
    of.rules.go_around.is_one_mode = is_one_mode;
    of.rules.go_around.stays_engaged = true;
    let mut flight = Flight::of(of);
    flight.inputs = inputs;
    flight.press(Key::Autopilot).unwrap();
    flight.press(Key::TakeoffGoAround).unwrap();
    flight.step();
    assert_eq!(modes(&flight), (Lateral::GoAround, Vertical::GoAround));
    flight
}

fn modes(flight: &Flight) -> (Lateral, Vertical) {
    let shown = flight.shown();
    assert!(shown.is_engaged);
    let director = shown.director.unwrap();
    (director.lateral, director.vertical)
}

/// Whether the mode of each axis flashes, because it has come by itself.
fn flashes(flight: &Flight) -> [bool; 2] {
    let flashing = flight.shown().director.unwrap().flashing;
    [flashing.lateral.is_some(), flashing.vertical.is_some()]
}

/// 190-02177-03_b, section 7.4: a go-around is one mode, and what replaces it on one axis leaves
/// the default mode on the other.
#[test]
fn a_key_for_one_axis_ends_a_go_around_for_both_where_it_is_one_mode() {
    let lateral = [
        (Key::Heading, Lateral::Heading),
        (Key::Track, Lateral::Track),
    ];
    for (key, mode) in lateral {
        for (as_one, beside) in [(true, Vertical::Pitch), (false, Vertical::GoAround)] {
            let mut flight = around(as_one, given::cruise());
            flight.press(key).unwrap();
            assert_eq!(modes(&flight), (mode, beside));
            assert_eq!(flashes(&flight), [false, as_one]);
        }
    }
    let vertical = [
        (Key::Altitude, Vertical::Altitude),
        (Key::VerticalSpeed, Vertical::VerticalSpeed),
        (Key::Airspeed, Vertical::Airspeed),
    ];
    for (key, mode) in vertical {
        for (as_one, beside) in [(true, Lateral::Roll), (false, Lateral::GoAround)] {
            let mut flight = around(as_one, given::cruise());
            flight.press(key).unwrap();
            assert_eq!(modes(&flight), (beside, mode));
            assert_eq!(flashes(&flight), [as_one, false]);
        }
    }
}

/// The same section: whoever moves the nose with the wheel ends it too, and holds the attitude that
/// there is.
#[test]
fn the_wheel_ends_a_go_around_that_is_one_mode() {
    let mut flight = around(true, given::cruise());
    flight.press(Key::Wheel(1)).unwrap();
    assert_eq!(modes(&flight), (Lateral::Roll, Vertical::Pitch));
    let mut flight = around(false, given::cruise());
    assert_eq!(flight.press(Key::Wheel(1)), Err(Refusal::NothingToAdjust));
    assert_eq!(modes(&flight), (Lateral::GoAround, Vertical::GoAround));
}

/// An altitude that is captured ends the climb, and a course that is captured ends the wings-level
/// part. Nobody has pressed a key for either.
#[test]
fn what_is_captured_ends_a_go_around_too() {
    for (as_one, beside) in [(true, Lateral::Roll), (false, Lateral::GoAround)] {
        let mut flight = around(as_one, given::cruise());
        // The selected altitude is just above.
        flight.inputs.selected = given::climbing(50.0, 700.0).selected;
        flight.inputs.air = given::climbing(50.0, 700.0).air;
        flight.inputs.worked_out = given::climbing(50.0, 700.0).worked_out;
        flight.step();
        assert_eq!(modes(&flight), (beside, Vertical::SelectedCapture));
        assert_eq!(flashes(&flight), [as_one, true]);
    }
    for (as_one, beside) in [(true, Vertical::Pitch), (false, Vertical::GoAround)] {
        let mut flight = around(as_one, given::along_plan(3.0));
        flight.press(Key::Navigation).unwrap();
        // It is only armed, and the go-around goes on.
        assert_eq!(modes(&flight), (Lateral::GoAround, Vertical::GoAround));
        flight.inputs = given::along_plan(0.0);
        flight.step();
        assert_eq!(modes(&flight), (Lateral::Gps, beside));
    }
}
