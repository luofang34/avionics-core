// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Keys and events, each done whole or not at all.

use avionics_base::command::{Decide, Decided};

use super::{Autopilot, Situation};
use crate::answer::Answer;
use crate::inputs::Given;
use crate::keys::{Event, Key, Refusal};

/// What a key does to the autopilot, checked and found.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    after: Autopilot,
    answer: Answer,
}

impl Decide for Autopilot {
    type Command = Key;
    type Given<'g> = Given<'g>;
    type Change<'a> = Change;
    type Outcome = Answer;
    type Refusal = Refusal;

    fn decide(&self, key: &Key, given: &Given<'_>) -> Result<Change, Refusal> {
        let mut after = self.clone();
        let of = self.of;
        let controller = after.controller(given.inputs);
        let situation = Situation::read(given.inputs, given.now, controller, of.get());
        after.press(*key, &situation)?;
        after.look(&situation);
        let goes_around = *key == Key::TakeoffGoAround && !situation.on_ground;
        let answer = Answer {
            heading_turn_deg: None,
            fly_missed: goes_around && situation.plan.approach.is_some(),
            causes: after.causes(),
        };
        Ok(Change { after, answer })
    }

    fn make(&mut self, change: Decided<Change>) -> Answer {
        let Change { after, answer } = change.into_change();
        *self = after;
        answer
    }
}

impl Autopilot {
    /// Tells it what has happened.
    pub fn tell(&mut self, event: Event, given: &Given<'_>) -> Answer {
        let of = self.of;
        let controller = self.controller(given.inputs);
        let situation = Situation::read(given.inputs, given.now, controller, of.get());
        match event {
            Event::SourceChosen { from_plan } => self.source_chosen(from_plan, &situation),
            Event::StationTuned => self.station_tuned(&situation),
            Event::Glide(glide) if situation.of.fitted.glide => self.glide(glide, &situation),
            Event::VectorsToFinal => self.vectors_begin(&situation),
            Event::Glide(_) => {}
        }
        if let Some(state) = situation.state() {
            self.end_go_around(&situation, &state);
        }
        self.look(&situation);
        Answer {
            causes: self.causes(),
            ..Answer::default()
        }
    }
}
