// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How long something has held, and time that is counted.

use core::time::Duration;

use serde::{Deserialize, Serialize};

use super::Tick;
use crate::time::Time;

/// How long a condition has held without a break. After a gap it begins anew: nobody saw it
/// hold in between.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Held {
    since: Option<Time>,
}

impl Held {
    /// Of a condition that does not hold.
    #[must_use]
    pub const fn new() -> Self {
        Self { since: None }
    }

    /// How long it has held, when at this step it `holds`. None when it does not.
    pub fn step(&mut self, tick: &Tick, holds: bool) -> Option<Duration> {
        if tick.is_gap() || !holds {
            self.since = None;
        }
        if !holds {
            return None;
        }
        tick.now().since(*self.since.get_or_insert(tick.now()))
    }
}

/// Time that is counted. It goes on by the true difference, over a gap too.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Timer {
    elapsed: Duration,
}

impl Timer {
    /// One that stands at zero.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            elapsed: Duration::ZERO,
        }
    }

    /// Goes on, if it `runs`. What it has counted then.
    pub fn step(&mut self, tick: &Tick, runs: bool) -> Duration {
        if runs {
            let since = tick.since_last().unwrap_or_default();
            self.elapsed = self.elapsed.saturating_add(since);
        }
        self.elapsed
    }

    /// Whether work that is done every `period` is due at this step. It is due once however
    /// long a gap was.
    pub fn is_due(&mut self, tick: &Tick, period: Duration) -> bool {
        let is_due = self.step(tick, true) >= period;
        if is_due {
            self.elapsed = Duration::ZERO;
        }
        is_due
    }

    /// What it has counted.
    #[must_use]
    pub const fn elapsed(&self) -> Duration {
        self.elapsed
    }
}
