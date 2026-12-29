// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How long the crew is told of something, and what the servos hold for too long.

use core::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Asked, MissingRule, Named, Pair};

/// The test of the servos after they were given power.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestTimes {
    /// How long it runs.
    pub runs: Duration,
    /// It has failed if the servos are not ready so long after it began. None: it waits for them.
    pub fails_after: Option<Duration>,
    /// It fails if the disconnect button is pressed while it runs.
    pub fails_by_button: bool,
}

/// How long the crew is told of something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertTimes {
    /// How long the sign of a disconnection by hand flashes. One that comes by itself lasts until
    /// it is answered.
    pub flash: Duration,
    /// How long its tone sounds. None: as long as the sign flashes.
    pub tone: Option<Duration>,
    /// The test of the servos.
    pub test: TestTimes,
    /// The trim switch is stuck when one half of it is held alone for so long. None: nobody looks.
    pub switch_stuck_after: Option<Duration>,
}

/// What a servo has to hold before the crew is told.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Effort {
    /// The share of what it is able to: more than 0 and less than 1.
    pub share: f64,
    /// For how long.
    pub after: Duration,
}

impl AlertTimes {
    pub(super) fn contradictions(&self) -> [Pair; 2] {
        let test = self.test;
        [
            (
                self.tone.is_some_and(|tone| tone > self.flash),
                ["alerts.tone", "alerts.flash"],
            ),
            (
                test.fails_after.is_some_and(|after| after < test.runs),
                ["alerts.test.fails_after", "alerts.test.runs"],
            ),
        ]
    }

    pub(super) const fn missing(&self) -> [Asked; 3] {
        let test = self.test;
        [
            (self.tone.is_some(), MissingRule::ToneApart),
            (
                test.fails_after.is_some() || test.fails_by_button,
                MissingRule::FailingTest,
            ),
            (
                self.switch_stuck_after.is_some(),
                MissingRule::StuckTrimSwitch,
            ),
        ]
    }
}

impl Effort {
    pub(super) const fn values(&self) -> [Named; 1] {
        [("effort.share", self.share)]
    }

    pub(super) const fn contradictions(&self) -> [Pair; 1] {
        [(
            self.share <= 0.0 || self.share >= 1.0,
            ["effort.share", "a share"],
        )]
    }
}
