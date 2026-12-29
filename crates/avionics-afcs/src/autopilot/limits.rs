// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot may do in an aircraft, and the unit its airspeeds are read in.

use libm::{exp, round};
use serde::{Deserialize, Serialize};

/// What one installation of the autopilot has and another one lacks. Its keys and modes
/// follow from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutopilotFit {
    /// A yaw damper.
    pub yaw_damper: bool,
    /// A key that levels the aircraft.
    pub level_key: bool,
    /// A mode that holds the track.
    pub track_mode: bool,
    /// A mode for the takeoff, which the go-around button gives on the ground.
    pub takeoff_mode: bool,
    /// The autopilot stays engaged as a go-around begins.
    pub flies_go_around: bool,
}

/// What the autopilot may do.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutopilotLimits {
    /// Slowest and fastest airspeed it flies at, knots.
    pub speed_kt: [f64; 2],
    /// Come to the slowest speed it flies on faster than the first of these, and come to the
    /// fastest on slower than the second, knots.
    pub recovered_speed_kt: [f64; 2],
    /// Least and greatest pitch it commands, degrees.
    pub pitch_deg: [f64; 2],
    /// Greatest bank it commands, degrees.
    pub bank_deg: f64,
    /// Pitch and bank, either way, in which the servos take the controls. Beyond them the
    /// autopilot can neither be engaged nor stay so, and protection does not push, degrees.
    pub attitude_deg: [f64; 2],
    /// Pitch of the takeoff and go-around modes, degrees.
    pub takeoff_pitch_deg: f64,
    /// Speed of the best rate of climb, knots.
    pub climb_kt: f64,
    /// What it has been installed with.
    pub fit: AutopilotFit,
    /// Bank protection starts pushing at the first and lets go at the second, degrees.
    pub protected_bank_deg: [f64; 2],
    /// Pitch protection keeps between these, degrees.
    pub protected_pitch_deg: [f64; 2],
    /// Speed protection keeps between these, knots.
    pub protected_speed_kt: [f64; 2],
}

/// The unit indicated airspeeds are read in, that of the aircraft's handbook. Speeds are kept
/// in knots whatever it is; the true airspeed and the ground speed are shown in knots too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SpeedUnit {
    /// Knots.
    #[default]
    Knots,
    /// Statute miles per hour.
    MilesPerHour,
    /// Kilometres per hour.
    KilometresPerHour,
}

impl SpeedUnit {
    /// How many of it make a knot.
    const fn in_a_knot(self) -> f64 {
        match self {
            Self::Knots => 1.0,
            Self::MilesPerHour => 1_852.0 / 1_609.344,
            Self::KilometresPerHour => 1.852,
        }
    }

    /// `kt` in this unit.
    #[must_use]
    pub const fn of_kt(self, kt: f64) -> f64 {
        kt * self.in_a_knot()
    }

    /// `value` of this unit in knots.
    #[must_use]
    pub const fn to_kt(self, value: f64) -> f64 {
        value / self.in_a_knot()
    }

    /// The whole number of this unit nearest to `kt`, and `steps` more, in knots.
    #[must_use]
    pub fn stepped_kt(self, kt: f64, steps: f64) -> f64 {
        self.to_kt(round(self.of_kt(kt)) + steps)
    }

    /// Its letters beside a figure.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Knots => "KT",
            Self::MilesPerHour => "MPH",
            Self::KilometresPerHour => "KPH",
        }
    }
}

/// Share of a step of `dt_s` a filter of time constant `tau_s` takes.
pub(super) fn blend(dt_s: f64, tau_s: f64) -> f64 {
    1.0 - exp(-dt_s.max(0.0) / tau_s)
}
