// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use super::*;

#[test]
fn each_vertical_mode_is_told_from_every_other() {
    for (nth, mode) in Vertical::ALL.into_iter().enumerate() {
        let alone = VerticalModes::NONE.and(mode);
        let has = Vertical::ALL.map(|other| alone.has(other));
        let only = core::array::from_fn(|other| other == nth);
        assert_eq!(has, only, "{mode:?}");
        assert!(VerticalModes::ALL.has(mode) && !VerticalModes::NONE.has(mode));
    }
    let every = Vertical::ALL
        .into_iter()
        .fold(VerticalModes::NONE, VerticalModes::and);
    assert_eq!(every, VerticalModes::ALL);
}
