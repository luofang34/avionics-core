// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the vertical modes can keep.

use serde::{Deserialize, Serialize};

use super::{Asked, MissingRule, Named, Pair};

/// What can be kept, and how far a click moves it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Range {
    /// The least.
    pub least: f64,
    /// The greatest.
    pub greatest: f64,
    /// What a click adds or takes away. A mode that begins takes a whole number of these.
    pub step: f64,
}

impl Range {
    const fn is_upside_down(self) -> bool {
        self.least >= self.greatest
    }

    /// It has no step that leads from one end toward the other.
    const fn has_no_step(self) -> bool {
        self.step <= 0.0 || self.step > self.greatest - self.least
    }
}

/// How the wheel moves an altitude that is kept.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WheelAltitude {
    /// What a click moves it by, feet.
    pub step_ft: f64,
    /// How far it can be moved from where the mode began, feet.
    pub most_ft: f64,
}

/// The airspeed that its key takes while the aircraft stands on the ground.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AirspeedOnGround {
    /// This one, to climb at.
    Fixed(f64),
    /// The present one, as far as the [range](Ranges::airspeed_kt) goes down.
    Present,
}

/// What the vertical modes can keep.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ranges {
    /// The pitch. The director asks for none beyond it.
    pub pitch_deg: Range,
    /// The vertical speed.
    pub vertical_speed_fpm: Range,
    /// The airspeed. The step is that of the unit in which the crew reads it.
    pub airspeed_kt: Range,
    /// The altitude, as far as the wheel moves it. None where it does not.
    pub altitude_by_wheel: Option<WheelAltitude>,
    /// The airspeed that its key takes on the ground.
    pub airspeed_on_ground: AirspeedOnGround,
}

impl Ranges {
    pub(super) fn values(&self) -> impl Iterator<Item = Named> + use<> {
        let (pitch, climb, speed) = (self.pitch_deg, self.vertical_speed_fpm, self.airspeed_kt);
        let wheel = self.altitude_by_wheel.map(|wheel| {
            [
                ("ranges.altitude_by_wheel.step_ft", wheel.step_ft),
                ("ranges.altitude_by_wheel.most_ft", wheel.most_ft),
            ]
        });
        let on_ground = match self.airspeed_on_ground {
            AirspeedOnGround::Fixed(kt) => Some(("ranges.airspeed_on_ground", kt)),
            AirspeedOnGround::Present => None,
        };
        let ranges = [
            ("ranges.pitch_deg.least", pitch.least),
            ("ranges.pitch_deg.greatest", pitch.greatest),
            ("ranges.pitch_deg.step", pitch.step),
            ("ranges.vertical_speed_fpm.least", climb.least),
            ("ranges.vertical_speed_fpm.greatest", climb.greatest),
            ("ranges.vertical_speed_fpm.step", climb.step),
            ("ranges.airspeed_kt.least", speed.least),
            ("ranges.airspeed_kt.greatest", speed.greatest),
            ("ranges.airspeed_kt.step", speed.step),
        ];
        let wheel = wheel.into_iter().flatten();
        ranges.into_iter().chain(wheel).chain(on_ground)
    }

    pub(super) fn contradictions(&self) -> [Pair; 9] {
        let (pitch, climb, speed) = (self.pitch_deg, self.vertical_speed_fpm, self.airspeed_kt);
        let wheel = self.altitude_by_wheel;
        let still = wheel.is_some_and(|by| by.step_ft <= 0.0 || by.step_ft > by.most_ft);
        let beyond = match self.airspeed_on_ground {
            AirspeedOnGround::Fixed(kt) => kt < speed.least || kt > speed.greatest,
            AirspeedOnGround::Present => false,
        };
        let ends = |what: [&'static str; 2], range: Range| (range.is_upside_down(), what);
        let steps = |what: [&'static str; 2], range: Range| {
            (!range.is_upside_down() && range.has_no_step(), what)
        };
        // The wings are level and the climb is none where nothing else is asked for.
        let no_level = |range: Range| range.least > 0.0 || range.greatest < 0.0;
        [
            ends(
                ["ranges.pitch_deg.least", "ranges.pitch_deg.greatest"],
                pitch,
            ),
            steps(["ranges.pitch_deg.step", "ranges.pitch_deg"], pitch),
            ends(
                [
                    "ranges.vertical_speed_fpm.least",
                    "ranges.vertical_speed_fpm.greatest",
                ],
                climb,
            ),
            steps(
                [
                    "ranges.vertical_speed_fpm.step",
                    "ranges.vertical_speed_fpm",
                ],
                climb,
            ),
            ends(
                ["ranges.airspeed_kt.least", "ranges.airspeed_kt.greatest"],
                speed,
            ),
            steps(["ranges.airspeed_kt.step", "ranges.airspeed_kt"], speed),
            (
                no_level(climb),
                ["ranges.vertical_speed_fpm", "level flight"],
            ),
            (
                still,
                [
                    "ranges.altitude_by_wheel.step_ft",
                    "ranges.altitude_by_wheel.most_ft",
                ],
            ),
            (beyond, ["ranges.airspeed_on_ground", "ranges.airspeed_kt"]),
        ]
    }

    pub(super) const fn missing(&self) -> [Asked; 1] {
        [(
            matches!(self.airspeed_on_ground, AirspeedOnGround::Present),
            MissingRule::PresentAirspeedOnGround,
        )]
    }
}
