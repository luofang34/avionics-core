// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The names of the controls.

use std::collections::BTreeSet;
use std::string::{String, ToString};
use std::vec::Vec;

use super::control::all;
use crate::{Control, Direction, Key, Part, Ring, TwoRings, Way};

/// Every control in every way, built so or not.
fn parts() -> impl Iterator<Item = Part> {
    let ways = [Way::Press, Way::Turn]
        .into_iter()
        .chain(Direction::ALL.map(Way::Tilt));
    let controls = all().into_iter().chain([Control::Other(200)]);
    controls.flat_map(move |control| ways.clone().map(move |way| Part { control, way }))
}

#[test]
fn every_part_has_a_name_of_its_own() {
    let names: BTreeSet<String> = parts().map(|part| part.to_string()).collect();
    assert_eq!(names.len(), parts().count());
    for name in &names {
        let is_plain = |it: char| it.is_ascii_lowercase() || it.is_ascii_digit() || it == '_';
        assert!(name.chars().all(is_plain), "{name}");
    }
}

/// The names of the keys, in the order of their numbers.
const KEYS: &str = "
    nav_volume com_volume nav_transfer com_transfer heading stick direct_to flight_plan menu
    procedures enter clear back middle nearest selected_altitude autopilot director heading_mode
    nav_mode approach_mode altitude_mode vertical_speed_mode vertical_nav_mode airspeed_mode back_course_mode nose_up
    nose_down nose_wheel yaw_damper track_mode level mic_com1 mic_com2 mic_com3 hear_com1 hear_com2 hear_com3
    hear_nav1 hear_nav2 hear_dme hear_adf hear_auxiliary marker marker_sensitivity speaker address
    intercom_pilot intercom_copilot intercom_passengers telephone music1 music2 play squelch
    com_swap backup";

/// These are in models of cockpits. A new control gets a new name, and none is changed.
#[test]
fn no_name_is_changed() {
    let knob = |ring| Control::Knob(TwoRings::SettingAndCourse, ring);
    for (control, way, name) in [
        (Control::Softkey(12), Way::Press, "softkey_12"),
        (Control::Key(Key::DirectTo), Way::Press, "direct_to"),
        (Control::Key(Key::MicCom1), Way::Press, "mic_com1"),
        (Control::Key(Key::Heading), Way::Turn, "heading"),
        (Control::Key(Key::Heading), Way::Press, "heading_push"),
        (Control::Key(Key::NoseWheel), Way::Turn, "nose_wheel"),
        (Control::Key(Key::Middle), Way::Turn, "middle"),
        (Control::Key(Key::Middle), Way::Press, "middle_push"),
        (
            Control::Key(Key::SelectedAltitude),
            Way::Turn,
            "selected_altitude",
        ),
        (
            Control::Key(Key::SelectedAltitude),
            Way::Press,
            "selected_altitude_push",
        ),
        (Control::Key(Key::Stick), Way::Turn, "stick"),
        (
            Control::Key(Key::Stick),
            Way::Tilt(Direction::UpLeft),
            "stick_up_left",
        ),
        (knob(Ring::Large), Way::Turn, "setting_and_course_large"),
        (knob(Ring::Small), Way::Turn, "setting_and_course_small"),
        (knob(Ring::Small), Way::Press, "setting_and_course_push"),
    ] {
        assert_eq!(Part { control, way }.to_string(), name);
    }
    let keys: Vec<&str> = Key::ALL.iter().map(|key| key.name()).collect();
    assert_eq!(keys, KEYS.split_whitespace().collect::<Vec<_>>());
    let knobs = TwoRings::ALL.map(TwoRings::name);
    let names = "nav com setting_and_course altitude pages left audio";
    assert_eq!(knobs.to_vec(), names.split(' ').collect::<Vec<_>>());
}
