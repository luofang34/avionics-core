// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The heading that the crew has selected, and which way the aircraft turns to it.

use avionics_base::earth::wrap_180;
use libm::round;

use crate::inputs::Selected;

/// A turn past this goes the other way round, degrees.
const REVERSAL_DEG: f64 = 330.0;

impl Selected {
    /// The turn that is left from `now_deg`, on the side on which the aircraft turns already.
    pub(super) fn turn_left_deg(&self, now_deg: f64) -> f64 {
        let short = wrap_180(self.heading_deg - now_deg);
        let turn = short + 360.0 * round((self.heading_turn_deg - short) / 360.0);
        if turn.abs() > REVERSAL_DEG {
            short
        } else {
            turn
        }
    }
}
