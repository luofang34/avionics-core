// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The heading that the crew has selected, and which way the aircraft turns to it.
//!
//! The guide 190-02472-00 Rev. G has the aircraft turn the way the bug was moved, even by more than
//! half a circle ("Changing the Selected Heading"). It says nothing of an aircraft that itself
//! turns away from the bug under another mode. That is assumed here to give no long way round.

use avionics_base::earth::wrap_180;
use libm::round;
use serde::{Deserialize, Serialize};

use crate::inputs::Selected;

/// A turn past this goes the other way round, degrees.
const REVERSAL_DEG: f64 = 330.0;
const HALF_CIRCLE_DEG: f64 = 180.0;
/// The aircraft swings by less than this while it flies straight, degrees. The crew that turns the
/// bug past half a circle is not to lose its way round because of that.
const SWING_DEG: f64 = 5.0;

/// Which way round the selected heading is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub(super) struct WayRound {
    /// The turn that was left at the last step, degrees.
    left_deg: f64,
    /// More than half a circle is meant: the crew has turned the bug that far, or the aircraft
    /// follows the bug and has swung away from it.
    is_long: bool,
}

impl WayRound {
    /// The turn that is left from `now_deg` to the bug. It stays on its side while the aircraft
    /// `follows` the bug, and while the crew turns that. Where the aircraft has turned away under
    /// another mode it is the shorter one.
    pub(super) fn turn_left_deg(
        &mut self,
        selected: &Selected,
        now_deg: f64,
        follows: bool,
    ) -> f64 {
        let given_deg = selected.heading_turn_deg;
        let short_deg = wrap_180(selected.heading_deg - now_deg);
        let same_side_deg = short_deg + 360.0 * round((given_deg - short_deg) / 360.0);
        let is_past_half = |turn_deg: f64| turn_deg.abs() > HALF_CIRCLE_DEG;
        if given_deg != self.left_deg {
            // The crew has turned the bug.
            let farther = given_deg.abs() > self.left_deg.abs();
            self.is_long = is_past_half(given_deg) && (self.is_long || farther);
        }
        let was_carried = if follows {
            is_past_half(given_deg)
        } else {
            same_side_deg.abs() > HALF_CIRCLE_DEG + SWING_DEG
        };
        let turns_back = same_side_deg.abs() > REVERSAL_DEG || (was_carried && !self.is_long);
        let turn_deg = if turns_back { short_deg } else { same_side_deg };
        self.is_long = turn_deg.abs() > HALF_CIRCLE_DEG - SWING_DEG
            && (self.is_long || (follows && is_past_half(turn_deg)));
        if turn_deg.is_finite() {
            self.left_deg = turn_deg;
        }
        turn_deg
    }
}
