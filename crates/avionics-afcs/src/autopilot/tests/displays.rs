// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a display that goes dark takes away.

use super::flight::Flight;
use crate::inputs::Displays;
use crate::installation::Installation;
use crate::installation::tests::decks::FIRST;
use crate::keys::Key;
use crate::modes::Lateral;

const FLIGHT_DARK: Displays = Displays::Shared {
    flight_is_dark: true,
};
const OTHER_DARK: Displays = Displays::Shared {
    flight_is_dark: false,
};

/// An aircraft that flies a heading with everything engaged.
fn engaged(disconnects: bool) -> Flight {
    let mut of: Installation = FIRST;
    of.fitted.yaw_damper = true;
    of.rules.disconnects_with_flight_display = disconnects;
    let mut flight = Flight::of(of);
    flight.press(Key::Autopilot).unwrap();
    flight.press(Key::Heading).unwrap();
    flight
}

fn see(flight: &mut Flight, displays: Displays) {
    flight.inputs.units.displays = displays;
    flight.step();
}

/// Whether it is engaged, and what the director flies.
fn flown(flight: &Flight) -> (bool, Option<Lateral>) {
    let shown = flight.shown();
    let director = shown.director.map(|director| director.lateral);
    (shown.is_engaged, director)
}

#[test]
fn the_flight_display_takes_the_autopilot_with_it_where_the_rules_say_so() {
    for disconnects in [false, true] {
        let mut flight = engaged(disconnects);
        see(&mut flight, FLIGHT_DARK);
        assert_eq!(flown(&flight), (!disconnects, Some(Lateral::Heading)));
        assert!(flight.shown().is_yaw_damped);
        let told = flight.shown().disconnected;
        assert_eq!(told.map(|told| told.by_itself), disconnects.then_some(true));
    }
}

#[test]
fn the_other_display_takes_nothing_with_it() {
    for disconnects in [false, true] {
        let mut flight = engaged(disconnects);
        see(&mut flight, OTHER_DARK);
        assert_eq!(flown(&flight), (true, Some(Lateral::Heading)));
    }
}

#[test]
fn without_any_display_the_director_goes_off_too() {
    for disconnects in [false, true] {
        let mut flight = engaged(disconnects);
        see(&mut flight, Displays::Dark);
        assert_eq!(flown(&flight), (false, None));
        assert!(flight.shown().is_yaw_damped);
    }
}

/// It lets go at the moment of the failure, and not for as long as that lasts.
#[test]
fn beside_a_dark_display_it_can_be_engaged_again() {
    let mut flight = engaged(true);
    for displays in [FLIGHT_DARK, Displays::Dark] {
        see(&mut flight, displays);
        assert!(!flight.shown().is_engaged, "{displays:?}");
        flight.press(Key::Autopilot).unwrap();
        flight.step();
        assert!(flight.shown().is_engaged, "{displays:?}");
    }
    // The other display is back, and the one with the flight instruments has been dark all along.
    see(&mut flight, FLIGHT_DARK);
    assert!(flight.shown().is_engaged);
    see(&mut flight, Displays::Own);
    see(&mut flight, FLIGHT_DARK);
    assert!(!flight.shown().is_engaged);
}
