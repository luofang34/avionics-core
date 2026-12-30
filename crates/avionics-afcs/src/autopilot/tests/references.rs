// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a mode keeps that begins beyond what it can keep.

use super::flight::Flight;
use super::given;
use crate::installation::tests::decks::FIRST;
use crate::keys::Key;
use crate::shown::Reference;

/// What is kept as the mode of `key` begins, and after so many clicks of the wheel. The aircraft
/// climbs so fast, in feet a minute, and flies at this airspeed in knots with its nose so far up.
fn kept(key: Key, [vs_fpm, airspeed_kt, pitch_deg]: [f64; 3], clicks: i32) -> [Reference; 2] {
    let mut flight = Flight::of(FIRST);
    given::airs(&mut flight.inputs, [3_000.0, vs_fpm], [airspeed_kt, 0.0]);
    given::noses(&mut flight.inputs, pitch_deg);
    [key, Key::Wheel(clicks)].map(|key| {
        flight.press(key).unwrap();
        flight.shown().director.unwrap().reference.unwrap()
    })
}

/// The first click moves it by a step from the end of the range, and does not jump there.
#[test]
fn a_mode_that_begins_beyond_its_range_keeps_the_end_of_that() {
    use Reference::{Airspeed, Pitch, VerticalSpeed};
    let level = |vs_fpm| [vs_fpm, 100.0, 2.0];
    let quick = |airspeed_kt| [0.0, airspeed_kt, 2.0];
    let steep = |pitch_deg| [0.0, 100.0, pitch_deg];
    for (key, flown, clicks, expected) in [
        (
            Key::VerticalSpeed,
            level(2_640.0),
            -1,
            [2_000.0, 1_900.0].map(VerticalSpeed),
        ),
        (
            Key::VerticalSpeed,
            level(-2_640.0),
            1,
            [-2_000.0, -1_900.0].map(VerticalSpeed),
        ),
        (
            Key::VerticalSpeed,
            level(1_960.0),
            -1,
            [2_000.0, 1_900.0].map(VerticalSpeed),
        ),
        // Nose up is slower.
        (Key::Airspeed, quick(168.0), 1, [153.0, 152.0].map(Airspeed)),
        (Key::Airspeed, quick(48.0), -1, [60.0, 61.0].map(Airspeed)),
        (Key::Director, steep(27.3), -1, [20.0, 19.5].map(Pitch)),
        (Key::Director, steep(-24.0), 1, [-15.0, -14.5].map(Pitch)),
    ] {
        assert_eq!(kept(key, flown, clicks), expected, "{key:?} {flown:?}");
    }
}

/// So does the pitch that is held after a loss.
#[test]
fn a_loss_with_a_steep_nose_keeps_the_end_of_the_range() {
    let mut flight = Flight::of(FIRST);
    flight.press(Key::VerticalSpeed).unwrap();
    given::noses(&mut flight.inputs, 27.3);
    flight.inputs.air = None;
    flight.step();
    let director = flight.shown().director.unwrap();
    assert_eq!(director.reference, Some(Reference::Pitch(20.0)));
}
