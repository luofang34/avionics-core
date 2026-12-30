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
    nose: NosePushes,
    /// For how long the aircraft has been too slow.
    slow_for: Held,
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
            nose: NosePushes::default(),
            slow_for: Held::new(),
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

    /// It pushes, and that can lead to the aircraft being levelled.
    const fn counts(&self, rule: &LevelRule) -> bool {
        let nose = &self.nose;
        let is_only_slow = nose.high.is_none() && nose.low.is_none() && nose.fast.is_none();
        let nose_counts = self.push.pitch.is_some() && (rule.counts_slow || !is_only_slow);
        self.push.roll.is_some() || nose_counts
    }

    pub(super) fn release(&mut self) {
        self.let_go();
        self.is_high_enough = false;
        self.held = Held::new();
    }

    /// Pushes no longer, and forgets for how long it has.
    fn let_go(&mut self) {
        self.push = EnvelopePush::default();
        self.nose = NosePushes::default();
        self.slow_for = Held::new();
        self.window.clear();
    }

    /// How hard the nose is pushed down for a low airspeed at `tick`, if it is.
    fn slow(&mut self, tick: &Tick, situation: &Situation<'_>, air: &AirState) -> Option<f64> {
        let rules = situation.of.stability?;
        let (is_slow, after) = match rules.slow {
            SlowPush::Airspeed { limit_kt, after } => (air.ias_kt < limit_kt.from, after),
            SlowPush::StallWarning { after, .. } => (situation.is_stalling, after),
        };
        // A low speed is left alone while the height over the ground is not known: it may be a
        // landing.
        let is_landing = situation.above_ground_ft.is_none() || !situation.is_place_trusted;
        let slow_for = self.slow_for.step(tick, is_slow && !is_landing);
        let begins = slow_for.is_some_and(|slow_for| slow_for >= after);
        let was = self.nose.slow;
        if is_landing || !(begins || was.is_some()) {
            return None;
        }
        match rules.slow {
            SlowPush::Airspeed { limit_kt, .. } => {
                strength_below(&rules, air.ias_kt, limit_kt, was)
            }
            SlowPush::StallWarning { strength, .. } => is_slow.then_some(strength),
        }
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
        let pushes = self.counts(rule);
        self.window.step(tick, pushes);
        self.window.pushed(rule.within) >= rule.after && self.may_level
    }
}

/// How hard `value` is pushed back at `limit`, if it is. `was` is how hard it was until now.
fn strength_at(rules: &Stability, value: f64, limit: PushLimit, was: Option<f64>) -> Option<f64> {
    let begins = if was.is_some() {
        limit.until
    } else {
        limit.from
    };
    if value <= begins {
        return None;
    }
    let was_greatest = was.is_some_and(|was| was >= 1.0);
    if rules.keeps_greatest && was_greatest && value > limit.from {
        return Some(1.0);
    }
    Some(((value - limit.until) / (limit.full - limit.until)).clamp(0.0, 1.0))
}

/// The same at one that grows downward.
fn strength_below(
    rules: &Stability,
    value: f64,
    limit: PushLimit,
    was: Option<f64>,
) -> Option<f64> {
    strength_at(rules, -value, limit.mirrored(), was)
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
            guard.let_go();
            return;
        }
        let slow = guard.slow(tick, situation, air);
        guard.nose = guard.nose.go_on(rules, state, air, slow);
        guard.push = EnvelopePush {
            roll: push_roll(rules, state, guard.push.roll),
            pitch: guard.nose.push(rules, state),
        };
        let levels = guard.has_pushed_enough(tick, &rules.level);
        if levels && self.level(situation, state).is_ok() {
            self.protection.levels = true;
            self.protection.let_go();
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
    let strength = strength_at(rules, state.roll_deg.abs(), rules.bank_deg, was)?;
    Some(Push {
        toward_deg: rules.bank_deg.until * state.roll_deg.signum(),
        strength,
    })
}

/// How hard each limit of the nose is pushed back at, while it is: down from too steep a pitch and
/// too low an airspeed, up from the other two.
///
/// Each has its own, for a push that has begun at one limit does not begin those at the others.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
struct NosePushes {
    high: Option<f64>,
    slow: Option<f64>,
    low: Option<f64>,
    fast: Option<f64>,
}

impl NosePushes {
    /// The next ones, with that for a low airspeed.
    fn go_on(&self, rules: &Stability, state: &State, air: &AirState, slow: Option<f64>) -> Self {
        let pushes = Self {
            high: strength_at(rules, state.pitch_deg, rules.nose_up_deg, self.high),
            slow,
            low: strength_below(rules, state.pitch_deg, rules.nose_down_deg, self.low),
            fast: strength_at(rules, air.ias_kt, rules.fast_kt, self.fast),
        };
        // Nothing is pushed when it is both, which no pitch would mend.
        let is_both = pushes.down().is_some() && pushes.up().is_some();
        if is_both { Self::default() } else { pushes }
    }

    fn down(&self) -> Option<f64> {
        greater(self.high, self.slow)
    }

    fn up(&self) -> Option<f64> {
        greater(self.low, self.fast)
    }

    fn push(&self, rules: &Stability, state: &State) -> Option<Push> {
        let (high, low) = (rules.nose_up_deg, rules.nose_down_deg);
        let down = self.down().map(|strength| Push {
            toward_deg: state.pitch_deg.min(high.from) - (high.from - high.until),
            strength,
        });
        let up = self.up().map(|strength| Push {
            toward_deg: state.pitch_deg.max(low.from) + (low.until - low.from),
            strength,
        });
        down.or(up)
    }
}

fn greater(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}
