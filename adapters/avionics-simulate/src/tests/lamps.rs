// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_systems::lamps::{LampColour, Lamps};
use cockpit_link::{Control, Key, Part, Place, Way};
use sim_avionics_bay::LampLight;

use crate::{Fitted, FittedLamp};

#[test]
fn a_lamp_beside_a_key_is_called_as_the_press_of_that_is() {
    for key in Key::ALL {
        let press = Part {
            control: Control::Key(*key),
            way: Way::Press,
        };
        let fitted = Fitted::new(Place::LEFT, "audio_panel", press, "A key");
        let beside = FittedLamp::beside(7, *key, "A lamp");
        assert_eq!((beside.lamp(), beside.key()), (7, Some(*key)));
        let (lamp, control) = (beside.on("audio_panel"), fitted.control());
        assert_eq!((&lamp.unit, &lamp.name), (&control.unit, &control.name));
        assert_eq!(lamp.label, "A lamp");
    }
}

#[test]
fn a_lamp_that_is_beside_no_key_has_a_name_of_its_own() {
    let lens = FittedLamp::called(7, "marker_outer", "Outer marker lamp");
    assert_eq!((lens.lamp(), lens.key()), (7, None));
    let lamp = lens.on("audio_panel");
    assert_eq!(lamp.id(), "audio_panel.marker_outer");
    assert_eq!(lamp.label, "Outer marker lamp");
}

/// Of three lamps the first is dark, the second white and the third blue.
#[test]
fn a_lamp_shines_in_the_cockpit_in_the_colour_and_as_bright_as_the_deck_says() {
    let colour = |lamp| {
        if lamp == 2 {
            LampColour::Blue
        } else {
            LampColour::White
        }
    };
    let lamps = Lamps::new([0, 1, 2], |lamp| lamp > 0, 0.5).coloured(colour);
    let light = |lamp| FittedLamp::called(lamp, "lamp", "A lamp").light(&lamps);

    assert_eq!(light(0), LampLight::white(0.0));
    assert_eq!(light(1), LampLight::white(0.5));
    let [red, green, blue] = light(2).emission();
    assert_eq!(blue, 0.5);
    assert!(red < blue / 2.0 && green < blue / 2.0, "{red} {green}");
    // The unit has no such lamp.
    assert_eq!(light(3), LampLight::white(0.0));
}

/// As the simulator is told after each step: nothing of the step before stays with a lamp.
#[test]
fn a_lamp_that_changes_or_flashes_is_told_with_its_colour_each_time() {
    let fitted = FittedLamp::called(0, "lamp", "A lamp");
    let light = |is_lit, colour| {
        let lamps = Lamps::new([0], |_| is_lit, 0.5).coloured(|_| colour);
        fitted.light(&lamps)
    };
    let blue = light(true, LampColour::Blue);
    let white = light(true, LampColour::White);
    assert_eq!((white, blue.brightness), (LampLight::white(0.5), 0.5));
    assert_ne!(blue.colour, white.colour);

    let between_flashes = light(false, LampColour::Blue);
    assert_eq!(between_flashes.colour, blue.colour);
    assert_eq!(between_flashes.emission(), [0.0; 3]);
}
