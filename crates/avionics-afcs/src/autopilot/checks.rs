// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot checks of its servos and of the trim switch.

use avionics_base::step::{Held, Tick, Timer};
use serde::{Deserialize, Serialize};

use super::Autopilot;
use super::situation::Servos;
use crate::inputs::Controller;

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

impl Autopilot {
    /// Finds a half of the trim switch that is held alone for too long.
    pub(super) fn watch_trim_switch(&mut self, tick: &Tick, servos: &Servos) {
        let (arm, way) = (servos.trim_armed, servos.trim_way_held);
        let alone = self.trim_switch.alone.step(tick, arm != way);
        let after = self.of.get().alerts.switch_stuck_after;
        let is_too_long = alone
            .zip(after)
            .is_some_and(|(alone, after)| alone >= after);
        let is_free = !arm && !way;
        self.trim_switch.is_stuck = !is_free && (self.trim_switch.is_stuck || is_too_long);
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
