// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the button to steer by hand does while it is held, and once it is let go: 190-02177-03_b,
//! sections 7.2, 7.4 and 7.5.

use std::vec::Vec;

use super::flight::Flight;
use super::given::{self, Motion};
use crate::demand::{Commands, EnvelopePush, TrimDemand};
use crate::inputs::Inputs;
use crate::installation::Installation;
use crate::installation::tests::decks::FIRST;
use crate::keys::Key;
use crate::modes::{Lateral, Vertical};
use crate::shown::{Director, Reference};

/// Where the crew takes the aircraft.
const TAKEN: Motion = Motion {
    pitch_deg: 6.0,
    bank_deg: -15.0,
    airspeed_kt: 92.0,
    climb_fpm: 700.0,
    altitude_ft: 3_340.0,
};

fn fitted() -> Installation {
    let mut of = FIRST;
    of.fitted.steering_by_hand = true;
    of.rules.go_around.stays_engaged = true;
    of
}

/// An aircraft in which `keys` were pressed after the autopilot's, where `inputs` are read.
fn engaged(inputs: Inputs, keys: &[Key]) -> Flight {
    let mut flight = Flight::of(fitted());
    flight.inputs = inputs;
    flight.press(Key::Autopilot).unwrap();
    for key in keys {
        flight.press(*key).unwrap();
    }
    flight.step();
    flight
}

fn hold(flight: &mut Flight, is_held: bool) {
    flight.inputs.yoke = given::steers(is_held);
    flight.step();
}

/// The crew presses the button, takes the aircraft there and lets go of the button.
fn steer(flight: &mut Flight, motion: Motion) {
    hold(flight, true);
    given::moves(&mut flight.inputs, motion);
    flight.step();
    hold(flight, false);
}

fn director(flight: &Flight) -> Director {
    flight.shown().director.unwrap()
}

fn modes(flight: &Flight) -> (Lateral, Vertical) {
    let director = director(flight);
    (director.lateral, director.vertical)
}

#[test]
fn the_servos_let_go_while_the_button_is_held_and_the_director_goes_with_the_aircraft() {
    let mut flight = engaged(given::cruise(), &[]);
    let before = flight.autopilot.demand();
    assert!(before.follow.is_some() && before.trim == TrimDemand::Automatic);
    hold(&mut flight, true);
    given::moves(&mut flight.inputs, TAKEN);
    flight.step();
    let demand = flight.autopilot.demand();
    assert!(demand.power);
    assert_eq!((demand.follow, demand.trim), (None, TrimDemand::Off));
    let shown = flight.shown();
    assert!(shown.is_engaged && shown.is_steered_by_hand);
    let with_it = Commands {
        roll_deg: TAKEN.bank_deg,
        pitch_deg: TAKEN.pitch_deg,
    };
    assert_eq!(director(&flight).commands, Some(with_it));
    // From there they take the aircraft again.
    hold(&mut flight, false);
    assert_eq!(flight.autopilot.demand().follow, Some(with_it));
    assert!(!flight.shown().is_steered_by_hand);
}

#[test]
fn what_a_mode_keeps_is_taken_anew_when_the_button_is_let_go() {
    let kept = [
        (None, Reference::Pitch(6.0)),
        (Some(Key::Altitude), Reference::Altitude(3_340.0)),
        (Some(Key::VerticalSpeed), Reference::VerticalSpeed(700.0)),
        (Some(Key::Airspeed), Reference::Airspeed(92.0)),
    ];
    for (key, reference) in kept {
        let keys: Vec<Key> = key.into_iter().collect();
        let mut flight = engaged(given::cruise(), &keys);
        // None is levelled off at on the way.
        flight.inputs.selected.altitude_ft = Some(9_000.0);
        let before = modes(&flight);
        steer(&mut flight, TAKEN);
        assert_eq!(modes(&flight), before);
        assert_eq!(director(&flight).reference, Some(reference));
        assert_eq!(director(&flight).kept_bank_deg, Some(-15.0));
    }
}

/// The bank that roll hold keeps has its limits after this as after its key.
#[test]
fn a_steep_bank_is_not_kept() {
    let mut flight = engaged(given::cruise(), &[]);
    let steep = Motion {
        bank_deg: 40.0,
        ..TAKEN
    };
    steer(&mut flight, steep);
    let to_deg = FIRST.banks.roll_hold.to_deg;
    assert_eq!(director(&flight).kept_bank_deg, Some(to_deg));
}

#[test]
fn a_heading_and_a_course_lead_back_after_the_button_is_let_go() {
    for (key, mode) in [
        (Key::Heading, Lateral::Heading),
        (Key::Navigation, Lateral::Gps),
    ] {
        let mut flight = engaged(given::along_plan(0.0), &[key]);
        hold(&mut flight, true);
        given::moves(&mut flight.inputs, TAKEN);
        flight.step();
        // The command bars go on showing the way.
        let asked_deg = director(&flight).commands.unwrap().roll_deg;
        assert!(asked_deg.abs() < 1.0, "{asked_deg}");
        hold(&mut flight, false);
        assert_eq!(modes(&flight).0, mode);
    }
}

/// The nose goes on being led along the path to the runway.
#[test]
fn on_a_glide_slope_or_a_glidepath_the_director_does_not_go_with_the_aircraft() {
    for (inputs, mode) in [
        (given::by_localizer(0.0, 0.0), Vertical::Glideslope),
        (given::by_glidepath(0.0), Vertical::Glidepath),
    ] {
        let mut flight = engaged(inputs, &[Key::Approach]);
        assert_eq!(modes(&flight).1, mode);
        hold(&mut flight, true);
        given::moves(&mut flight.inputs, TAKEN);
        for _ in 0..200 {
            flight.step();
        }
        let asked_deg = director(&flight).commands.unwrap().pitch_deg;
        assert!(asked_deg < 0.0, "{asked_deg}");
        hold(&mut flight, false);
        assert_eq!(modes(&flight).1, mode);
    }
}

/// Section 7.4, "Vertical Speed Mode" and "Flight Level Change Mode": an altitude that is reached
/// on the way stays the one that is held, until the button is pressed once more.
#[test]
fn an_altitude_that_is_reached_by_hand_is_kept_until_the_button_is_pressed_again() {
    for key in [Key::VerticalSpeed, Key::Airspeed] {
        let mut flight = engaged(given::climbing(300.0, 700.0), &[key]);
        let selected_ft = flight.inputs.selected.altitude_ft.unwrap();
        hold(&mut flight, true);
        for (altitude_ft, climb_fpm) in [
            (selected_ft - 60.0, 700.0),
            (selected_ft, 700.0),
            (selected_ft + 140.0, 0.0),
        ] {
            let motion = Motion {
                altitude_ft,
                climb_fpm,
                ..TAKEN
            };
            given::moves(&mut flight.inputs, motion);
            flight.step();
        }
        hold(&mut flight, false);
        let held = |flight: &Flight| (modes(flight).1, director(flight).reference);
        let kept = Some(Reference::Altitude(selected_ft));
        assert_eq!(held(&flight), (Vertical::Altitude, kept));
        hold(&mut flight, true);
        hold(&mut flight, false);
        let present = Some(Reference::Altitude(selected_ft + 140.0));
        assert_eq!(held(&flight), (Vertical::Altitude, present));
    }
}

#[test]
fn the_button_turns_on_a_director_that_is_off() {
    let mut flight = Flight::of(fitted());
    assert_eq!(flight.shown().director, None);
    steer(&mut flight, TAKEN);
    assert_eq!(modes(&flight), (Lateral::Roll, Vertical::Pitch));
    assert_eq!(director(&flight).reference, Some(Reference::Pitch(6.0)));
    assert!(!flight.shown().is_engaged);
}

/// Section 7.4, "Go Around Mode".
#[test]
fn the_button_ends_a_go_around_for_both_axes() {
    for is_one_mode in [false, true] {
        let mut of = fitted();
        of.rules.go_around.is_one_mode = is_one_mode;
        let mut flight = Flight::of(of);
        flight.press(Key::Autopilot).unwrap();
        flight.press(Key::TakeoffGoAround).unwrap();
        hold(&mut flight, true);
        assert_eq!(modes(&flight), (Lateral::Roll, Vertical::Pitch));
    }
}

/// Section 8.11: the button keeps the envelope protection away while it is held, and does not
/// switch it off however long that is.
#[test]
fn the_envelope_protection_waits_while_the_button_is_held() {
    let mut flight = Flight::of(fitted());
    let steep = Motion {
        bank_deg: 50.0,
        ..TAKEN
    };
    given::moves(&mut flight.inputs, steep);
    flight.step();
    let pushes = |flight: &Flight| flight.shown().protection.push != EnvelopePush::default();
    assert!(pushes(&flight));
    hold(&mut flight, true);
    for _ in 0..600 {
        assert!(!pushes(&flight));
        flight.step();
    }
    hold(&mut flight, false);
    assert!(pushes(&flight) && flight.shown().protection.is_on);
}

#[test]
fn a_button_that_is_not_fitted_does_nothing() {
    let mut flight = Flight::of(FIRST);
    flight.press(Key::Autopilot).unwrap();
    let before = flight.shown().director.unwrap().reference;
    steer(&mut flight, TAKEN);
    hold(&mut flight, true);
    assert!(!flight.shown().is_steered_by_hand);
    assert_eq!(flight.shown().director.unwrap().reference, before);
    assert!(flight.autopilot.demand().follow.is_some());
}
