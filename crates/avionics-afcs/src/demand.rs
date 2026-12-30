// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot asks of the servos.

use avionics_base::readings::TrimWay;
use serde::{Deserialize, Serialize};

/// The attitude that the director asks for.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Commands {
    /// Bank, right wing down.
    pub roll_deg: f64,
    /// Pitch, nose up.
    pub pitch_deg: f64,
}

/// The force of a servo against the pilot's hand, about one axis.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Push {
    /// The attitude that it pushes back to.
    pub toward_deg: f64,
    /// How hard, from nothing at 0 to the greatest at 1. How strong a servo then is belongs to
    /// the aircraft.
    pub strength: f64,
}

impl Push {
    /// The share that it has of a servo, where the aircraft gives the strongest push the share
    /// `greatest`. None where that is nothing, or one of the two is no number: it is no push then.
    #[must_use]
    pub fn share_of(&self, greatest: f64) -> Option<f64> {
        Some(part(self.strength)? * part(greatest)?)
    }
}

/// A part of a whole. None where it is nothing or no number.
fn part(value: f64) -> Option<f64> {
    (value > 0.0).then(|| value.min(1.0))
}

/// What the envelope protection pushes against.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct EnvelopePush {
    /// The bank.
    pub roll: Option<Push>,
    /// The pitch, or the pitch that lets the airspeed run away.
    pub pitch: Option<Push>,
}

/// What the motor of the pitch trim is to do.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum TrimDemand {
    /// Nothing: nobody asks for it, or it must not run.
    #[default]
    Off,
    /// To take away by itself what the pitch servo has to hold.
    Automatic,
    /// To run as the crew holds the switch on the yoke.
    ByHand {
        /// Which way.
        way: TrimWay,
        /// How fast, as a share of the fastest: more than 0, and 1 at most.
        rate: f64,
    },
}

/// What the servos are to do until the next step. The default asks for nothing and leaves them
/// without power.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ServoDemand {
    /// They may have power. While the crew holds the disconnect button they have none, whatever
    /// else stands here.
    pub power: bool,
    /// The attitude to fly. None while the autopilot is not engaged, and while the crew steers by
    /// hand with the autopilot engaged.
    pub follow: Option<Commands>,
    /// The force against the pilot. There is none while the autopilot is engaged.
    pub push: EnvelopePush,
    /// The yaw damper is to work.
    pub yaw: bool,
    /// The pitch trim.
    pub trim: TrimDemand,
}

#[cfg(test)]
mod tests;
