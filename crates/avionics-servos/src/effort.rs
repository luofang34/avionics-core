// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a servo has to hold steadily.

use core::time::Duration;

use crate::gains::CheckedGains;

/// What a servo holds on average, which is its steady
/// [effort](avionics_base::readings::Servo::effort). It begins with nothing, as a servo does that
/// engages.
///
/// The trim motor goes by that of the elevator. An adapter that reads back what the servos hold tells
/// the avionics of it by the same measure.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Effort(f64);

impl Effort {
    /// That of a servo that has held nothing yet.
    pub const NONE: Self = Self(0.0);

    /// Goes on for the time that has `passed`, in which the servo holds the share `holds` of its
    /// control.
    pub fn go_on(&mut self, holds: f64, passed: Duration, gains: &CheckedGains) {
        let counts = passed.as_secs_f64() / gains.get().steady_over_s;
        self.0 += (holds - self.0) * counts.min(1.0);
    }

    /// The share of the control.
    pub(crate) const fn of_control(self) -> f64 {
        self.0
    }

    /// The share of the most that the servo can hold: right and nose up are positive.
    #[must_use]
    pub fn share(self, gains: &CheckedGains) -> f64 {
        (self.0 / gains.get().most).clamp(-1.0, 1.0)
    }
}
