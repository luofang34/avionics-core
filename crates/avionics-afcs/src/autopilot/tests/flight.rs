// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! An autopilot that is stepped and pressed, with what is read around it.

use core::time::Duration;

use avionics_base::command::carry_out;
use avionics_base::step::Clock;
use avionics_base::time::{STEP, Time};

use super::super::Autopilot;
use super::given::{self, NOW, cruise, servos};
use crate::answer::Causes;
use crate::inputs::{Given, Inputs};
use crate::installation::Installation;
use crate::keys::{Event, Key, Refusal};
use crate::shown::Shown;

/// An autopilot in level flight, and its time.
#[derive(Clone)]
pub(super) struct Flight {
    pub(super) autopilot: Autopilot,
    clock: Clock,
    now: Time,
    pub(super) inputs: Inputs,
}

impl Flight {
    pub(super) fn of(installation: Installation) -> Self {
        let mut flight = Self {
            autopilot: Autopilot::tested(installation.checked().unwrap()),
            clock: Clock::new(),
            now: NOW,
            inputs: cruise(),
        };
        flight.step();
        flight
    }

    /// Flies on by a step, with all that is read as it was. The turn to the selected heading is
    /// kept as a deck keeps it.
    pub(super) fn step(&mut self) {
        self.step_after(STEP);
    }

    /// Flies on by one step only, though so much `time` has gone by since the last one.
    pub(super) fn step_after(&mut self, time: Duration) {
        self.now = self.now.after(time);
        self.inputs = given::read_anew(&self.inputs, self.now);
        let tick = self.clock.tick(self.now).unwrap();
        let answer = self.autopilot.step(&tick, &self.inputs);
        let turn_deg = &mut self.inputs.selected.heading_turn_deg;
        *turn_deg = answer.heading_turn_deg.unwrap_or(*turn_deg);
    }

    pub(super) fn press(&mut self, key: Key) -> Result<(), Refusal> {
        let given = Given {
            now: self.now,
            inputs: &self.inputs,
        };
        carry_out(&mut self.autopilot, &key, &given).map(|_| ())
    }

    pub(super) fn tell(&mut self, event: Event) {
        let given = Given {
            now: self.now,
            inputs: &self.inputs,
        };
        let _answer = self.autopilot.tell(event, &given);
    }

    pub(super) fn shown(&self) -> Shown {
        self.autopilot.shown()
    }

    /// What the crew is told of.
    pub(super) fn causes(&self) -> Causes {
        self.autopilot.causes()
    }

    /// The servos are ready, or are not, from the next step on.
    pub(super) fn find_servos(&mut self, are_ready: bool) {
        self.inputs.servos = servos(are_ready);
        self.step();
    }
}
