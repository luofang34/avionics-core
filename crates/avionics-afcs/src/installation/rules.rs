// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the modes do by themselves, and when.

use core::time::Duration;

use super::{Asked, Installation, MissingRule, Named, Pair};

/// The steepest attitude in which the servos take or keep the controls, either way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SteepestAttitude {
    /// The pitch.
    pub pitch_deg: f64,
    /// The bank.
    pub bank_deg: f64,
}

/// Where a mode that waits for a course becomes active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CourseCapture {
    /// As far from the course as the turn onto it is wide, and within one dot of it at the latest.
    Ahead,
    /// Within one dot of it, and not before.
    Near,
}

/// When a descent is met again that another mode has interrupted. The key pressed twice does not
/// wait for this.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DescentMet {
    /// So long after the interruption. None: at any time.
    pub after: Option<Duration>,
    /// The aircraft has once been farther from the path than this since,
    pub beyond_ft: f64,
    /// and is now as near to it as this.
    pub within_ft: f64,
}

/// What becomes of a descent of the plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DescentRules {
    /// When it is met again.
    pub met_again: DescentMet,
    /// It is lost when its deviation changes at once by more than this, and stays so. None: it is
    /// flown on, however the path moves.
    pub jump_ft: Option<f64>,
    /// It is lost when a display goes dark and another one shows both, but not where it is
    /// [direct](crate::inputs::DescentPath::is_direct).
    pub ends_with_display: bool,
}

/// Going around.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GoAround {
    /// The pitch, for the takeoff too.
    pub pitch_deg: f64,
    /// The autopilot stays engaged and flies it. Otherwise the button disconnects it.
    pub stays_engaged: bool,
    /// It is one mode of both axes: what ends it for one ends it for the other. Otherwise the
    /// other axis goes on with it.
    pub is_one_mode: bool,
}

/// What the modes do by themselves, and when.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    /// Where a course is captured.
    pub course_capture: CourseCapture,
    /// A descent of the plan.
    pub descent: DescentRules,
    /// Going around.
    pub go_around: GoAround,
}

impl SteepestAttitude {
    pub(super) const fn values(&self) -> [Named; 2] {
        [
            ("steepest.pitch_deg", self.pitch_deg),
            ("steepest.bank_deg", self.bank_deg),
        ]
    }

    pub(super) fn contradictions(&self, of: &Installation) -> [Pair; 2] {
        let pitch = of.ranges.pitch_deg;
        let flown = pitch.greatest.max(-pitch.least);
        [
            (
                self.pitch_deg <= flown || self.pitch_deg >= 90.0,
                ["steepest.pitch_deg", "ranges.pitch_deg"],
            ),
            (
                self.bank_deg <= of.banks.greatest_deg || self.bank_deg >= 180.0,
                ["steepest.bank_deg", "banks.greatest_deg"],
            ),
        ]
    }
}

impl Rules {
    pub(super) fn values(&self) -> impl Iterator<Item = Named> + use<> {
        let met = self.descent.met_again;
        let jump = self.descent.jump_ft;
        let values = [
            ("rules.descent.met_again.beyond_ft", met.beyond_ft),
            ("rules.descent.met_again.within_ft", met.within_ft),
            ("rules.go_around.pitch_deg", self.go_around.pitch_deg),
        ];
        let jump = jump.map(|ft| ("rules.descent.jump_ft", ft));
        values.into_iter().chain(jump)
    }

    pub(super) fn contradictions(&self, of: &Installation) -> [Pair; 3] {
        let met = self.descent.met_again;
        let pitch = self.go_around.pitch_deg;
        let range = of.ranges.pitch_deg;
        [
            (
                met.within_ft <= 0.0 || met.within_ft > met.beyond_ft,
                [
                    "rules.descent.met_again.within_ft",
                    "rules.descent.met_again.beyond_ft",
                ],
            ),
            (
                self.descent.jump_ft.is_some_and(|ft| ft <= 0.0),
                ["rules.descent.jump_ft", "a jump"],
            ),
            (
                pitch < range.least || pitch > range.greatest,
                ["rules.go_around.pitch_deg", "ranges.pitch_deg"],
            ),
        ]
    }

    pub(super) fn missing(&self) -> [Asked; 5] {
        let descent = self.descent;
        [
            (
                self.course_capture == CourseCapture::Near,
                MissingRule::CourseNearOnly,
            ),
            (
                descent.met_again.after.is_some(),
                MissingRule::DescentAfterTime,
            ),
            (descent.jump_ft.is_some(), MissingRule::DescentLostByJump),
            (
                descent.ends_with_display,
                MissingRule::DescentLostWithDisplay,
            ),
            (self.go_around.is_one_mode, MissingRule::GoAroundAsOne),
        ]
    }
}
