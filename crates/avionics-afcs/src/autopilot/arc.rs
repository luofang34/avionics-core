// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What an arc of the plan keeps waiting.

use super::{Autopilot, Situation};
use crate::modes::Lateral;

impl Autopilot {
    /// The course that is `armed` is not captured on the arc that is the active leg, however near
    /// it is.
    pub(super) fn waits_for_arc(&self, armed: Lateral, situation: &Situation<'_>) -> bool {
        let is_flown = self.lateral == Lateral::Gps && situation.plan.arc.is_some();
        match armed {
            Lateral::Localizer | Lateral::VorApproach => {
                is_flown && situation.of.rules.arc.is_flown_out
            }
            _ => false,
        }
    }
}
