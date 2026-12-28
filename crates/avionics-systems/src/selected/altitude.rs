// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The altitude that the crew has selected, and the alerter that watches how far away it is.
//!
//! Not here: the tones, steps in metres, and other altitudes among the steps at which a knob may stop.

use core::time::Duration;

use avionics_base::readings::{Feet, Quantity};
use avionics_base::time::Time;

/// The alerter calls when this many feet are left, and again when no more than the second are. From
/// there on it calls when they are exceeded.
const APPROACHING_FT: f64 = 1_000.0;
const BAND_FT: f64 = 200.0;
/// How long the figures flash each time.
const FLASHING: Duration = Duration::from_secs(5);
/// The first click is counted from a whole number of these, feet.
const WHOLE_FT: i32 = 100;

/// How the aircraft stands to the selected altitude.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Stage {
    /// It is far from there, or nobody knows.
    #[default]
    Far,
    /// It comes near: no more than 1000 ft are left.
    Approaching,
    /// It is there, within 200 ft.
    Reached,
    /// It was there and has left again.
    Left,
}

/// What a hand does to a knob for the altitude.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clicks {
    /// How many, up above zero.
    pub clicks: i8,
    /// What each of them adds, feet.
    pub each_ft: i32,
}

/// All that a [`SelectedAltitude`] remembers from step to step, for a deck that hands its own on to
/// another display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeptAltitude {
    /// The selected altitude in feet.
    pub feet: Option<i32>,
    /// How the aircraft stands to it. None until the altitude has been seen since the last change.
    pub stage: Option<Stage>,
    /// When the figures began to flash, while they do.
    pub called: Option<Time>,
}

/// The selected altitude with its alerter. There is none until the crew selects one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SelectedAltitude {
    feet: Option<i32>,
    /// None until the altitude has been seen once since the last change.
    stage: Option<Stage>,
    /// When the figures began to flash.
    called: Option<Time>,
}

impl SelectedAltitude {
    /// Turns the knob, which starts the alerter anew. What can be selected is `between` two altitudes in
    /// feet, both among it, which the deck says.
    ///
    /// The first click is counted from the hundred next to the `altitude` that the crew sees, or from
    /// zero when there is none. Basis of that: assumed.
    pub fn turn(&mut self, by: Clicks, [least, greatest]: [i32; 2], altitude: Option<Feet>) {
        if by.clicks == 0 {
            return;
        }
        let from = self.feet.unwrap_or_else(|| whole(altitude));
        let to = from.saturating_add(i32::from(by.clicks).saturating_mul(by.each_ft));
        let to = Some(to.min(greatest).max(least));
        if self.feet != to {
            *self = Self {
                feet: to,
                ..Self::default()
            };
        }
    }

    /// Goes on to the `altitude` that the crew sees at `now`. Without one the alerter starts anew.
    ///
    /// The figures flash when the aircraft passes one of its marks, and not for where it was already when
    /// the altitude was selected. Basis of that: assumed.
    pub fn step(&mut self, now: Time, altitude: Option<Feet>) {
        let altitude = altitude.filter(|altitude| Feet::exists(altitude.0));
        let (Some(feet), Some(altitude)) = (self.feet, altitude) else {
            self.stage = None;
            self.called = None;
            return;
        };
        let away = (altitude.0 - f64::from(feet)).abs();
        let stage = match self.stage {
            _ if away <= BAND_FT => Stage::Reached,
            Some(Stage::Reached | Stage::Left) => Stage::Left,
            _ if away <= APPROACHING_FT => Stage::Approaching,
            _ => Stage::Far,
        };
        if self.stage.is_some_and(|before| before != stage) {
            self.called = (stage != Stage::Far).then_some(now);
        }
        self.stage = Some(stage);
        // When the clock was set back the time begins anew.
        self.called = self
            .called
            .map(|called| called.min(now))
            .filter(|called| now.since(*called).unwrap_or_default() < FLASHING);
    }

    /// The selected altitude in feet.
    #[must_use]
    pub const fn feet(&self) -> Option<i32> {
        self.feet
    }

    /// How the aircraft stood to it in the last step.
    #[must_use]
    pub fn stage(&self) -> Stage {
        self.stage.unwrap_or_default()
    }

    /// Whether its figures flash, as they do for five seconds after each call. The deck says how fast.
    #[must_use]
    pub const fn flashes(&self) -> bool {
        self.called.is_some()
    }
}

impl From<SelectedAltitude> for KeptAltitude {
    fn from(selected: SelectedAltitude) -> Self {
        let SelectedAltitude {
            feet,
            stage,
            called,
        } = selected;
        Self {
            feet,
            stage,
            called,
        }
    }
}

impl From<KeptAltitude> for SelectedAltitude {
    /// It goes on where the other stood, and calls for nothing that the other has called for.
    fn from(kept: KeptAltitude) -> Self {
        let KeptAltitude {
            feet,
            stage,
            called,
        } = kept;
        Self {
            feet,
            stage,
            called,
        }
    }
}

/// The hundred next to `altitude`, or zero without one.
fn whole(altitude: Option<Feet>) -> i32 {
    let hundreds = altitude.map_or(0.0, |altitude| altitude.0) / f64::from(WHOLE_FT);
    let up = if hundreds < 0.0 { -0.5 } else { 0.5 };
    ((hundreds + up) as i32).saturating_mul(WHOLE_FT)
}

#[cfg(test)]
mod tests;
