// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Steering by hand while the autopilot stays engaged.
//!
//! While the crew holds the button the servos let go, and the director goes with the aircraft. When
//! they let go of it, the modes that keep what the aircraft does take that from it anew. The others
//! lead back to what they fly.

use avionics_base::step::Timer;
use serde::{Deserialize, Serialize};

use super::laws::State;
use super::{Autopilot, Situation};
use crate::demand::Commands;
use crate::modes::{Lateral, Vertical};

/// The button to steer by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(super) struct Hand {
    /// It was held at the last step.
    is_held: bool,
    /// An altitude has been reached by itself since it was pressed. That is kept, wherever the
    /// crew lets go of the button.
    pub(super) has_levelled: bool,
}

impl Autopilot {
    /// Does what comes with the button when it is pressed, and when it is let go.
    pub(super) fn steer(&mut self, situation: &Situation<'_>, state: &State) {
        let is_held = situation.servos.is_steered;
        let was_held = core::mem::replace(&mut self.hand.is_held, is_held);
        if is_held && !was_held {
            self.hand.has_levelled = false;
            self.turn_on(state);
            // Whoever moves the aircraft in a go-around has other plans.
            if self.lateral == Lateral::GoAround {
                self.select_lateral(Lateral::Roll, state);
            }
            if self.vertical == Vertical::GoAround {
                self.select_vertical(Vertical::Pitch, state);
            }
        } else if was_held && !is_held && self.director {
            if self.lateral == Lateral::Roll {
                self.keep_bank(state);
            }
            if !self.hand.has_levelled {
                self.keep_present(state);
                self.flashing.reference = Some(Timer::new());
            }
        }
    }

    /// What the director asks for in place of `asked` while the crew steers: the attitude that the
    /// aircraft has, but on the way down to a runway, and for a bank that leads somewhere.
    pub(super) const fn beside_hand(&self, asked: Commands, state: &State) -> Commands {
        let is_bank_kept = matches!(self.lateral, Lateral::Roll);
        Commands {
            roll_deg: if is_bank_kept {
                state.roll_deg
            } else {
                asked.roll_deg
            },
            pitch_deg: if self.vertical.is_approach_path() {
                asked.pitch_deg
            } else {
                state.pitch_deg
            },
        }
    }
}
