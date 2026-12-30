// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The buttons and switches of the yoke in the cockpit of the simulator, for a deck with an autopilot.
//!
//! The simulator names them only when a deck does. The keyboard finds the two buttons in every aircraft,
//! also in one whose model has none of them.

use avionics_base::readings::{self, Message, Reading, TrimSwitch, UnitKind};
use avionics_base::time::Time;
use cockpit_link::{Yoke, YokeChange, YokeInput, YokeSide};
use sim_avionics_bay::{PanelControl, PanelUse, Signal, Untold, Wanted};

/// What an aircraft calls its yoke.
const YOKE: &str = "yoke";

/// What an aircraft calls each on its yoke, what a person does, and what the keyboard uses it as.
const CONTROLS: [(YokeInput, &str, &str, Option<PanelUse>); YokeInput::ALL.len()] = [
    (
        YokeInput::Disconnect,
        "disconnect",
        "Autopilot disconnect",
        Some(PanelUse::Disconnect),
    ),
    (YokeInput::TrimUp, "trim_up", "Pitch trim, nose up", None),
    (
        YokeInput::TrimDown,
        "trim_down",
        "Pitch trim, nose down",
        None,
    ),
    (
        YokeInput::GoAround,
        "go_around",
        "Go around",
        Some(PanelUse::GoAround),
    ),
];

/// What the hand holds on the yoke. It is a part of the deck's state and is copied with it.
#[derive(Debug, Clone, PartialEq)]
pub struct OnYoke {
    wanted: Wanted,
    /// None: the simulator does not tell of it.
    held: [Option<bool>; CONTROLS.len()],
}

impl OnYoke {
    /// What the deck names to the simulator before it is switched on, beside its own controls.
    #[must_use]
    pub fn controls() -> Vec<PanelControl> {
        let control = |(_, name, label, used_as): (_, &str, &str, Option<PanelUse>)| {
            let key = PanelControl::key(YOKE, name, label);
            match used_as {
                Some(used_as) => key.used_as(used_as),
                None => key,
            }
        };
        CONTROLS.into_iter().map(control).collect()
    }

    /// With nothing held, for a deck that is switched on and `told` of these signals.
    #[must_use]
    pub fn new(told: &[Signal]) -> Self {
        let signals = Self::controls().iter().map(PanelControl::signal).collect();
        Self {
            wanted: Wanted::among(told, signals),
            held: [None; CONTROLS.len()],
        }
    }

    /// What was pressed and let go since the last step, when the signals have `values` at this one. Of
    /// what the simulator does not tell now nothing is known, and it counts as let go: a hold must not
    /// outlast its button.
    pub fn since_last(&mut self, values: &[Option<f64>]) -> Vec<Yoke> {
        let wanted = &self.wanted;
        let inputs = CONTROLS.iter().zip(&mut self.held).enumerate();
        let changed = inputs.filter_map(|(nth, ((input, ..), held))| {
            // The states are `out` and `in`, in this order.
            let now = wanted.read(values, nth).map(|state| state > 0.5);
            let was = std::mem::replace(held, now) == Some(true);
            let now = now == Some(true);
            if was == now {
                return None;
            }
            Some(Yoke {
                side: YokeSide::Unknown,
                input: *input,
                change: if now {
                    YokeChange::Pressed
                } else {
                    YokeChange::Released
                },
            })
        });
        changed.collect()
    }

    /// Whether the hand held `input` at the last step.
    #[must_use]
    pub fn holds(&self, input: YokeInput) -> bool {
        self.told(input) == Some(true)
    }

    fn told(&self, input: YokeInput) -> Option<bool> {
        let mut all = CONTROLS.iter().zip(self.held);
        let its = all.find(|((which, ..), _)| *which == input);
        its.and_then(|(_, held)| held)
    }

    /// What was held at the last step, which was `at` this instant, as a deck with an autopilot reads it. Of
    /// an input that the simulator does not tell of there is no data, and it has no button to steer by hand
    /// with.
    ///
    /// A press is in one step at least: the simulator holds a short one until a step has seen it. The trim
    /// switch is one piece there, so that both of its halves are held or none.
    #[must_use]
    pub fn message(&self, at: Time) -> Message<readings::Yoke> {
        let told = |input| self.told(input).map_or(Reading::no_data(), Reading::told);
        let trim = self
            .told(YokeInput::TrimUp)
            .zip(self.told(YokeInput::TrimDown));
        let trim = trim.map(|(up, down)| TrimSwitch {
            arm: up || down,
            up,
            down,
        });
        let body = readings::Yoke {
            disconnect: told(YokeInput::Disconnect),
            steering: Reading::no_data(),
            go_around: told(YokeInput::GoAround),
            trim: trim.map_or(Reading::no_data(), Reading::told),
        };
        Message::measured(at, UnitKind::Yoke, 1, body)
    }

    /// The controls that the simulator does not have, for the log of the deck.
    #[must_use]
    pub fn untold(&self) -> &[Untold] {
        self.wanted.untold()
    }
}
