// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The modes of the director, one for the bank and one for the pitch at a time.

use serde::{Deserialize, Serialize};

mod numbers;

pub use numbers::{
    DESCENT_ROOM_FT, FRONT_COURSE_WITHIN_DEG, HOLDS_WITHIN_FT, KEPT_ALTITUDE_STEP_FT,
};

/// What the bank follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Lateral {
    /// Keeps a bank. It is what is left when no other mode is chosen.
    #[default]
    Roll,
    /// Turns to the selected heading.
    Heading,
    /// Turns until the track over the ground is the selected heading.
    Track,
    /// Follows the flight plan by satellite, on an approach too.
    Gps,
    /// Follows a radial.
    Vor,
    /// Follows a radial on an approach, more closely.
    VorApproach,
    /// Follows a localizer along its front course.
    Localizer,
    /// Follows a localizer the other way.
    BackCourse,
    /// Levels the wings, with [`Vertical::Level`].
    Level,
    /// Keeps the wings level for the takeoff.
    Takeoff,
    /// Keeps the wings level while going around.
    GoAround,
}

/// What the pitch follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Vertical {
    /// Keeps a pitch. It is what is left when no other mode is chosen.
    #[default]
    Pitch,
    /// Levels off at the selected altitude.
    SelectedCapture,
    /// Levels off at the altitude where a descent of the plan ends.
    DescentCapture,
    /// Keeps an altitude.
    Altitude,
    /// Keeps a vertical speed.
    VerticalSpeed,
    /// Keeps an airspeed by the pitch.
    Airspeed,
    /// Keeps the airspeed of the best glide, without the engine.
    Glide,
    /// Follows a descent of the plan.
    Descent,
    /// Follows the glidepath of an approach by satellite.
    Glidepath,
    /// Follows a glide slope.
    Glideslope,
    /// Neither climbs nor descends, with [`Lateral::Level`].
    Level,
    /// Holds the nose up for the takeoff.
    Takeoff,
    /// Holds the nose up for going around.
    GoAround,
}

impl Vertical {
    /// Every one.
    pub const ALL: [Self; 13] = [
        Self::Pitch,
        Self::SelectedCapture,
        Self::DescentCapture,
        Self::Altitude,
        Self::VerticalSpeed,
        Self::Airspeed,
        Self::Glide,
        Self::Descent,
        Self::Glidepath,
        Self::Glideslope,
        Self::Level,
        Self::Takeoff,
        Self::GoAround,
    ];

    const fn bit(self) -> u16 {
        match self {
            Self::Pitch => 1,
            Self::SelectedCapture => 1 << 1,
            Self::DescentCapture => 1 << 2,
            Self::Altitude => 1 << 3,
            Self::VerticalSpeed => 1 << 4,
            Self::Airspeed => 1 << 5,
            Self::Glide => 1 << 6,
            Self::Descent => 1 << 7,
            Self::Glidepath => 1 << 8,
            Self::Glideslope => 1 << 9,
            Self::Level => 1 << 10,
            Self::Takeoff => 1 << 11,
            Self::GoAround => 1 << 12,
        }
    }
}

/// Some of the vertical modes.
///
/// ```
/// use avionics_afcs::modes::{Vertical, VerticalModes};
///
/// const HELD: VerticalModes = VerticalModes::NONE.and(Vertical::Altitude).and(Vertical::Airspeed);
/// assert!(HELD.has(Vertical::Altitude) && !HELD.has(Vertical::Pitch));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct VerticalModes(u16);

impl VerticalModes {
    /// None of them.
    pub const NONE: Self = Self(0);
    /// Each of them.
    pub const ALL: Self = Self((1 << 13) - 1);

    /// These and `mode`.
    #[must_use]
    pub const fn and(self, mode: Vertical) -> Self {
        Self(self.0 | mode.bit())
    }

    /// Whether `mode` is among them.
    #[must_use]
    pub const fn has(self, mode: Vertical) -> bool {
        self.0 & mode.bit() != 0
    }
}

#[cfg(test)]
mod tests;
