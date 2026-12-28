// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Every key around the displays has its command, once.

use std::collections::BTreeSet;

use super::*;

fn every() -> Commands {
    Commands::chosen(None, &[]).unwrap()
}

/// The names of a display without what they begin with.
fn short(commands: &Commands, bezel: Bezel) -> Vec<&str> {
    let all = commands.all().iter();
    all.filter_map(|command| command.name.strip_prefix(bezel.keys()))
        .collect()
}

#[test]
fn both_displays_have_the_same_keys_and_no_command_is_there_twice() {
    let commands = every();
    let names = commands.all().iter().map(|command| &command.name);
    assert_eq!(names.collect::<BTreeSet<_>>().len(), commands.all().len());
    let left = short(&commands, Bezel::Left);
    assert_eq!(left, short(&commands, Bezel::Right));
    // 12 softkeys, 14 rings with two ways, 16 keys and presses of knobs, 13 modes, 8 sides.
    assert_eq!((left.len(), commands.all().len()), (77, 155));
    for command in commands.all() {
        let bezel = Bezel::ALL
            .into_iter()
            .find(|bezel| command.name.starts_with(bezel.keys()) && command.place == bezel.place());
        assert!(bezel.is_some() || command.place == Place::AUDIO);
    }
}

#[test]
fn every_control_of_a_display_can_be_worked() {
    let commands = every();
    let works = |control, does| {
        let mut all = commands.all().iter();
        all.any(|command| (command.control, command.does) == (control, does))
    };
    for knob in [
        TwoRings::Nav,
        TwoRings::Com,
        TwoRings::SettingAndCourse,
        TwoRings::Altitude,
        TwoRings::Pages,
    ] {
        for control in [small(knob), large(knob)] {
            assert!(works(control, Does::Turn(1)) && works(control, Does::Turn(-1)));
        }
    }
    // Those from 128 on are of the audio panel, whose sound stays the simulator's.
    for key in Key::ALL.iter().filter(|key| (**key as u16) < 128) {
        let is_there = works(Control::Key(*key), Does::Press);
        // These are on units of another kind.
        let is_elsewhere = matches!(
            key,
            Key::Back
                | Key::Middle
                | Key::Nearest
                | Key::SelectedAltitude
                | Key::NoseWheel
                | Key::TrackMode
                | Key::Level
        );
        assert_eq!(is_there, !is_elsewhere, "{key:?}");
    }
    for side in Direction::ALL {
        assert!(works(Control::Key(Key::Stick), Does::Tilt(side)));
    }
    assert!(works(Control::Key(Key::Backup), Does::Press));
}

#[test]
fn a_deck_takes_only_what_it_names() {
    let commands = Commands::chosen(Some(&["softkey*", "baro_*"]), &["softkey12"]).unwrap();
    let left = short(&commands, Bezel::Left);
    assert_eq!(left.len(), 11 + 2);
    assert!(left.contains(&"softkey11") && left.contains(&"baro_down"));
    assert!(commands.all().iter().all(|command| !command.anywhere));
    let none = Commands::chosen(Some(&[]), &[]).unwrap();
    assert_eq!(none.all(), []);
    let red = Commands::chosen(Some(&["backup"]), &[]).unwrap();
    assert_eq!(red.all().len(), 1);
}

#[test]
fn a_deck_leaves_what_it_names() {
    let commands = Commands::chosen(None, &["softkey*", "nvol", "ap", "backup"]).unwrap();
    let left = short(&commands, Bezel::Left);
    assert_eq!(left.len(), 77 - 12 - 1 - 1);
    assert!(!left.contains(&"softkey1") && !left.contains(&"nvol") && !left.contains(&"ap"));
    assert!(left.contains(&"nvol_up") && left.contains(&"apr"));
    let mut all = commands.all().iter();
    assert!(all.all(|command| command.place != Place::AUDIO));
}

#[test]
fn a_word_that_names_no_key_is_refused() {
    assert_eq!(
        Commands::chosen(None, &["menu", "softkey13"]),
        Err("softkey13")
    );
    assert_eq!(Commands::chosen(Some(&["x*"]), &[]), Err("x*"));
}
