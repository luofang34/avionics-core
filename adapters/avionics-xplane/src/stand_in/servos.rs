// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The aircraft of a stand-in while somebody holds the servos of its autopilot. That right and nose
//! up are above zero is assumed here as it is where they are written.

use super::{LEVEL_DEG, StandIn};
use crate::datarefs::PITCH_TRIM;
use crate::datarefs::servos::{OVERRIDE, PLACES};

/// How fast it turns with the whole of a control, degrees a second.
const ROLLS: f64 = 60.0;
const PITCHES: f64 = 20.0;
/// How much of that the nose loses for each degree that it is away from where the aircraft flies
/// level. So the elevator has to hold it there, or the trim.
const STEADIES: f64 = 0.4;

/// How long it takes to turn as fast as a control asks for, seconds.
const HEAVY_S: f64 = 0.3;

impl StandIn {
    /// Turns for `dt_s` as its servos and its trim have it, if somebody holds the servos.
    pub(super) fn follow_the_servos(&mut self, dt_s: f64) {
        if self.get(OVERRIDE) == 0.0 {
            self.rates = [0.0; 2];
            return;
        }
        let [aileron, elevator] = PLACES.map(|path| f64::from(self.get(path)));
        let trim = f64::from(self.get(PITCH_TRIM));
        let steadies = STEADIES * (self.pitch_deg - LEVEL_DEG);
        let comes_to = [ROLLS * aileron, PITCHES * (elevator + trim) - steadies];
        for (rate, comes_to) in self.rates.iter_mut().zip(comes_to) {
            *rate += (comes_to - *rate) * (dt_s / HEAVY_S).min(1.0);
        }
        let [rolls, pitches] = self.rates;
        self.roll_deg += rolls * dt_s;
        self.pitch_deg += pitches * dt_s;
    }
}
