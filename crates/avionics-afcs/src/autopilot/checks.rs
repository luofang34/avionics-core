// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot checks of its servos and of the trim switch.

use avionics_base::step::{Held, Tick, Timer};
use serde::{Deserialize, Serialize};

use super::Autopilot;
use super::situation::Servos;
use crate::inputs::Controller;
use crate::installation::Effort;

/// How the test of the servos stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Test {
    /// They have no power.
    NotBegun,
    /// It began so long ago.
    Runs(Timer),
    /// They are known to work.
    Passed,
    /// They are not known to work, and only new power begins another test.
    Failed,
}

/// Whether the halves of the trim switch are moved together.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(super) struct SwitchWatch {
    /// One of them is held alone.
    alone: Held,
    /// One was for too long, and since then the two have never been free together.
    pub(super) is_stuck: bool,
}

/// What a servo has to hold.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(super) struct Strain {
    /// It pulls the nose up, or banks to the right.
    is_above_zero: bool,
    held: Held,
    /// It has lasted, and the crew is told.
    is_told: bool,
}

impl Strain {
    /// Goes on to `tick` with the `effort` of the servo, while that is known and counts.
    fn go_on(&mut self, tick: &Tick, effort: Option<f64>, rule: Effort) {
        let heavy = effort.filter(|effort| effort.abs() >= rule.share);
        let is_above_zero = heavy.is_some_and(|effort| effort > 0.0);
        if is_above_zero != self.is_above_zero {
            // It holds the other way now, and that has only begun.
            *self = Self {
                is_above_zero,
                ..Self::default()
            };
        }
        let lasts = self.held.step(tick, heavy.is_some());
        self.is_told = lasts.is_some_and(|lasts| lasts >= rule.after);
    }

    /// What the crew is told: that the servo has to hold `above` zero or `below` it.
    pub(super) fn told<W>(&self, above: W, below: W) -> Option<W> {
        let way = if self.is_above_zero { above } else { below };
        self.is_told.then_some(way)
    }
}

/// What lasts longer than it should.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(super) struct Watched {
    /// The trim switch.
    pub(super) switch: SwitchWatch,
    /// The effort of the roll servo.
    pub(super) roll: Strain,
    /// The effort of the pitch servo.
    pub(super) pitch: Strain,
}

impl Autopilot {
    /// Finds a servo that has to hold too much for too long while the autopilot flies.
    pub(super) fn watch_efforts(&mut self, tick: &Tick, servos: &Servos) {
        let Some(rule) = self.of.get().effort else {
            return;
        };
        let flies = self.engaged && !servos.is_steered;
        let [roll, pitch] = servos.efforts.map(|effort| effort.filter(|_| flies));
        self.watched.roll.go_on(tick, roll, rule);
        self.watched.pitch.go_on(tick, pitch, rule);
    }

    /// Finds a half of the trim switch that is held alone for too long.
    pub(super) fn watch_trim_switch(&mut self, tick: &Tick, servos: &Servos) {
        let (arm, way) = (servos.trim_armed, servos.trim_way_held);
        let alone = self.watched.switch.alone.step(tick, arm != way);
        let after = self.of.get().alerts.switch_stuck_after;
        let is_too_long = alone
            .zip(after)
            .is_some_and(|(alone, after)| alone >= after);
        let is_free = !arm && !way;
        let switch = &mut self.watched.switch;
        switch.is_stuck = !is_free && (switch.is_stuck || is_too_long);
    }

    pub(super) fn go_on_testing(&mut self, tick: &Tick, servos: &Servos) {
        let times = self.of.get().alerts.test;
        match &mut self.test {
            test if servos.controller == Controller::Unpowered => *test = Test::NotBegun,
            Test::NotBegun => self.test = Test::Runs(Timer::new()),
            Test::Runs(_) if times.fails_by_button && servos.disconnect_held => {
                self.test = Test::Failed;
            }
            Test::Runs(since) => {
                // A gap in time counts whole, so a deck that falls behind has its test ended too.
                let since = since.step(tick, true);
                if since >= times.runs && servos.fly {
                    self.test = Test::Passed;
                } else if times.fails_after.is_some_and(|after| since >= after) {
                    self.test = Test::Failed;
                }
            }
            Test::Passed | Test::Failed => {}
        }
    }
}
