// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the director does in a glide without the engine.

use super::{Autopilot, Situation};
use crate::keys::Glide;
use crate::modes::{Lateral, Vertical};

impl Autopilot {
    /// Goes on with a glide as the deck says.
    pub(super) fn glide(&mut self, glide: Glide, situation: &Situation<'_>) {
        match glide {
            Glide::Begins {
                along_plan,
                airspeed_kt,
            } => self.begin_glide(along_plan, airspeed_kt, situation),
            Glide::Engages => self.engage_for_glide(situation),
            Glide::Ends { leaves_course } => self.end_glide(leaves_course, situation),
        }
    }

    /// Turns the director to a glide, whatever it flew or was armed for. No altitude is
    /// waited for, though a mode that holds a speed waits for the selected one otherwise: to
    /// level off without an engine ends in a stall.
    fn begin_glide(&mut self, along_plan: bool, airspeed_kt: f64, situation: &Situation<'_>) {
        let Some(state) = situation.state() else {
            return;
        };
        self.turn_on(&state);
        self.clear_modes();
        if along_plan {
            self.capture_as_lateral(Lateral::Gps);
        } else {
            self.capture_as_lateral(Lateral::Roll);
            self.reference.roll_deg = 0.0;
        }
        let speeds = situation.of.ranges.airspeed_kt;
        self.reference.ias_kt = airspeed_kt.max(speeds.least).min(speeds.greatest);
        self.capture_as_vertical(Vertical::Glide);
    }

    /// Couples the servos to the glide, if they can be.
    fn engage_for_glide(&mut self, situation: &Situation<'_>) {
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
    fn end_glide(&mut self, leaves_course: bool, situation: &Situation<'_>) {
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
