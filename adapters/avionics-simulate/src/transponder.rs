// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The transponder that a deck brings along, and its ear for the radars about.
//!
//! It answers the radars that the simulator has at real airports, as far as they reach the
//! aircraft over the ground. There is no radar that sees the ground of an airport among them, so
//! on the ground, in the mode with the altitude, it is silent.
//!
//! **An aircraft of the simulator may have a transponder of its own**, with a panel and knobs of
//! its own. Neither knows of the other, and they can have different codes. Nobody in the simulator
//! makes anything of a code today, so nothing outside the cockpit differs by it. Once somebody
//! there does, a controller for one, the simulator has to be told which of the two is meant.

use avionics_base::readings::{Message, Reading, Transponder, UnitKind};
use avionics_base::transponder::{Code, Mode, Squawk, Working};
use sim_avionics_bay::Readings;
use sim_transponder as sim;

use crate::sensors::instant;

/// Why nothing is asked of the transponder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no such transponder is fitted")]
pub struct NoTransponder;

/// The unit with its settings.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Set {
    unit: sim::Transponder,
    mode: Mode,
    /// The key for the identification was pressed since the last step.
    is_pressed: bool,
    /// The way from a radar could not be worked out, and nobody was answered since.
    is_unsure: bool,
}

impl Set {
    pub(crate) fn new(code: Code, mode: Mode) -> Self {
        Self {
            unit: unit(code.digits()),
            mode,
            is_pressed: false,
            is_unsure: false,
        }
    }

    /// Takes what is asked of it. The press waits for the next step, which has the instant.
    pub(crate) fn ask(&mut self, squawk: &Squawk) {
        if let Some(code) = squawk.code {
            turn_to(&mut self.unit, code.digits());
        }
        self.mode = squawk.mode.unwrap_or(self.mode);
        self.is_pressed |= squawk.ident;
    }

    /// Answers the radars of this step, and says how it is.
    pub(crate) fn answer(&mut self, readings: &Readings<'_>) -> Message<Transponder> {
        let antenna = &readings.antenna;
        let at = antenna.at;
        let on_ground = readings.airframe.gear_wow.contains(&true);
        let working = match self.mode {
            Mode::Standby => Working::Standby,
            Mode::On => Working::On,
            Mode::Altitude if on_ground => Working::Ground,
            Mode::Altitude => Working::Altitude,
        };
        self.unit.mode = match working {
            Working::Standby | Working::Ground => sim::Mode::Standby,
            Working::On => sim::Mode::On,
            Working::Altitude => sim::Mode::Altitude,
        };
        // One that is silent has no answers to mark, and the press is lost.
        if std::mem::take(&mut self.is_pressed) {
            self.unit.identify(at);
        }
        let before = self.unit.replying(at);
        let heard = (self.unit).listen(at, &antenna.position, antenna.geoid_m, readings.around);
        let replying = self.unit.replying(at);
        // Between two sweeps nothing is worked out and nothing fails, so only a new answer tells
        // that the ways are there again.
        let is_unsure = heard.is_err() || (self.is_unsure && (before || !replying));
        self.is_unsure = is_unsure && self.unit.mode.answers();
        let body = Transponder {
            code: Code::from_digits(self.unit.code()).map_or(Reading::no_data(), Reading::told),
            mode: Reading::told(self.mode),
            working: Reading::told(working),
            replying: if self.is_unsure && !replying {
                Reading::no_data()
            } else {
                Reading::told(replying)
            },
            identifying: Reading::told(self.unit.identifying(at)),
            is_on: Reading::told(true),
            testing: Reading::told(false),
        };
        Message::measured(instant(at), UnitKind::Transponder, 1, body)
    }

    /// Forgets what it heard and what was pressed, which belong to another flight. The code and
    /// the mode stay.
    pub(crate) fn forget(&mut self) {
        *self = Self {
            unit: unit(self.unit.code()),
            mode: self.mode,
            is_pressed: false,
            is_unsure: false,
        };
    }
}

/// A unit that has heard nothing yet and answers with these digits.
fn unit(digits: [u8; 4]) -> sim::Transponder {
    let mut unit = sim::Transponder::default();
    turn_to(&mut unit, digits);
    unit
}

/// Turns each knob of `unit` to its digit.
fn turn_to(unit: &mut sim::Transponder, digits: [u8; 4]) {
    for (place, (digit, stands_at)) in digits.into_iter().zip(unit.code()).enumerate() {
        unit.turn(place, i16::from(digit) - i16::from(stands_at));
    }
}
