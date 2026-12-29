// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use cockpit_link::{Control, Key, Part, Place, Way};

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
