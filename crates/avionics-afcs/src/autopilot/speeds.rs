// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot does when it is about to fly too slow or too fast.

use super::laws::AirState;
use super::{Afcs, Situation, SpeedLimit};

/// How far past the speed it holds the aircraft is quicker or slower than that, knots. A speed
/// that is held swings by up to 0.6 of them. Were this less, holding it would let go of it.
const PAST_KT: f64 = 1.0;

impl Afcs {
    /// The aircraft is too fast, whoever flies it: at the greatest speed the autopilot flies
    /// at, or not yet brought well inside again by it.
    pub(super) fn is_too_fast(&self, situation: &Situation<'_>, air: Option<&AirState>) -> bool {
        let [_, fastest] = situation.limits.speed_kt;
        self.limit == Some(SpeedLimit::Maximum) || air.is_some_and(|air| air.ias_kt >= fastest)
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
        let flies = self.engaged && !situation.on_ground;
        let Some(air) = air.filter(|_| flies) else {
            return pitch;
        };
        let [slowest, fastest] = situation.limits.speed_kt;
        let [quick_again, slow_again] = situation.limits.recovered_speed_kt;
        self.limit = if air.ias_kt <= slowest {
            Some(SpeedLimit::Minimum)
        } else if air.ias_kt >= fastest {
            Some(SpeedLimit::Maximum)
        } else {
            held.filter(|limit| match limit {
                SpeedLimit::Minimum => air.ias_kt < quick_again + PAST_KT,
                SpeedLimit::Maximum => air.ias_kt > slow_again - PAST_KT,
            })
        };
        match self.limit {
            None => pitch,
            Some(SpeedLimit::Minimum) => self.laws.pitch_for_speed(air, quick_again).min(pitch),
            Some(SpeedLimit::Maximum) => self.laws.pitch_for_speed(air, slow_again).max(pitch),
        }
    }
}
