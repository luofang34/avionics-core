// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the director does in a glide without the engine.

use super::{Afcs, Lateral, Situation, Vertical};

/// How such a glide is flown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlideModes {
    /// Along the plan of the navigator, else straight on with level wings.
    pub along_plan: bool,
    /// The airspeed of the best glide, knots.
    pub ias_kt: f64,
}

impl Afcs {
    /// Turns the director to a glide, whatever it flew or was armed for. No altitude is
    /// waited for, though a mode that holds a speed waits for the selected one otherwise: to
    /// level off without an engine ends in a stall.
    pub fn begin_glide(&mut self, modes: GlideModes, situation: &Situation<'_>) {
        let Some(state) = situation.state() else {
            return;
        };
        self.turn_on(&state);
        self.clear_modes();
        if modes.along_plan {
            self.capture_as_lateral(Lateral::Gps);
        } else {
            self.capture_as_lateral(Lateral::Roll);
            self.reference.roll_deg = 0.0;
        }
        let [slowest, fastest] = situation.limits.speed_kt;
        self.reference.ias_kt = modes.ias_kt.max(slowest).min(fastest);
        self.capture_as_vertical(Vertical::Glide);
    }

    /// Couples the servos to the glide, if they can be.
    pub fn engage_for_glide(&mut self, situation: &Situation<'_>) {
        if self.engaged {
            return;
        }
        if let Some(state) = situation.state().filter(|state| state.air.is_some()) {
            self.engage(situation, &state).ok();
        }
    }

    /// Goes on without the glide. The speed is held on, now toward the selected altitude. The
    /// satellite course is left for the bank there is, unless it is one the crew has just
    /// chosen and not `leaves_course`.
    pub fn end_glide(&mut self, leaves_course: bool, situation: &Situation<'_>) {
        let Some(state) = situation.state() else {
            return;
        };
        if self.vertical == Vertical::Glide {
            self.capture_as_vertical(Vertical::Airspeed);
            self.arm_altitude(situation, &state);
        }
        if leaves_course && self.lateral == Lateral::Gps {
            self.select_lateral(Lateral::Roll, &state);
        }
    }
}
