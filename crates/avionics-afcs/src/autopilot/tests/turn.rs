// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The turn to the selected heading, which a deck keeps between two steps.

use avionics_base::command::carry_out;
use avionics_base::step::Clock;
use avionics_base::time::STEP;

use super::super::Autopilot;
use super::given::{self, NOW, cruise};
use crate::inputs::{Given, Inputs};
use crate::installation::tests::decks::FIRST;
use crate::keys::Key;
use crate::modes::Lateral;

/// The turn that is given back in each of three steps with the wings level, where a deck writes
/// `spoil` into what is read in the second.
fn turns_deg(spoil: fn(&mut Inputs)) -> [Option<f64>; 3] {
    let mut autopilot = Autopilot::tested(FIRST.checked().unwrap());
    let mut inputs = cruise();
    let given = Given {
        now: NOW,
        inputs: &inputs,
    };
    let _answer = carry_out(&mut autopilot, &Key::Autopilot, &given).unwrap();
    inputs.selected.heading_deg += 40.0;
    let mut clock = Clock::new();
    let mut now = NOW;
    [false, true, false].map(|is_spoilt| {
        now = now.after(STEP);
        let mut read = given::read_anew(&inputs, now);
        if is_spoilt {
            spoil(&mut read);
        }
        let answer = autopilot.step(&clock.tick(now).unwrap(), &read);
        // As a deck does it: without an answer the turn stays as it is.
        let kept_deg = &mut inputs.selected.heading_turn_deg;
        *kept_deg = answer.heading_turn_deg.unwrap_or(*kept_deg);
        let shown = autopilot.shown();
        assert!(shown.is_engaged && !shown.servos.has_system_failed);
        assert_eq!(shown.director.unwrap().lateral, Lateral::Roll);
        answer.heading_turn_deg
    })
}

/// No command comes from a heading that no mode follows, so nothing else stops the turn: a deck
/// that kept one that is no number would give it back for ever.
#[test]
fn a_turn_that_is_no_number_is_not_given_back() {
    let spoilt: [fn(&mut Inputs); 3] = [
        |read| read.selected.heading_turn_deg = f64::NAN,
        |read| read.selected.heading_deg = f64::NAN,
        |read| read.selected.heading_deg = f64::INFINITY,
    ];
    for spoil in spoilt {
        assert_eq!(turns_deg(spoil), [Some(40.0), None, Some(40.0)]);
    }
}
