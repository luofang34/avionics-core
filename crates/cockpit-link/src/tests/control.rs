// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The numbers of the controls.

use std::collections::BTreeMap;

use super::*;
use crate::{Control, Direction, Key, Ring, TwoRings};

/// Every control that is known here.
pub(super) fn all() -> Vec<Control> {
    let rings = [Ring::Large, Ring::Small];
    let knobs = TwoRings::ALL
        .into_iter()
        .flat_map(|knob| rings.map(|ring| Control::Knob(knob, ring)));
    let keys = Key::ALL.iter().map(|key| Control::Key(*key));
    (1..=31)
        .map(Control::Softkey)
        .chain(keys)
        .chain(knobs)
        .collect()
}

#[test]
fn every_control_has_a_number_of_its_own() {
    let all = all();
    let numbers: BTreeMap<u16, Control> = all.iter().map(|it| (it.number(), *it)).collect();
    assert_eq!(numbers.len(), all.len());
    for number in 0..=u16::MAX {
        let expected = numbers.get(&number).copied();
        let control = Control::of(number);
        assert_eq!(control, expected.unwrap_or(Control::Other(number)));
        assert_eq!(control.number(), number);
    }
}

/// These are in plugins that people have copied into a simulator. A new control gets a new number,
/// and the sum changes by it alone.
#[test]
fn no_number_is_moved() {
    for (control, number) in [
        (Control::Key(Key::NavVolume), 32),
        (Control::Key(Key::Back), 44),
        (Control::Key(Key::Middle), 45),
        (Control::Key(Key::Nearest), 46),
        (Control::Key(Key::SelectedAltitude), 47),
        (Control::Knob(TwoRings::Nav, Ring::Large), 64),
        (Control::Knob(TwoRings::Audio, Ring::Small), 77),
        (Control::Key(Key::Autopilot), 96),
        (Control::Key(Key::YawDamper), 109),
        (Control::Key(Key::TrackMode), 110),
        (Control::Key(Key::Level), 111),
        (Control::Key(Key::MicCom1), 128),
        (Control::Key(Key::Backup), 152),
    ] {
        assert_eq!(control.number(), number);
    }
    let sum = |from, to| (from..=to).sum::<u32>();
    let expected = sum(1, 31) + sum(32, 47) + sum(64, 77) + sum(96, 111) + sum(128, 152);
    let numbers = all().into_iter().map(|it| u32::from(it.number()));
    assert_eq!(numbers.sum::<u32>(), expected);
}

#[test]
fn a_stick_has_eight_sides() {
    for (number, direction) in (0_u8..).zip(Direction::ALL) {
        assert_eq!(direction.number(), number);
        assert_eq!(Direction::of(number), Some(direction));
    }
    assert_eq!(Direction::of(8), None);
}
