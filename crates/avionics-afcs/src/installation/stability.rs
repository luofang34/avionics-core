// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The envelope protection: the servos push back when a pilot flies past its limits by hand.

use core::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Asked, MissingRule, Named, Pair};
use crate::autopilot::LONGEST_WINDOW;

/// A limit and the push at it. The push grows from nothing at `until` to its greatest at `full`,
/// but begins only at `from`, and once it is at its greatest it stays so back to `from`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PushLimit {
    /// Where the push begins.
    pub from: f64,
    /// Where it is greatest, and stays so.
    pub full: f64,
    /// Where it ends on the way back, which is `from` itself or inside of it.
    pub until: f64,
}

impl PushLimit {
    /// The same one for a value that is limited below, seen from the other side.
    const fn mirrored(self) -> Self {
        Self {
            from: -self.from,
            full: -self.full,
            until: -self.until,
        }
    }

    const fn is_out_of_order(self) -> bool {
        self.until > self.from || self.from >= self.full
    }

    /// The push begins half way between where it ends and where it is greatest.
    const fn is_even(self) -> bool {
        ((self.from - self.until) - (self.full - self.from)).abs() < 1e-9
    }
}

/// The push for an airspeed that is too low. It is left out while the
/// [place](crate::inputs::Inputs::is_place_trusted) of the aircraft or its height above the ground
/// is not known.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SlowPush {
    /// By the airspeed.
    Airspeed {
        /// The airspeeds, in knots.
        limit_kt: PushLimit,
        /// It begins when the airspeed has been too low for so long.
        after: Duration,
    },
    /// By the stall warning, with which it ends.
    StallWarning {
        /// How hard it is, from nothing at 0 to the greatest at 1.
        strength: f64,
        /// It begins when the warning has lasted for so long.
        after: Duration,
    },
}

/// The speeds that show that the aircraft flies. One of the two is enough.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InFlight {
    /// More than this over the ground.
    pub ground_speed_kt: f64,
    /// More than this through the air.
    pub true_airspeed_kt: f64,
}

/// Heights above the ground between which it may or may not level the aircraft, as it was before.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LevelHeights {
    /// It may, once above this.
    pub above_ft: f64,
    /// It may not any more below this.
    pub below_ft: f64,
}

/// When the autopilot engages itself to level the aircraft.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LevelRule {
    /// The servos have pushed for so long in all,
    pub after: Duration,
    /// within this time, of which it can look back at some twenty seconds.
    pub within: Duration,
    /// A push for a low airspeed counts as well.
    pub counts_slow: bool,
    /// The heights for it. None: wherever the servos push, also where the height above the ground is
    /// not known.
    pub heights: Option<LevelHeights>,
}

/// The envelope protection. It never pushes beyond the
/// [steepest attitude](super::Installation::steepest), nor while the autopilot is engaged or a
/// button holds the servos back.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Stability {
    /// It begins to watch above this height over the ground.
    pub watches_above_ft: f64,
    /// It no longer watches below this one.
    pub ends_below_ft: f64,
    /// The speeds it needs. None: the height is enough.
    pub in_flight: Option<InFlight>,
    /// The bank, either way.
    pub bank_deg: PushLimit,
    /// The pitch, nose up.
    pub nose_up_deg: PushLimit,
    /// The pitch, nose down, so below zero.
    pub nose_down_deg: PushLimit,
    /// An airspeed that is too low.
    pub slow: SlowPush,
    /// An airspeed that is too high.
    pub fast_kt: PushLimit,
    /// Levelling the aircraft.
    pub level: LevelRule,
    /// The disconnect button turns it off when it is held for so long in flight. None: it never
    /// does.
    pub off_after: Option<Duration>,
}

impl Stability {
    fn slow_limit(&self) -> Option<PushLimit> {
        match self.slow {
            SlowPush::Airspeed { limit_kt, .. } => Some(limit_kt),
            SlowPush::StallWarning { .. } => None,
        }
    }

    pub(super) fn values(&self) -> impl Iterator<Item = Named> + use<> {
        let (bank, fast) = (self.bank_deg, self.fast_kt);
        let (up, down) = (self.nose_up_deg, self.nose_down_deg);
        let values = [
            ("stability.watches_above_ft", self.watches_above_ft),
            ("stability.ends_below_ft", self.ends_below_ft),
            ("stability.bank_deg.from", bank.from),
            ("stability.bank_deg.full", bank.full),
            ("stability.bank_deg.until", bank.until),
            ("stability.nose_up_deg.from", up.from),
            ("stability.nose_up_deg.full", up.full),
            ("stability.nose_up_deg.until", up.until),
            ("stability.nose_down_deg.from", down.from),
            ("stability.nose_down_deg.full", down.full),
            ("stability.nose_down_deg.until", down.until),
            ("stability.fast_kt.from", fast.from),
            ("stability.fast_kt.full", fast.full),
            ("stability.fast_kt.until", fast.until),
        ];
        let slow = match self.slow {
            SlowPush::Airspeed { limit_kt, .. } => [
                Some(("stability.slow.limit_kt.from", limit_kt.from)),
                Some(("stability.slow.limit_kt.full", limit_kt.full)),
                Some(("stability.slow.limit_kt.until", limit_kt.until)),
            ],
            SlowPush::StallWarning { strength, .. } => {
                [Some(("stability.slow.strength", strength)), None, None]
            }
        };
        let speeds = self.in_flight.map(|speeds| {
            [
                (
                    "stability.in_flight.ground_speed_kt",
                    speeds.ground_speed_kt,
                ),
                (
                    "stability.in_flight.true_airspeed_kt",
                    speeds.true_airspeed_kt,
                ),
            ]
        });
        let heights = self.level.heights.map(|heights| {
            [
                ("stability.level.heights.above_ft", heights.above_ft),
                ("stability.level.heights.below_ft", heights.below_ft),
            ]
        });
        let values = values.into_iter().chain(slow.into_iter().flatten());
        let values = values.chain(speeds.into_iter().flatten());
        values.chain(heights.into_iter().flatten())
    }

    pub(super) fn contradictions(&self) -> [Pair; 11] {
        let (up, down) = (self.nose_up_deg, self.nose_down_deg.mirrored());
        let slow = self.slow_limit().map(PushLimit::mirrored);
        let level = self.level;
        let odd_strength = matches!(
            self.slow,
            SlowPush::StallWarning { strength, .. } if strength <= 0.0 || strength > 1.0
        );
        let meets = |slow: PushLimit| -slow.until >= self.fast_kt.until;
        let upside_down = |heights: LevelHeights| heights.below_ft > heights.above_ft;
        let bank = self.bank_deg;
        [
            (
                self.ends_below_ft > self.watches_above_ft,
                ["stability.ends_below_ft", "stability.watches_above_ft"],
            ),
            (
                bank.is_out_of_order() || bank.until < 0.0,
                ["stability.bank_deg.from", "stability.bank_deg"],
            ),
            (
                up.is_out_of_order(),
                ["stability.nose_up_deg.from", "stability.nose_up_deg"],
            ),
            (
                down.is_out_of_order(),
                ["stability.nose_down_deg.from", "stability.nose_down_deg"],
            ),
            (
                -down.until >= up.until,
                [
                    "stability.nose_down_deg.until",
                    "stability.nose_up_deg.until",
                ],
            ),
            (
                self.fast_kt.is_out_of_order(),
                ["stability.fast_kt.from", "stability.fast_kt"],
            ),
            (
                slow.is_some_and(PushLimit::is_out_of_order) || odd_strength,
                ["stability.slow", "a push"],
            ),
            (
                slow.is_some_and(meets),
                ["stability.slow.limit_kt.until", "stability.fast_kt.until"],
            ),
            (
                level.after.is_zero() || level.after > level.within,
                ["stability.level.after", "stability.level.within"],
            ),
            (
                level.within > LONGEST_WINDOW,
                ["stability.level.within", "what is remembered"],
            ),
            (
                level.heights.is_some_and(upside_down),
                [
                    "stability.level.heights.below_ft",
                    "stability.level.heights.above_ft",
                ],
            ),
        ]
    }

    pub(super) fn missing(&self) -> [Asked; 4] {
        let limits = [
            Some(self.bank_deg),
            Some(self.nose_up_deg),
            Some(self.nose_down_deg),
            Some(self.fast_kt),
            self.slow_limit(),
        ];
        let uneven = limits.into_iter().flatten().any(|limit| !limit.is_even());
        let later = match self.slow {
            SlowPush::Airspeed { after, .. } => !after.is_zero(),
            SlowPush::StallWarning { .. } => true,
        };
        [
            (self.in_flight.is_some(), MissingRule::ProtectionBySpeed),
            (uneven, MissingRule::UnevenPush),
            (later, MissingRule::SlowPushLater),
            (!self.level.counts_slow, MissingRule::LevelNotWhenSlow),
        ]
    }
}
