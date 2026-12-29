// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot does when it is about to fly too slow or too fast.

use super::capture::THERE_FT;
use super::laws::AirState;
use super::{Autopilot, Situation};
use crate::installation::{SlowEnd, SlowSign, SpeedLimits};
use crate::shown::SpeedLimit;

/// How far past the speed it holds the aircraft is quicker or slower than that, knots. A speed
/// that is held swings by up to 0.6 of them. Were this less, holding it would let go of it.
const PAST_KT: f64 = 1.0;

/// The airspeed at which it is too slow, and the one to come to before the mode goes on.
fn slowest_kt(speeds: &SpeedLimits) -> Option<[f64; 2]> {
    let rule = speeds.slow?.rule;
    match (rule.begins, rule.ends) {
        (SlowSign::Airspeed(from), SlowEnd::Airspeed(until)) => Some([from, until]),
        _ => None,
    }
}

impl Autopilot {
    /// The aircraft is too fast, whoever flies it: at the greatest speed the autopilot flies
    /// at, or not yet brought well inside again by it.
    pub(super) fn is_too_fast(&self, situation: &Situation<'_>, air: Option<&AirState>) -> bool {
        let fastest = situation.of.speeds.fast.from_kt;
        self.limit == Some(SpeedLimit::Fastest) || air.is_some_and(|air| air.ias_kt >= fastest)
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
        let held = self.limit.take();
        let directs = !situation.on_ground && !situation.servos.is_steered;
        let Some(air) = air.filter(|_| directs) else {
            return pitch;
        };
        let speeds = &situation.of.speeds;
        let slow = slowest_kt(speeds).filter(|_| self.engaged);
        let fast = speeds.fast;
        let has_fastest = fast.modes.has(self.vertical) && (self.engaged || fast.by_hand);
        self.limit = if slow.is_some_and(|[slowest, _]| air.ias_kt <= slowest) {
            Some(SpeedLimit::Slowest)
        } else if has_fastest && air.ias_kt >= fast.from_kt {
            Some(SpeedLimit::Fastest)
        } else {
            held.filter(|limit| match limit {
                SpeedLimit::Slowest => {
                    slow.is_some_and(|[_, quick_again]| air.ias_kt < quick_again + PAST_KT)
                }
                SpeedLimit::Fastest => has_fastest && air.ias_kt > fast.until_kt - PAST_KT,
            })
        };
        match (self.limit, slow) {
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
