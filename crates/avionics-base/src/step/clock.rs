// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The instant of a step, and what lies between it and the one before.

use core::time::Duration;

use serde::{Deserialize, Serialize};

use crate::time::{STEP, Time};

/// The instant of a step is not later than that of the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StepError {
    /// The instant of the step.
    pub now: Time,
    /// That of the one before.
    pub last: Time,
}

impl core::fmt::Display for StepError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let [now, last] = [self.now, self.last].map(Time::micros);
        write!(f, "a step at {now} µs does not follow one at {last} µs")
    }
}

impl core::error::Error for StepError {}

/// Knows when a part was last stepped. It belongs to the state of the part, so a rewind puts
/// it back with the rest, and an earlier instant after that is none that goes back.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Clock {
    last: Option<Time>,
}

impl Clock {
    /// Of a part that has not been stepped yet.
    #[must_use]
    pub const fn new() -> Self {
        Self { last: None }
    }

    /// Goes on to `now`. A part does this before anything else, so that after an error all of
    /// it is as it was.
    pub fn tick(&mut self, now: Time) -> Result<Tick, StepError> {
        let since_last = match self.last {
            Some(last) => match now.since(last) {
                None | Some(Duration::ZERO) => return Err(StepError { now, last }),
                since => since,
            },
            None => None,
        };
        self.last = Some(now);
        Ok(Tick { now, since_last })
    }
}

/// One step. Only a [`Clock`] makes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tick {
    now: Time,
    since_last: Option<Duration>,
}

impl Tick {
    /// Its instant.
    #[must_use]
    pub const fn now(&self) -> Time {
        self.now
    }

    /// How long after the step before. None for the first one.
    #[must_use]
    pub const fn since_last(&self) -> Option<Duration> {
        self.since_last
    }

    /// Nobody has seen what was before it: it is the first one, or does not follow the one
    /// before by a [`STEP`].
    #[must_use]
    pub fn is_gap(&self) -> bool {
        self.since_last != Some(STEP)
    }
}
