// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot does when it is about to fly too slow or too fast.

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

    /// The pitch of the vertical mode, unless the autopilot has come to the slowest or the
    /// fastest speed it flies at. From there it brings the speed well inside again before
    /// the mode goes on, whatever the mode wants. A pilot who flies by hand is not held back
    /// here.
    pub(super) fn within_speeds(
        &mut self,
        pitch: f64,
        situation: &Situation<'_>,
        air: Option<&AirState>,
    ) -> f64 {
        let held = self.limit.take();
        let flies = self.engaged && !situation.on_ground && !situation.servos.is_steered;
        let Some(air) = air.filter(|_| flies) else {
            return pitch;
        };
        let speeds = &situation.of.speeds;
        let (slow, fast) = (slowest_kt(speeds), speeds.fast);
        self.limit = if slow.is_some_and(|[slowest, _]| air.ias_kt <= slowest) {
            Some(SpeedLimit::Slowest)
        } else if air.ias_kt >= fast.from_kt {
            Some(SpeedLimit::Fastest)
        } else {
            held.filter(|limit| match limit {
                SpeedLimit::Slowest => {
                    slow.is_some_and(|[_, quick_again]| air.ias_kt < quick_again + PAST_KT)
                }
                SpeedLimit::Fastest => air.ias_kt > fast.until_kt - PAST_KT,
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
