// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The slowest and the fastest airspeed that is flown at.

use core::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Asked, MissingRule, Named, Pair};
use crate::modes::VerticalModes;
use crate::shown::SetBack;

/// By what the autopilot knows that it is too slow.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SlowSign {
    /// The airspeed is down to this one, in knots.
    Airspeed(f64),
    /// The stall warning.
    StallWarning,
}

/// When it is fast enough again.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SlowEnd {
    /// The airspeed is up to this one, in knots. The nose is held down for it.
    Airspeed(f64),
    /// The airspeed is so many knots over that at which the stall warning has ended.
    AboveWarning(f64),
}

/// What happens when the autopilot flies too slow. It is for the autopilot alone: a pilot who
/// flies by hand is left to it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SlowRule {
    /// The airspeed at which the crew is told.
    pub told_at_kt: f64,
    /// The crew is told that it comes to that airspeed so long before. None: not before.
    pub told_ahead: Option<Duration>,
    /// When the nose goes down.
    pub begins: SlowSign,
    /// When the modes go on.
    pub ends: SlowEnd,
    /// Which modes go back to armed meanwhile. None: they stay active, and only the pitch is
    /// taken from the vertical one.
    pub sets_back: Option<SetBack>,
}

/// Modes in which a low airspeed is more dangerous, for they do not give the height away.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CriticalModes {
    /// Those of the pitch.
    pub modes: VerticalModes,
    /// What happens in them.
    pub rule: SlowRule,
}

/// The slowest airspeed that the autopilot flies at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SlowLimit {
    /// What happens in every mode that is not [critical](Self::critical).
    pub rule: SlowRule,
    /// Modes with a rule of their own. None where all have the same.
    pub critical: Option<CriticalModes>,
}

/// The fastest airspeed that is flown at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FastLimit {
    /// The airspeed at which the nose goes up.
    pub from_kt: f64,
    /// The airspeed at which the vertical mode goes on.
    pub until_kt: f64,
    /// The modes of the pitch in which that happens.
    pub modes: VerticalModes,
    /// The director does so for a pilot who flies by hand too, and not for the autopilot only.
    pub by_hand: bool,
}

/// The slowest and the fastest airspeed that is flown at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpeedLimits {
    /// The slowest. None in an aircraft whose autopilot does nothing about it.
    pub slow: Option<SlowLimit>,
    /// The fastest.
    pub fast: FastLimit,
}

/// The names of the values of a rule, for one that stands in two places.
struct Names {
    told: &'static str,
    begins: &'static str,
    ends: &'static str,
}

const RULE: Names = Names {
    told: "speeds.slow.rule.told_at_kt",
    begins: "speeds.slow.rule.begins",
    ends: "speeds.slow.rule.ends",
};

const CRITICAL: Names = Names {
    told: "speeds.slow.critical.rule.told_at_kt",
    begins: "speeds.slow.critical.rule.begins",
    ends: "speeds.slow.critical.rule.ends",
};

impl SlowRule {
    fn values(self, names: &Names) -> impl Iterator<Item = Named> + use<> {
        let begins = match self.begins {
            SlowSign::Airspeed(kt) => Some((names.begins, kt)),
            SlowSign::StallWarning => None,
        };
        let (SlowEnd::Airspeed(end) | SlowEnd::AboveWarning(end)) = self.ends;
        let others = [(names.told, self.told_at_kt), (names.ends, end)];
        others.into_iter().chain(begins)
    }

    fn contradictions(self, names: &Names) -> [Pair; 2] {
        let told_late =
            matches!(self.begins, SlowSign::Airspeed(kt) if kt > self.told_at_kt || kt <= 0.0);
        let ends_before = match (self.begins, self.ends) {
            (SlowSign::Airspeed(from), SlowEnd::Airspeed(until)) => until < from,
            (SlowSign::Airspeed(_), SlowEnd::AboveWarning(_)) => true,
            (SlowSign::StallWarning, SlowEnd::Airspeed(until)) => until <= 0.0,
            (SlowSign::StallWarning, SlowEnd::AboveWarning(over)) => over < 0.0,
        };
        [
            (told_late, [names.told, names.begins]),
            (ends_before, [names.ends, names.begins]),
        ]
    }

    /// The crew is told before the nose goes down.
    fn tells_before(self) -> bool {
        self.told_ahead.is_some() || self.begins != SlowSign::Airspeed(self.told_at_kt)
    }
}

impl SpeedLimits {
    /// The rules for a low airspeed: that of most modes and that of the critical ones.
    fn rules(&self) -> [Option<(SlowRule, &'static Names)>; 2] {
        let critical = self.slow.and_then(|slow| slow.critical);
        [
            self.slow.map(|slow| (slow.rule, &RULE)),
            critical.map(|critical| (critical.rule, &CRITICAL)),
        ]
    }

    pub(super) fn values(&self) -> impl Iterator<Item = Named> + use<> {
        let slow = self.rules().into_iter().flatten();
        let slow = slow.flat_map(|(rule, names)| rule.values(names));
        slow.chain([
            ("speeds.fast.from_kt", self.fast.from_kt),
            ("speeds.fast.until_kt", self.fast.until_kt),
        ])
    }

    pub(super) fn contradictions(&self) -> impl Iterator<Item = Pair> + use<> {
        let slow = self.rules().into_iter().flatten();
        let slow = slow.flat_map(|(rule, names)| rule.contradictions(names));
        let critical = self.slow.and_then(|slow| slow.critical);
        let no_modes = critical.is_some_and(|critical| critical.modes == VerticalModes::NONE);
        let fast = self.fast;
        let meets = |slow: SlowLimit| fast.until_kt <= slow.rule.told_at_kt;
        slow.chain([
            (no_modes, ["speeds.slow.critical.modes", "a mode"]),
            (
                fast.until_kt > fast.from_kt,
                ["speeds.fast.until_kt", "speeds.fast.from_kt"],
            ),
            (
                self.slow.is_some_and(meets),
                ["speeds.fast.until_kt", "speeds.slow.rule.told_at_kt"],
            ),
        ])
    }

    pub(super) fn missing(&self) -> [Asked; 4] {
        let rules = self.rules();
        let any = |asks: fn(SlowRule) -> bool| {
            let mut rules = rules.into_iter().flatten();
            rules.any(|(rule, _)| asks(rule))
        };
        let by_warning = any(|rule| rule.begins == SlowSign::StallWarning);
        let [_, critical] = rules;
        let fast = self.fast;
        [
            (
                any(|rule| rule.sets_back.is_some()),
                MissingRule::ModesSetBack,
            ),
            (any(SlowRule::tells_before), MissingRule::SlowToldBefore),
            (
                by_warning || critical.is_some(),
                MissingRule::SlowInSomeModes,
            ),
            (
                fast.by_hand || fast.modes != VerticalModes::ALL,
                MissingRule::FastInSomeModes,
            ),
        ]
    }
}
