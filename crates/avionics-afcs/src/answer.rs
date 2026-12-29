// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot gives back.

use avionics_base::cause::Cause;
use avionics_base::memory::List;

/// How many causes can hold at once: a disconnection of the autopilot and one of the yaw damper,
/// a lost mode of each axis, the airspeed, the aircraft being levelled, the effort of two servos,
/// four servos that have failed, the trim switch, the system, the test, and a descent that waits.
pub const CAUSES: usize = 16;

/// What holds now and concerns the crew. One that is not in it any more has ended.
pub type Causes = List<Cause, CAUSES>;

/// What the deck does after a step, a key or an event.
#[derive(Debug, Clone, PartialEq, Default)]
#[must_use = "the deck has to do what it says"]
pub struct Answer {
    /// The turn that is left to the selected heading, to the right above zero. The deck keeps it
    /// and gives it back in [`Selected`](crate::inputs::Selected). None: it stays as it is.
    pub heading_turn_deg: Option<f64>,
    /// The crew goes around on an approach: the plan is to go on with the missed approach.
    pub fly_missed: bool,
    /// Every cause that holds now.
    pub causes: Causes,
}

#[cfg(test)]
mod tests;
