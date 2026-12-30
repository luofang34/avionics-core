// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The director while it is on.

use core::time::Duration;

use serde::{Deserialize, Serialize};

use crate::demand::Commands;
use crate::modes::{Lateral, Vertical};

/// The director while it is on.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Director {
    /// The active mode of the bank.
    pub lateral: Lateral,
    /// The active mode of the pitch.
    pub vertical: Vertical,
    /// The mode of the bank that waits for its course.
    pub lateral_armed: Option<Lateral>,
    /// The modes of the pitch that wait.
    pub vertical_armed: Armed,
    /// The active modes that a low airspeed has set back to armed. They stay named as the active
    /// ones, and are so again when the aircraft is fast enough.
    pub set_back: Option<SetBack>,
    /// The bank that is kept, to the right above zero, in [`Lateral::Roll`].
    pub kept_bank_deg: Option<f64>,
    /// What the vertical mode keeps or goes to. None for one that follows a path and for one with
    /// an attitude of its own.
    pub reference: Option<Reference>,
    /// The attitude that it asks for. None before the first step with these modes.
    pub commands: Option<Commands>,
    /// What the crew is pointed to.
    pub flashing: Flashing,
}

/// The modes of the pitch that wait, in the order in which a deck shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Armed {
    /// The altitude ahead: [`Vertical::SelectedCapture`], [`Vertical::DescentCapture`], or
    /// [`Vertical::Altitude`] while one of these two is active.
    pub altitude: Option<Vertical>,
    /// The descent of the plan.
    pub descent: bool,
    /// The path of the approach: [`Vertical::Glidepath`] or [`Vertical::Glideslope`].
    pub path: Option<Vertical>,
}

impl Armed {
    /// All of them.
    pub fn modes(&self) -> impl Iterator<Item = Vertical> + use<> {
        let descent = self.descent.then_some(Vertical::Descent);
        [self.altitude, descent, self.path].into_iter().flatten()
    }
}

/// Which of the active modes are set back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SetBack {
    /// That of the pitch.
    Vertical,
    /// Both. The wings are level meanwhile.
    Both,
}

/// What a vertical mode keeps or goes to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Reference {
    /// A pitch in degrees, nose up.
    Pitch(f64),
    /// An altitude in feet, by the setting of the altimeter.
    Altitude(f64),
    /// A vertical speed in feet a minute, up.
    VerticalSpeed(f64),
    /// An airspeed in knots.
    Airspeed(f64),
}

impl Reference {
    /// Its number, in the unit that belongs to it.
    #[must_use]
    pub const fn number(self) -> f64 {
        match self {
            Self::Pitch(deg) => deg,
            Self::Altitude(ft) => ft,
            Self::VerticalSpeed(fpm) => fpm,
            Self::Airspeed(kt) => kt,
        }
    }
}

/// What the crew is pointed to for a while. How long ago it began tells a deck whether it is in
/// the light or the dark half of its flash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Flashing {
    /// The mode of the bank has become active by itself, so long ago.
    pub lateral: Option<Duration>,
    /// The mode of the pitch has become active by itself, so long ago.
    pub vertical: Option<Duration>,
    /// What the vertical mode keeps, or that mode itself, has changed so long ago.
    pub reference: Option<Duration>,
    /// A mode of the bank has lost what it followed.
    pub lost_lateral: Option<Lost<Lateral>>,
    /// A mode of the pitch has lost what it followed.
    pub lost_vertical: Option<Lost<Vertical>>,
}

/// A mode that has lost what it followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Lost<M> {
    /// The mode.
    pub mode: M,
    /// How long ago.
    pub since: Duration,
}
