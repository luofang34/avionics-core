// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The push of the envelope protection.

use avionics_afcs::demand::{EnvelopePush, Push};

use crate::gains::CheckedGains;
use crate::law::{Seen, Step};

/// A smaller share of a control than this nobody feels. The autopilot ends a push only inside the
/// limit, which a bank that its weakest push brings there comes ever nearer to and may never
/// reach. The servos have let go by then, or the pilot would not have the controls alone again.
const LEAST: f64 = 0.001;

/// The servos while the envelope protection pushes against the pilot's hand. They take a part of
/// each control that grows with how far the limit is exceeded, and the hand keeps the rest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Protection {
    gains: CheckedGains,
    /// The bank and the pitch a step ago, while they push.
    before: Option<[f64; 2]>,
    /// What has added up with time.
    held: [f64; 2],
}

impl Protection {
    /// Servos that do not push yet.
    #[must_use]
    pub const fn new(gains: CheckedGains) -> Self {
        Self {
            gains,
            before: None,
            held: [0.0; 2],
        }
    }

    /// What is to be added to the ailerons and the elevator for `dt_s`, right and nose up
    /// positive, as the autopilot has `asked` by what is `seen`. Gives nothing while there is
    /// no push that could be felt, and never on the ground: where the ground is lower in the
    /// database than it is, an aircraft that is parked is taken for one that flies too slowly.
    pub fn push(&mut self, asked: &EnvelopePush, seen: &Seen, dt_s: f64) -> Option<[f64; 2]> {
        let gains = *self.gains.get();
        let step = Step::of(seen, self.before, &gains, dt_s);
        let asked = [asked.roll, asked.pitch];
        let share = |push: Push| push.share_of(gains.greatest_push);
        let most = asked.map(|push| push.and_then(share).unwrap_or(0.0));
        let is_felt = most.iter().any(|share| *share >= LEAST);
        let wheels = seen.airframe.map(|airframe| airframe.read_at(seen.now));
        let on_ground = wheels.and_then(|wheels| wheels.on_ground.known()) == Some(true);
        let Some(step) = step.filter(|_| is_felt && !on_ground) else {
            *self = Self::new(self.gains);
            return None;
        };
        let [roll, pitch] = asked.map(|push| push.map(|push| push.toward_deg));
        let [is_roll, is_pitch] = step.is;
        let to = [roll.unwrap_or(is_roll), pitch.unwrap_or(is_pitch)];
        self.before = Some(step.is);
        Some(step.toward(to, &gains, &mut self.held, most))
    }
}
