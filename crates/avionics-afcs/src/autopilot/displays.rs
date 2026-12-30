// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What goes with a display that goes dark.

use serde::{Deserialize, Serialize};

use super::{Autopilot, Situation};

/// How the displays were at the last step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(super) struct DisplaysSeen {
    /// None showed the flight instruments.
    are_dark: bool,
    /// The one that they belong to showed nothing.
    is_flight_dark: bool,
    /// One showed the pictures of both.
    are_shared: bool,
    /// One has just gone dark, with another one that shows its picture.
    has_lost_one: bool,
}

impl Autopilot {
    /// Lets go when a display goes dark. The autopilot can be engaged again, though that stays so.
    pub(super) fn look_at_displays(&mut self, situation: &Situation<'_>) {
        let was = self.displays;
        let is_lost = situation.is_dark && !was.are_dark;
        let is_flight_lost = situation.is_flight_dark && !was.is_flight_dark;
        let is_other_dark = situation.is_flight_dark != was.is_flight_dark;
        self.displays = DisplaysSeen {
            are_dark: situation.is_dark,
            is_flight_dark: situation.is_flight_dark,
            are_shared: situation.are_shared,
            has_lost_one: situation.are_shared && (!was.are_shared || is_other_dark),
        };
        let lets_go = situation.of.rules.disconnects_with_flight_display && is_flight_lost;
        if self.engaged && (is_lost || lets_go) {
            self.drop_out();
        }
        // Without any display there is nobody to be directed.
        if is_lost {
            self.turn_off();
        }
    }

    /// The display that has just gone dark takes the descent with it.
    pub(super) fn descent_ends_with_display(&self, situation: &Situation<'_>) -> bool {
        let is_direct = situation.descent_path().is_some_and(|path| path.is_direct);
        situation.of.rules.descent.ends_with_display && self.displays.has_lost_one && !is_direct
    }
}
