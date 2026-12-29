// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use std::vec::Vec;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Lamp {
    Hear,
    Talk,
    Speaker,
}

use Lamp::{Hear, Speaker, Talk};

/// A unit without a speaker, on which one radio is heard.
fn unit(brightness: f32) -> Lamps<Lamp, 2> {
    Lamps::new([Talk, Hear], |lamp| lamp == Hear, brightness)
}

fn shares<const N: usize>(lamps: &Lamps<Lamp, N>) -> [f32; 3] {
    [Hear, Talk, Speaker].map(|lamp| lamps.brightness(lamp))
}

fn lit<const N: usize>(lamps: &Lamps<Lamp, N>) -> Vec<Lamp> {
    lamps.lit().collect()
}

#[test]
fn a_lamp_that_is_lit_has_the_brightness_of_the_unit_and_every_other_has_none() {
    let lamps = unit(0.25);
    assert_eq!(shares(&lamps), [0.25, 0.0, 0.0]);
    assert_eq!(lit(&lamps), [Hear]);
}

#[test]
fn a_test_lights_every_lamp_that_the_unit_has_in_its_order() {
    let lamps = unit(0.25).all_lit();
    assert_eq!(shares(&lamps), [0.25, 0.25, 0.0]);
    assert_eq!(lit(&lamps), [Talk, Hear]);
}

#[test]
fn no_lamp_gives_light_without_power() {
    for lamps in [unit(1.0).dark(), unit(1.0).all_lit().dark()] {
        assert_eq!(shares(&lamps), [0.0; 3]);
        assert_eq!(lit(&lamps), []);
    }
}

#[test]
fn a_brightness_outside_of_its_range_is_the_nearer_end_and_one_that_is_no_number_is_dark() {
    for (told, expected) in [
        (1.5, 1.0),
        (-0.5, 0.0),
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (f32::NEG_INFINITY, 0.0),
    ] {
        assert_eq!(shares(&unit(told)), [expected, 0.0, 0.0], "{told}");
    }
}

#[test]
fn a_flashing_lamp_is_lit_in_the_first_half_of_each_period() {
    let second = Duration::from_secs(1);
    for (millis, expected) in [
        (0, true),
        (499, true),
        (500, false),
        (999, false),
        (1_000, true),
        (3_600_250, true),
        (3_600_750, false),
    ] {
        let so_long = Duration::from_millis(millis);
        assert_eq!(flashes(so_long, second), expected, "after {millis} ms");
    }
    assert!(!flashes(Duration::from_millis(250), second / 2));
    assert!(flashes(second, Duration::ZERO));
}
