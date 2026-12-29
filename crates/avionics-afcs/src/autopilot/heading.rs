// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The heading that the crew has selected, and which way the aircraft turns to it.

use libm::round;

use avionics_base::earth::wrap_180;

/// A turn past this goes the other way round, degrees.
const REVERSAL_DEG: f64 = 330.0;

/// The heading that the crew has selected, or the track in track mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectedHeading {
    /// Degrees magnetic.
    pub deg: f64,
    /// The turn that is left to it, degrees, right positive. It passes 180 where the crew has
    /// turned the bug that far.
    pub turn_deg: f64,
}

impl SelectedHeading {
    /// The turn that is left from `now_deg`, on the side on which the aircraft turns already.
    pub(super) fn turn_left_deg(self, now_deg: f64) -> f64 {
        let short = wrap_180(self.deg - now_deg);
        let turn = short + 360.0 * round((self.turn_deg - short) / 360.0);
        if turn.abs() > REVERSAL_DEG {
            short
        } else {
            turn
        }
    }
}
