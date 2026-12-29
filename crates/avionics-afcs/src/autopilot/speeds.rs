// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot does when it is about to fly too slow or too fast.

use core::time::Duration;

use super::capture::THERE_FT;
use super::laws::AirState;
use super::{Autopilot, Situation};
use crate::installation::{SlowEnd, SlowRule, SlowSign};
use crate::shown::{SetBack, SpeedLimit, SpeedShown};

/// How far past the speed it holds the aircraft is quicker or slower than that, knots. A speed
/// that is held swings by up to 0.6 of them. Were this less, holding it would let go of it.
const PAST_KT: f64 = 1.0;

/// The airspeed at which it is too slow, and the one to come to before the mode goes on.
fn slowest_kt(rule: &SlowRule) -> Option<[f64; 2]> {
    match (rule.begins, rule.ends) {
        (SlowSign::Airspeed(from), SlowEnd::Airspeed(until)) => Some([from, until]),
        _ => None,
    }
}

/// What the crew is told of a low airspeed, before the nose goes down for it: that it is reached,
/// or else that it soon will be. `was` is what it was told at the last step.
fn told(rule: &SlowRule, was: SpeedShown, air: &AirState) -> SpeedShown {
    let is_down_to = |airspeed_kt: f64, was_so: bool| {
        let from_kt = rule.told_at_kt;
        airspeed_kt <= from_kt || (was_so && airspeed_kt < from_kt + PAST_KT)
    };
    if is_down_to(air.ias_kt, was.beyond == Some(SpeedLimit::Slowest)) {
        return SpeedShown {
            beyond: Some(SpeedLimit::Slowest),
            ..SpeedShown::default()
        };
    }
    let soon_kt = |ahead: Duration| air.ias_kt + air.accel_kt_s * ahead.as_secs_f64();
    let is_near = |ahead| is_down_to(soon_kt(ahead), was.nears_slowest);
    SpeedShown {
        nears_slowest: rule.told_ahead.is_some_and(is_near),
        ..SpeedShown::default()
    }
}

impl Autopilot {
    /// The aircraft is too fast, whoever flies it: at the greatest speed the autopilot flies
    /// at, or not yet brought well inside again by it.
    pub(super) fn is_too_fast(&self, situation: &Situation<'_>, air: Option<&AirState>) -> bool {
        let fastest = situation.of.speeds.fast.from_kt;
        self.speed.beyond == Some(SpeedLimit::Fastest)
            || air.is_some_and(|air| air.ias_kt >= fastest)
    }

    /// Which of the active modes wait until the aircraft is fast enough again.
    pub(super) fn set_back(&self) -> Option<SetBack> {
        let is_slow = self.speed.beyond == Some(SpeedLimit::Slowest);
        let slow = self.of.get().speeds.slow;
        slow.filter(|_| self.speed.acts && is_slow)?.rule.sets_back
    }

    /// The `pitch` that keeps an airspeed, but the one to fly level by where that would lead away
    /// from the selected altitude and the installation does not have it.
    pub(super) fn not_away(&self, pitch: f64, situation: &Situation<'_>, air: &AirState) -> f64 {
        let is_bound = situation.of.rules.airspeed_never_leads_away;
        let selected_ft = situation.selected.altitude_ft.filter(|_| is_bound);
        let Some(to_go_ft) = selected_ft.map(|selected| selected - air.altitude_ft) else {
            return pitch;
        };
        let level = self.laws.pitch_for_climb(air, 0.0);
        let not_down = if to_go_ft > -THERE_FT {
            pitch.max(level)
        } else {
            pitch
        };
        if to_go_ft < THERE_FT {
            not_down.min(level)
        } else {
            not_down
        }
    }

    /// The pitch of the vertical mode, unless the autopilot has come to the slowest or the
    /// fastest speed it flies at. From there it brings the speed well inside again before
    /// the mode goes on, whatever the mode wants. A pilot who flies by hand is not held back
    /// from the slowest, and from the fastest only where the installation has it so.
    pub(super) fn within_speeds(
        &mut self,
        pitch: f64,
        situation: &Situation<'_>,
        air: Option<&AirState>,
    ) -> f64 {
        let was = core::mem::take(&mut self.speed);
        let directs = !situation.on_ground && !situation.servos.is_steered;
        let Some(air) = air.filter(|_| directs) else {
            return pitch;
        };
        let speeds = &situation.of.speeds;
        let slowest = speeds.slow.map(|slow| slow.rule).filter(|_| self.engaged);
        let slow = slowest.as_ref().and_then(slowest_kt);
        let fast = speeds.fast;
        let has_fastest = fast.modes.has(self.vertical) && (self.engaged || fast.by_hand);
        let limit = if slow.is_some_and(|[slowest, _]| air.ias_kt <= slowest) {
            Some(SpeedLimit::Slowest)
        } else if has_fastest && air.ias_kt >= fast.from_kt {
            Some(SpeedLimit::Fastest)
        } else {
            was.beyond.filter(|limit| match limit {
                _ if !was.acts => false,
                SpeedLimit::Slowest => {
                    slow.is_some_and(|[_, quick_again]| air.ias_kt < quick_again + PAST_KT)
                }
                SpeedLimit::Fastest => has_fastest && air.ias_kt > fast.until_kt - PAST_KT,
            })
        };
        self.speed = match limit {
            Some(_) => SpeedShown {
                nears_slowest: false,
                beyond: limit,
                acts: true,
            },
            None => slowest.map_or_else(SpeedShown::default, |rule| told(&rule, was, air)),
        };
        match (limit, slow) {
            (Some(SpeedLimit::Slowest), Some([_, quick_again])) => {
                self.laws.pitch_for_speed(air, quick_again).min(pitch)
            }
            (Some(SpeedLimit::Fastest), _) => {
                self.laws.pitch_for_speed(air, fast.until_kt).max(pitch)
            }
            (None | Some(SpeedLimit::Slowest), _) => pitch,
        }
    }
}
