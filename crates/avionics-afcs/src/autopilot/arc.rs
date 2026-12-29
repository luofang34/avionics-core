// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! An arc of the plan: what waits for its end, and what becomes of one that the crew has left.

use super::{Autopilot, Situation};
use crate::modes::Lateral;

impl Autopilot {
    /// The course that is `armed` is not captured on the arc that is the active leg, however near
    /// it is.
    pub(super) fn waits_for_arc(&self, armed: Lateral, situation: &Situation<'_>) -> bool {
        let Some(arc) = situation.plan.arc else {
            return false;
        };
        match armed {
            Lateral::Gps => self.arc_left == Some(arc),
            Lateral::Localizer | Lateral::VorApproach => {
                self.lateral == Lateral::Gps && situation.of.rules.arc.is_flown_out
            }
            _ => false,
        }
    }

    /// Remembers the arc that the crew has left by a key, which took them from the mode `was` to a
    /// heading or a bank of their own.
    pub(super) fn leave_arc(&mut self, was: Lateral, situation: &Situation<'_>) {
        let is_left = was == Lateral::Gps && !self.lateral.navigates();
        let left = situation.plan.arc;
        if is_left && left.is_some() && situation.of.rules.arc.ends_when_left {
            self.arc_left = left;
        }
    }
}
