// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How steeply the director banks.

use serde::{Deserialize, Serialize};

use super::{Asked, MissingRule, Named, Pair};

/// The steepest bank of a turn. It is never more than [`BankLimits::greatest_deg`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TurnBank {
    /// That of a turn of three degrees a second, which grows with the true airspeed.
    StandardRate,
    /// This one, in degrees.
    Most(f64),
}

/// The bank that is kept when a mode begins that keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RollHold {
    /// Less than this is no bank to keep, and the wings go level.
    pub from_deg: f64,
    /// More than this is not kept, and the bank becomes this one.
    pub to_deg: f64,
}

/// How steeply the director banks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BankLimits {
    /// The steepest bank that it ever asks for.
    pub greatest_deg: f64,
    /// The bank that is kept.
    pub roll_hold: RollHold,
    /// Toward a selected heading or track.
    pub to_heading: TurnBank,
    /// Onto a course.
    pub onto_course: TurnBank,
    /// Along a course, once the aircraft is on it. A turn from one leg of the plan to the next
    /// leads onto a course again.
    pub along_course: TurnBank,
    /// Along a plan whose navigator [steers by bank](crate::inputs::Plan::steers_by_bank). None in
    /// an aircraft without such a navigator. An installation does not show whether there is one. So
    /// a plan that says it is steered by bank all the same is flown like any other, with the bank
    /// [onto](Self::onto_course) and [along](Self::along_course) a course.
    pub by_navigator_deg: Option<f64>,
}

impl BankLimits {
    pub(super) fn values(&self) -> impl Iterator<Item = Named> + use<> {
        let turns = [
            ("banks.to_heading", self.to_heading),
            ("banks.onto_course", self.onto_course),
            ("banks.along_course", self.along_course),
        ];
        let turns = turns.into_iter().filter_map(|(name, bank)| match bank {
            TurnBank::StandardRate => None,
            TurnBank::Most(deg) => Some((name, deg)),
        });
        let others = [
            ("banks.greatest_deg", self.greatest_deg),
            ("banks.roll_hold.from_deg", self.roll_hold.from_deg),
            ("banks.roll_hold.to_deg", self.roll_hold.to_deg),
        ];
        let by_navigator = self.by_navigator_deg;
        let by_navigator = by_navigator.map(|deg| ("banks.by_navigator_deg", deg));
        others.into_iter().chain(by_navigator).chain(turns)
    }

    pub(super) fn contradictions(&self) -> [Pair; 7] {
        let greatest = self.greatest_deg;
        let is_none = |bank: TurnBank| match bank {
            TurnBank::StandardRate => false,
            TurnBank::Most(deg) => deg <= 0.0 || deg > greatest,
        };
        let hold = self.roll_hold;
        let most = "banks.greatest_deg";
        [
            (greatest <= 0.0 || greatest >= 90.0, [most, "a turn"]),
            (
                hold.from_deg < 0.0 || hold.from_deg > hold.to_deg,
                ["banks.roll_hold.from_deg", "banks.roll_hold.to_deg"],
            ),
            (hold.to_deg > greatest, ["banks.roll_hold.to_deg", most]),
            (is_none(self.to_heading), ["banks.to_heading", most]),
            (is_none(self.onto_course), ["banks.onto_course", most]),
            (is_none(self.along_course), ["banks.along_course", most]),
            (
                self.by_navigator_deg
                    .is_some_and(|deg| is_none(TurnBank::Most(deg))),
                ["banks.by_navigator_deg", most],
            ),
        ]
    }

    pub(super) fn missing(&self) -> [Asked; 1] {
        let turns = [self.to_heading, self.onto_course, self.along_course];
        let own = turns.iter().any(|bank| *bank != TurnBank::StandardRate);
        [(own, MissingRule::BankOfTurns)]
    }
}
