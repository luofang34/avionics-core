// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How long the servos have pushed of late.

use core::time::Duration;

use avionics_base::time::STEP;
use serde::{Deserialize, Serialize};

const WORDS: usize = 16;

/// How far it looks back at most: one bit for each step.
pub(super) const LONGEST: Duration = STEP.saturating_mul(WORDS as u32 * u64::BITS);

/// In which of the last steps the servos pushed. The lowest bit of the first word is the last
/// step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(super) struct Window([u64; WORDS]);

impl Window {
    /// Goes on by a step, in which they pushed or not.
    pub(super) fn step(&mut self, pushed: bool) {
        let mut carried = u64::from(pushed);
        for word in &mut self.0 {
            let oldest = *word >> 63;
            *word = (*word << 1) | carried;
            carried = oldest;
        }
    }

    /// For how long they have pushed in all, in the time `within` before now.
    pub(super) fn pushed(&self, within: Duration) -> Duration {
        let mut steps = within
            .as_micros()
            .checked_div(STEP.as_micros())
            .unwrap_or(0);
        let mut pushed: u32 = 0;
        for word in self.0 {
            let of_word = u32::try_from(steps).unwrap_or(u32::MAX).min(u64::BITS);
            // The bits of the steps that are farther back are shifted out.
            let near = word.checked_shl(u64::BITS.saturating_sub(of_word));
            pushed = pushed.saturating_add(near.unwrap_or(0).count_ones());
            steps = steps.saturating_sub(u128::from(of_word));
        }
        STEP.saturating_mul(pushed)
    }

    /// Forgets all of it.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests;
