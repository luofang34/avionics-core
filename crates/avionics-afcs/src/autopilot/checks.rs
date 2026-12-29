// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot checks of its servos.

use avionics_base::step::{Tick, Timer};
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

impl Autopilot {
    pub(super) fn go_on_testing(&mut self, tick: &Tick, servos: &Servos) {
        let times = self.of.get().alerts.test;
        match &mut self.test {
            test if servos.controller == Controller::Unpowered => *test = Test::NotBegun,
            Test::NotBegun => self.test = Test::Runs(Timer::new()),
            Test::Runs(_) if times.fails_by_button && servos.disconnect_held => {
                self.test = Test::Failed;
            }
            Test::Runs(since) => {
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
