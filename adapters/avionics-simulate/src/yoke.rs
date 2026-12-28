// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The buttons and switches of the yoke in the cockpit of the simulator, for a deck with an autopilot.
//!
//! The simulator names them only when a deck does. The keyboard finds the two buttons in every aircraft,
//! also in one whose model has none of them.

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
    held: [bool; CONTROLS.len()],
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
            held: [false; CONTROLS.len()],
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
            let now = wanted.read(values, nth).is_some_and(|state| state > 0.5);
            if std::mem::replace(held, now) == now {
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
        let mut all = CONTROLS.iter().zip(self.held);
        all.any(|((which, ..), held)| *which == input && held)
    }

    /// The controls that the simulator does not have, for the log of the deck.
    #[must_use]
    pub fn untold(&self) -> &[Untold] {
        self.wanted.untold()
    }
}
