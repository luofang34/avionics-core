// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The time that everything is told and worked out by.

use core::time::Duration;

use serde::{Deserialize, Serialize};

/// How far one step of the avionics goes.
pub const STEP: Duration = Duration::from_millis(20);

/// An instant: whole microseconds since the start of the run. It goes on when power fails.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub struct Time(u64);

impl Time {
    /// The start of the run.
    pub const START: Self = Self(0);

    /// The instant `micros` microseconds after the start. A clock that divides the
    /// microsecond is rounded down.
    #[must_use]
    pub const fn from_micros(micros: u64) -> Self {
        Self(micros)
    }

    /// The instant `micros` of a clock that stood at `start` when the run began. None before
    /// that: what was measured then is not handed over. Taken as the start it would look new.
    #[must_use]
    pub const fn on_clock(micros: u64, start: u64) -> Option<Self> {
        match micros.checked_sub(start) {
            Some(micros) => Some(Self(micros)),
            None => None,
        }
    }

    /// Microseconds since the start.
    #[must_use]
    pub const fn micros(self) -> u64 {
        self.0
    }

    /// The instant `later` after it. There is none behind the last one.
    #[must_use]
    pub fn after(self, later: Duration) -> Self {
        let micros = u64::try_from(later.as_micros()).unwrap_or(u64::MAX);
        Self(self.0.saturating_add(micros))
    }

    /// How long after `earlier` it is; none when it is before it.
    #[must_use]
    pub const fn since(self, earlier: Self) -> Option<Duration> {
        match self.0.checked_sub(earlier.0) {
            Some(micros) => Some(Duration::from_micros(micros)),
            None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_measured_before_the_start() {
        assert_eq!(Time::on_clock(500, 500), Some(Time::START));
        assert_eq!(Time::on_clock(507, 500), Some(Time::from_micros(7)));
        assert_eq!(Time::on_clock(499, 500), None);
    }

    #[test]
    fn a_difference_has_every_microsecond_and_none_goes_back() {
        let [early, late] = [7, 1_000_008].map(Time::from_micros);
        assert_eq!(late.since(early), Some(Duration::from_micros(1_000_001)));
        assert_eq!(late.since(late), Some(Duration::ZERO));
        assert_eq!(early.since(late), None);
        let end = Time::from_micros(u64::MAX);
        assert_eq!(
            end.since(Time::START),
            Some(Duration::from_micros(u64::MAX))
        );
    }
}
