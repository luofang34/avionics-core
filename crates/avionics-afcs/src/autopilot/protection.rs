// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Envelope protection: the servos push back when the pilot flies past its limits.

use alloc::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::limits::AutopilotLimits;

use super::laws::{AirState, State};
use super::{Afcs, Situation};

/// Protection arms above this height over the ground, feet.
const ARM_ABOVE_FT: f64 = 500.0;
/// Protection disarms below this height, feet.
const DISARM_BELOW_FT: f64 = 200.0;
/// The autopilot may level the aircraft once it has been above this height, feet.
const LEVEL_ABOVE_FT: f64 = 2_000.0;
/// The autopilot no longer levels the aircraft below this height, feet.
const LEVEL_BELOW_FT: f64 = 1_500.0;
/// Seconds of pushing within the window that engage the autopilot.
const LEVEL_AFTER_S: f64 = 10.0;
/// The window, seconds.
const WINDOW_S: f64 = 20.0;
/// The force changes over this much either side of a pitch limit, degrees.
const PITCH_MARGIN_DEG: f64 = 5.0;
/// The force changes over this much either side of a speed limit, knots.
const SPEED_MARGIN_KT: f64 = 5.0;
/// Holding the disconnect button this long in flight turns protection off, seconds.
const HOLD_TO_DISABLE_S: f64 = 5.0;

/// Largest share of a control that the servos take against the pilot: enough to feel and to
/// fly back with, and less than an arm.
const PUSH_SHARE: f64 = 0.45;

/// The force the servos apply against the pilot about one axis.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Push {
    /// Attitude being pushed back to, degrees.
    pub toward_deg: f64,
    /// How hard, from the least force at 0 to the greatest at 1.
    pub strength: f64,
}

impl Push {
    /// The share of the control that this force takes: it grows with how far the limit is
    /// exceeded.
    #[must_use]
    pub fn share(&self) -> f64 {
        // A strength that is no number gives none.
        if self.strength > 0.0 {
            PUSH_SHARE * self.strength.min(1.0)
        } else {
            0.0
        }
    }
}

/// The force the servos apply against the pilot.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct EnvelopePush {
    /// Against the bank.
    pub roll: Option<Push>,
    /// Against the pitch, or the pitch that lets the airspeed run away.
    pub pitch: Option<Push>,
}

impl EnvelopePush {
    /// The servos are pushing.
    #[must_use]
    pub const fn active(&self) -> bool {
        self.roll.is_some() || self.pitch.is_some()
    }
}

/// The state of envelope protection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvelopeProtection {
    /// The pilot has left it on.
    pub enabled: bool,
    /// It watches the envelope.
    pub armed: bool,
    push: EnvelopePush,
    may_level: bool,
    held_s: f64,
    /// Lengths of the steps in the window and whether each was spent pushing.
    window: VecDeque<(f32, bool)>,
}

impl Default for EnvelopeProtection {
    fn default() -> Self {
        Self {
            enabled: true,
            armed: false,
            push: EnvelopePush::default(),
            may_level: false,
            held_s: 0.0,
            window: VecDeque::new(),
        }
    }
}

impl EnvelopeProtection {
    /// The force being applied.
    #[must_use]
    pub const fn push(&self) -> EnvelopePush {
        self.push
    }

    pub(super) fn release(&mut self) {
        self.push = EnvelopePush::default();
        self.armed = false;
        self.window.clear();
    }

    /// It waits for a height only while there is one to wait for. Without, it watches at
    /// once, but never levels.
    fn arm(&mut self, above_ground_ft: Option<f64>) {
        let Some(height) = above_ground_ft else {
            self.armed = true;
            self.may_level = false;
            return;
        };
        if height > ARM_ABOVE_FT {
            self.armed = true;
        } else if height < DISARM_BELOW_FT {
            self.armed = false;
        }
        if height > LEVEL_ABOVE_FT {
            self.may_level = true;
        } else if height < LEVEL_BELOW_FT {
            self.may_level = false;
        }
    }

    /// Seconds of the last twenty spent pushing, after a step of `dt_s`. A step in which no
    /// time passes is not kept: nothing would ever push it out of the window again.
    fn pushed_s(&mut self, dt_s: f64) -> f64 {
        if dt_s > 0.0 {
            self.window.push_back((dt_s as f32, self.push.active()));
        }
        let mut total: f64 = self.window.iter().map(|(step, _)| f64::from(*step)).sum();
        while total > WINDOW_S {
            let Some((step, _)) = self.window.pop_front() else {
                break;
            };
            total -= f64::from(step);
        }
        let pushing = self.window.iter().filter(|(_, pushing)| *pushing);
        pushing.map(|(step, _)| f64::from(*step)).sum()
    }
}

/// How hard `value` is pushed back from its `limit`, if it is. Pushing begins at the limit
/// and ends `margin` inside it; the force grows from there to its greatest `margin` past
/// the limit, and then stays so until the value is inside the limit again.
fn strength(value: f64, limit: f64, margin: f64, was: Option<f64>) -> Option<f64> {
    let begins = if was.is_some() { limit - margin } else { limit };
    if value <= begins {
        return None;
    }
    if value > limit && was.is_some_and(|was| was >= 1.0) {
        return Some(1.0);
    }
    Some(((value - (limit - margin)) / (2.0 * margin)).clamp(0.0, 1.0))
}

impl Afcs {
    /// Envelope protection would push now, were the aircraft beyond a limit.
    pub fn protection_watches(&self, situation: &Situation<'_>) -> bool {
        let state = situation.state();
        state.is_some_and(|state| self.watches(situation, &state))
    }

    /// Protection is on, has the servos to itself, and is in the attitudes they work in.
    ///
    /// That it waits for the test of the servos is assumed, and not written in 190-02291-02:
    /// until the test is over they are not known to work.
    fn watches(&self, situation: &Situation<'_>, state: &State) -> bool {
        let servos = situation.servos;
        self.protection.enabled
            && self.protection.armed
            && servos.available
            && !self.testing
            && state.is_within(situation.limits)
            && !servos.disconnect_held
            && !self.engaged
    }

    /// Pushes back at the edge of the envelope, which only the attitude and the airspeed
    /// together show.
    pub(super) fn protect(&mut self, situation: &Situation<'_>, state: &State, dt_s: f64) {
        let Some(air) = &state.air else {
            self.protection.release();
            return;
        };
        let servos = situation.servos;
        let guard = &mut self.protection;
        guard.arm(situation.above_ground_ft);
        guard.held_s = if servos.disconnect_held && !situation.on_ground {
            guard.held_s + dt_s
        } else {
            0.0
        };
        if guard.held_s >= HOLD_TO_DISABLE_S {
            guard.enabled = false;
        }
        let watches = self.watches(situation, state);
        let guard = &mut self.protection;
        if !watches {
            guard.push = EnvelopePush::default();
            guard.window.clear();
            return;
        }
        let was = guard.push;
        let limits = situation.limits;
        let low_speed = situation.above_ground_ft.is_some();
        guard.push = EnvelopePush {
            roll: push_roll(limits, state, was.roll),
            pitch: push_pitch(limits, state, air, low_speed, was.pitch),
        };
        let levels = guard.pushed_s(dt_s) >= LEVEL_AFTER_S && guard.may_level;
        if levels && self.level(situation, state).is_ok() {
            self.protection.push = EnvelopePush::default();
            self.protection.window.clear();
        }
    }
}

fn push_roll(limits: &AutopilotLimits, state: &State, was: Option<Push>) -> Option<Push> {
    let [limit, release] = limits.protected_bank_deg;
    let was = was.map(|push| push.strength);
    let strength = strength(state.roll_deg.abs(), limit, limit - release, was)?;
    Some(Push {
        toward_deg: release * state.roll_deg.signum(),
        strength,
    })
}

/// The nose is pushed down from too steep a pitch and too low a speed, and up from the
/// other two. Nothing is pushed when it is both, which no pitch would mend. A low speed is
/// left alone while the height over the ground is not known: it may be a landing.
fn push_pitch(
    limits: &AutopilotLimits,
    state: &State,
    air: &AirState,
    low_speed: bool,
    was: Option<Push>,
) -> Option<Push> {
    let [low, high] = limits.protected_pitch_deg;
    let [slowest, fastest] = limits.protected_speed_kt;
    let pushed = |down: bool| {
        was.filter(|push| (push.toward_deg < state.pitch_deg) == down)
            .map(|push| push.strength)
    };
    let (down, up) = (pushed(true), pushed(false));
    let slow = || strength(-air.ias_kt, -slowest, SPEED_MARGIN_KT, down);
    let nose_high = greater(
        strength(state.pitch_deg, high, PITCH_MARGIN_DEG, down),
        low_speed.then(slow).flatten(),
    );
    let nose_low = greater(
        strength(-state.pitch_deg, -low, PITCH_MARGIN_DEG, up),
        strength(air.ias_kt, fastest, SPEED_MARGIN_KT, up),
    );
    match (nose_high, nose_low) {
        (Some(strength), None) => Some(Push {
            toward_deg: state.pitch_deg.min(high) - PITCH_MARGIN_DEG,
            strength,
        }),
        (None, Some(strength)) => Some(Push {
            toward_deg: state.pitch_deg.max(low) + PITCH_MARGIN_DEG,
            strength,
        }),
        _ => None,
    }
}

fn greater(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}
