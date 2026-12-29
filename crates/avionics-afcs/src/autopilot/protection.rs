// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Envelope protection: the servos push back when the pilot flies past its limits.

use avionics_base::step::{Held, Tick};
use serde::{Deserialize, Serialize};

use super::laws::{AirState, State};
use super::{Autopilot, Situation, Test};
use crate::demand::{EnvelopePush, Push};
use crate::installation::{LevelRule, PushLimit, SlowPush, Stability};

mod window;

pub(crate) use window::LONGEST;
use window::Window;

/// The state of envelope protection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Guard {
    /// The pilot has left it on.
    pub(super) is_on: bool,
    /// The aircraft is high enough for it.
    is_high_enough: bool,
    push: EnvelopePush,
    may_level: bool,
    held: Held,
    window: Window,
    /// It has engaged the autopilot to level the aircraft, which that still does.
    pub(super) levels: bool,
}

impl Default for Guard {
    fn default() -> Self {
        Self {
            is_on: true,
            is_high_enough: false,
            push: EnvelopePush::default(),
            may_level: false,
            held: Held::new(),
            window: Window::default(),
            levels: false,
        }
    }
}

impl Guard {
    /// The force being applied.
    pub(super) const fn push(&self) -> EnvelopePush {
        self.push
    }

    const fn is_pushing(&self) -> bool {
        self.push.roll.is_some() || self.push.pitch.is_some()
    }

    pub(super) fn release(&mut self) {
        self.push = EnvelopePush::default();
        self.is_high_enough = false;
        self.held = Held::new();
        self.window.clear();
    }

    /// It waits for a height only while there is one to wait for. Without, it watches at
    /// once, but levels only where no height limits that.
    fn arm(&mut self, rules: &Stability, above_ground_ft: Option<f64>) {
        match above_ground_ft {
            Some(height) if height < rules.ends_below_ft => self.is_high_enough = false,
            Some(height) if height <= rules.watches_above_ft => {}
            _ => self.is_high_enough = true,
        }
        match (rules.level.heights, above_ground_ft) {
            (None, _) => self.may_level = true,
            (Some(_), None) => self.may_level = false,
            (Some(limits), Some(height)) if height > limits.above_ft => self.may_level = true,
            (Some(limits), Some(height)) if height < limits.below_ft => self.may_level = false,
            (Some(_), Some(_)) => {}
        }
    }

    /// The servos have pushed for so long within the window, up to `tick`, that the aircraft is
    /// to be levelled.
    fn has_pushed_enough(&mut self, tick: &Tick, rule: &LevelRule) -> bool {
        let pushes = self.is_pushing();
        self.window.step(tick, pushes);
        self.window.pushed(rule.within) >= rule.after && self.may_level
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

/// How hard `value` is pushed back at `limit`, which grows upward.
fn strength_at(value: f64, limit: PushLimit, was: Option<f64>) -> Option<f64> {
    strength(value, limit.from, limit.from - limit.until, was)
}

/// The same at one that grows downward.
fn strength_below(value: f64, limit: PushLimit, was: Option<f64>) -> Option<f64> {
    strength(-value, -limit.from, limit.until - limit.from, was)
}

impl Autopilot {
    /// Envelope protection would push now, were the aircraft beyond a limit: it is on, has the
    /// servos to itself, and is in the attitudes they work in.
    ///
    /// That it waits for the test of the servos is assumed, and not written in 190-02291-02:
    /// until the test is over they are not known to work.
    pub(super) fn watches(&self, situation: &Situation<'_>) -> bool {
        let Some((rules, state)) = situation.of.stability.zip(situation.state()) else {
            return false;
        };
        let servos = situation.servos;
        self.protection.is_on
            && self.protection.is_high_enough
            && servos.fly
            && self.test == Test::Passed
            && flies(&rules, &state)
            && state.is_within(&situation.of.steepest)
            && !servos.disconnect_held
            && !servos.is_steered
            && !self.engaged
    }

    /// Pushes back at the edge of the envelope, which only the attitude and the airspeed
    /// together show.
    pub(super) fn protect(&mut self, tick: &Tick, situation: &Situation<'_>, state: &State) {
        let (Some(air), Some(rules)) = (&state.air, &situation.of.stability) else {
            self.protection.release();
            return;
        };
        let servos = situation.servos;
        let guard = &mut self.protection;
        guard.arm(rules, situation.above_ground_ft);
        let is_held = servos.disconnect_held && !situation.on_ground;
        let held = guard.held.step(tick, is_held);
        if held
            .zip(rules.off_after)
            .is_some_and(|(held, off)| held >= off)
        {
            guard.is_on = false;
        }
        let watches = self.watches(situation);
        let guard = &mut self.protection;
        if !watches {
            guard.push = EnvelopePush::default();
            guard.window.clear();
            return;
        }
        let was = guard.push;
        // A low speed is left alone while the height over the ground is not known: it may be a
        // landing.
        let is_landing = situation.above_ground_ft.is_none() || !situation.is_place_trusted;
        guard.push = EnvelopePush {
            roll: push_roll(rules, state, was.roll),
            pitch: push_pitch(rules, state, air, is_landing, was.pitch),
        };
        let levels = guard.has_pushed_enough(tick, &rules.level);
        if levels && self.level(situation, state).is_ok() {
            self.protection.levels = true;
            self.protection.push = EnvelopePush::default();
            self.protection.window.clear();
        }
    }
}

/// The aircraft flies, as far as the `rules` ask for that, and what the air says is known.
fn flies(rules: &Stability, state: &State) -> bool {
    let Some(air) = &state.air else {
        return false;
    };
    rules.in_flight.is_none_or(|speeds| {
        let over_ground_kt = state.ground_speed_kt.unwrap_or(0.0);
        over_ground_kt > speeds.ground_speed_kt || air.tas_kt > speeds.true_airspeed_kt
    })
}

fn push_roll(rules: &Stability, state: &State, was: Option<Push>) -> Option<Push> {
    let was = was.map(|push| push.strength);
    let strength = strength_at(state.roll_deg.abs(), rules.bank_deg, was)?;
    Some(Push {
        toward_deg: rules.bank_deg.until * state.roll_deg.signum(),
        strength,
    })
}

/// The nose is pushed down from too steep a pitch and too low a speed, and up from the
/// other two. Nothing is pushed when it is both, which no pitch would mend.
fn push_pitch(
    rules: &Stability,
    state: &State,
    air: &AirState,
    is_landing: bool,
    was: Option<Push>,
) -> Option<Push> {
    let (high, low) = (rules.nose_up_deg, rules.nose_down_deg);
    let pushed = |down: bool| {
        was.filter(|push| (push.toward_deg < state.pitch_deg) == down)
            .map(|push| push.strength)
    };
    let (down, up) = (pushed(true), pushed(false));
    let slow = match rules.slow {
        SlowPush::Airspeed { limit_kt, .. } if !is_landing => {
            strength_below(air.ias_kt, limit_kt, down)
        }
        SlowPush::Airspeed { .. } | SlowPush::StallWarning { .. } => None,
    };
    let nose_high = greater(strength_at(state.pitch_deg, high, down), slow);
    let nose_low = greater(
        strength_below(state.pitch_deg, low, up),
        strength_at(air.ias_kt, rules.fast_kt, up),
    );
    match (nose_high, nose_low) {
        (Some(strength), None) => Some(Push {
            toward_deg: state.pitch_deg.min(high.from) - (high.from - high.until),
            strength,
        }),
        (None, Some(strength)) => Some(Push {
            toward_deg: state.pitch_deg.max(low.from) + (low.until - low.from),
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
