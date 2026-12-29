// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When the envelope protection levels the aircraft.

use avionics_base::time::STEP;

use super::flight::Flight;
use super::given;
use crate::installation::Installation;
use crate::installation::tests::decks::FIRST;
use crate::modes::Lateral;

/// The pilot holds a bank too steep for longer than the servos push for. Whether the aircraft is
/// levelled then.
fn is_levelled(of: Installation, knows_height: bool) -> bool {
    let mut flight = Flight::of(of);
    given::banks(&mut flight.inputs, 50.0);
    if !knows_height {
        flight.inputs.above_ground = None;
    }
    let pushes_for = of.stability.unwrap().level.after;
    let mut held_for = STEP;
    while held_for < pushes_for {
        flight.step();
        assert!(flight.autopilot.demand().push.roll.is_some());
        assert!(!flight.shown().is_engaged);
        held_for += STEP;
    }
    for _ in 0..3 {
        flight.step();
    }
    let shown = flight.shown();
    let levels = |director: crate::shown::Director| director.lateral == Lateral::Level;
    shown.is_engaged && shown.director.is_some_and(levels)
}

#[test]
fn without_a_height_only_a_deck_whom_none_limits_is_levelled() {
    let mut anywhere = FIRST;
    anywhere.stability.as_mut().unwrap().level.heights = None;
    for (of, knows_height, levels) in [
        (FIRST, true, true),
        (FIRST, false, false),
        (anywhere, true, true),
        (anywhere, false, true),
    ] {
        let heights = of.stability.unwrap().level.heights;
        assert_eq!(
            is_levelled(of, knows_height),
            levels,
            "{heights:?} {knows_height}"
        );
    }
}
