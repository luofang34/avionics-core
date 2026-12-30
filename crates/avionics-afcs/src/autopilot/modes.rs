// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the modes have in common, and how one becomes active.

use avionics_base::step::Timer;
use libm::round;
use serde::{Deserialize, Serialize};

use super::laws::State;
use super::{Autopilot, Situation};
use crate::installation::{Range, RollHold};
use crate::keys::Key;
use crate::modes::{KEPT_ALTITUDE_STEP_FT, Lateral, Vertical};

impl Lateral {
    /// Whether `key` chooses this mode. The key answers the loss of the mode too, and a deck
    /// lights the lamp beside it.
    #[must_use]
    pub const fn is_chosen_by(self, key: Key) -> bool {
        match self {
            Self::Roll => false,
            Self::Heading => matches!(key, Key::Heading),
            Self::Track => matches!(key, Key::Track),
            Self::Gps | Self::Vor | Self::Localizer => matches!(key, Key::Navigation),
            Self::VorApproach => matches!(key, Key::Approach),
            Self::BackCourse => matches!(key, Key::Navigation | Key::BackCourse),
            Self::Level => matches!(key, Key::Level),
            Self::Takeoff | Self::GoAround => matches!(key, Key::TakeoffGoAround),
        }
    }

    /// Whether the mode follows the course of a navigation source.
    #[must_use]
    pub const fn navigates(self) -> bool {
        matches!(
            self,
            Self::Gps | Self::Vor | Self::VorApproach | Self::Localizer | Self::BackCourse
        )
    }

    /// The mode follows a radial, on an approach or not.
    pub(super) const fn follows_radial(self) -> bool {
        matches!(self, Self::Vor | Self::VorApproach)
    }

    /// The mode follows a localizer, on either course.
    pub(super) const fn follows_localizer(self) -> bool {
        matches!(self, Self::Localizer | Self::BackCourse)
    }
}

impl Vertical {
    /// Whether `key` chooses this mode. The key answers the loss of the mode too, and a deck
    /// lights the lamp beside it. No key chooses the capture of an altitude.
    #[must_use]
    pub const fn is_chosen_by(self, key: Key) -> bool {
        match self {
            Self::Pitch | Self::SelectedCapture | Self::DescentCapture => false,
            Self::Altitude => matches!(key, Key::Altitude),
            Self::VerticalSpeed => matches!(key, Key::VerticalSpeed),
            Self::Airspeed | Self::Glide => matches!(key, Key::Airspeed),
            Self::Descent => matches!(key, Key::Descent),
            Self::Glidepath | Self::Glideslope => matches!(key, Key::Approach),
            Self::Level => matches!(key, Key::Level),
            Self::Takeoff | Self::GoAround => matches!(key, Key::TakeoffGoAround),
        }
    }

    /// The mode follows a path an approach gives, which means nothing off its course.
    pub(super) const fn is_approach_path(self) -> bool {
        matches!(self, Self::Glidepath | Self::Glideslope)
    }

    /// The mode levels off at an altitude.
    pub(super) const fn captures(self) -> bool {
        matches!(self, Self::SelectedCapture | Self::DescentCapture)
    }

    /// The mode is computed from the attitude alone; the others need air data.
    pub(super) const fn flies_without_air_data(self) -> bool {
        matches!(self, Self::Pitch | Self::Takeoff | Self::GoAround)
    }

    /// The mode climbs or descends to the selected altitude, so its capture is armed.
    pub(super) const fn seeks_altitude(self) -> bool {
        matches!(
            self,
            Self::Pitch
                | Self::VerticalSpeed
                | Self::Airspeed
                | Self::Takeoff
                | Self::GoAround
                | Self::Descent
        )
    }
}

/// An armed descent, by where it is captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum ArmedDescent {
    /// Wherever the deviation from it is in scale.
    InScale,
    /// Not yet: another mode took the aircraft off the path, and it is still on it.
    Interrupted,
    /// Where the aircraft meets the path again.
    Crossing,
    /// Not yet: the last one leads to its altitude or has led there, and the next one of the plan
    /// is still to come. Once the aircraft has climbed away from there, the last one is that too.
    Next,
}

/// What each vertical mode holds, and the bank roll hold keeps.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub(super) struct References {
    /// Bank of roll hold, degrees.
    pub(super) roll_deg: f64,
    /// Pitch of pitch hold, degrees.
    pub(super) pitch_deg: f64,
    /// Altitude of altitude hold, feet.
    pub(super) altitude_ft: f64,
    /// Altitude held when the mode began, feet, which the wheel moves about.
    pub(super) altitude_begun_ft: f64,
    /// Vertical speed, feet per minute.
    pub(super) vs_fpm: f64,
    /// Airspeed, knots.
    pub(super) ias_kt: f64,
}

impl Autopilot {
    /// Makes `mode` active because the pilot asked for it.
    pub(super) fn select_lateral(&mut self, mode: Lateral, state: &State) {
        self.lateral = mode;
        self.flashing.lateral = None;
        self.flashing.lost_lateral = None;
        if mode == Lateral::Roll {
            self.keep_bank(state);
        }
    }

    /// Takes the present bank for the one that roll hold keeps.
    pub(super) fn keep_bank(&mut self, state: &State) {
        self.reference.roll_deg = held_bank(self.of.get().banks.roll_hold, state.roll_deg);
    }

    /// Makes `mode` active because the pilot asked for it. Its reference is what the
    /// aircraft does now, as far as the mode can keep it.
    pub(super) fn select_vertical(&mut self, mode: Vertical, state: &State) {
        self.vertical = mode;
        self.flashing.vertical = None;
        self.flashing.lost_vertical = None;
        self.flashing.reference = Some(Timer::new());
        self.hand.has_levelled = false;
        let seeks = mode.seeks_altitude() && state.air.is_some();
        self.altitude_armed = seeks.then_some(Vertical::SelectedCapture);
        self.began_at_ft = state.air.map(|air| air.altitude_ft);
        self.keep_present(state);
    }

    /// Takes what the aircraft does now for what the vertical mode keeps, if it keeps such a thing.
    pub(super) fn keep_present(&mut self, state: &State) {
        let mode = self.vertical;
        let (ranges, reference) = (self.of.get().ranges, &mut self.reference);
        if mode == Vertical::Pitch {
            reference.pitch_deg = begun(ranges.pitch_deg, state.pitch_deg);
        }
        let Some(air) = &state.air else { return };
        match mode {
            Vertical::Altitude => {
                let steps = round(air.altitude_ft / KEPT_ALTITUDE_STEP_FT);
                reference.altitude_ft = steps * KEPT_ALTITUDE_STEP_FT;
                reference.altitude_begun_ft = reference.altitude_ft;
            }
            Vertical::VerticalSpeed => {
                reference.vs_fpm = begun(ranges.vertical_speed_fpm, air.vs_fpm);
            }
            Vertical::Airspeed => {
                reference.ias_kt = within(ranges.airspeed_kt, air.whole_ias_kt);
            }
            _ => {}
        }
    }

    /// Ends a go-around that is one mode of both axes for the axis that still flies it, once the
    /// other one does something else. What comes instead flashes, as nobody asked for it.
    pub(super) fn end_go_around(&mut self, situation: &Situation<'_>, state: &State) {
        if !situation.of.rules.go_around.is_one_mode {
            return;
        }
        let rolls = self.lateral == Lateral::GoAround;
        let climbs = self.vertical == Vertical::GoAround;
        if rolls && !climbs {
            self.select_lateral(Lateral::Roll, state);
            self.flashing.lateral = Some(Timer::new());
        } else if climbs && !rolls {
            self.select_vertical(Vertical::Pitch, state);
            self.flashing.vertical = Some(Timer::new());
        }
    }

    pub(super) fn capture_as_lateral(&mut self, mode: Lateral) {
        self.lateral = mode;
        self.lateral_armed = None;
        self.flashing.lateral = Some(Timer::new());
        self.flashing.lost_lateral = None;
    }

    pub(super) fn capture_as_vertical(&mut self, mode: Vertical) {
        self.vertical = mode;
        self.flashing.vertical = Some(Timer::new());
        self.flashing.reference = Some(Timer::new());
        self.flashing.lost_vertical = None;
    }
}

/// `value`, or the end of `range` that it lies beyond. The first click of the wheel is to move what
/// a mode keeps by a step, and not back to there.
pub(super) fn within(range: Range, value: f64) -> f64 {
    value.clamp(range.least, range.greatest)
}

/// What a mode keeps that begins at `value`: a whole number of steps, as far as `range` goes.
fn begun(range: Range, value: f64) -> f64 {
    within(range, round(value / range.step) * range.step)
}

/// `value` moved by `clicks` steps, as far as `range` goes.
pub(super) fn moved(range: Range, value: f64, clicks: f64) -> f64 {
    within(range, value + clicks * range.step)
}

/// The bank roll hold keeps when it begins at `roll_deg`.
pub(super) fn held_bank(hold: RollHold, roll_deg: f64) -> f64 {
    if roll_deg.abs() < hold.from_deg {
        0.0
    } else {
        roll_deg.clamp(-hold.to_deg, hold.to_deg)
    }
}
