// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The transition table of the director and the autopilot: what every key and every step make of
//! every combination of modes, as the guides have it.
//!
//! A section alone is one of the pilot's guide 190-02472-00 Rev. G. The supplement is that of the
//! autopilot, 190-02291-02 Rev. 11. What a deck has that the first one has not goes by the pilot's
//! guide 190-02177-03_b.
//!
//! The table goes by the facts of a world alone; it asks the director nothing.

use super::super::super::Autopilot;
use super::super::super::modes::ArmedDescent;
use super::facts::Fact::*;
use super::facts::{Down, Facts};
use crate::keys::Refusal;
use crate::modes::Lateral::{self, BackCourse, Gps, Roll, Vor, VorApproach};
use crate::modes::Vertical::{self, Glidepath, Glideslope, Pitch};
pub(super) use keys::pressed;
pub(super) use steps::{sourceless, stepped};

mod keys;
mod steps;

/// The localizer mode.
const LOC: Lateral = Lateral::Localizer;

/// How the autopilot's disconnection is alerted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Alert {
    None,
    ByHand,
    Failure,
}

/// The modes as the crew sees them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Modes {
    pub(super) director: bool,
    pub(super) engaged: bool,
    pub(super) alert: Alert,
    pub(super) lateral: Lateral,
    pub(super) lateral_armed: Option<Lateral>,
    pub(super) vertical: Vertical,
    pub(super) altitude_armed: Option<Vertical>,
    pub(super) descent_armed: Option<ArmedDescent>,
    pub(super) path_armed: Option<Vertical>,
    /// The director has armed the localizer the source changed itself to. It does so once;
    /// the crew may take it off again.
    pub(super) switch_answered: bool,
    /// The course that the approach key has chosen where the approach has no path, while it is
    /// flown or armed.
    pub(super) approach_course: Option<Lateral>,
}

impl Modes {
    pub(super) fn of(autopilot: &Autopilot) -> Self {
        Self {
            director: autopilot.director,
            engaged: autopilot.engaged,
            alert: match &autopilot.disconnect {
                None => Alert::None,
                Some(alert) if alert.is_by_itself() => Alert::Failure,
                Some(_) => Alert::ByHand,
            },
            lateral: autopilot.lateral,
            lateral_armed: autopilot.lateral_armed,
            vertical: autopilot.vertical,
            altitude_armed: autopilot.altitude_armed,
            descent_armed: autopilot.descent_armed,
            path_armed: autopilot.path_armed,
            switch_answered: autopilot.switch_answered,
            approach_course: autopilot.approach_course,
        }
    }

    /// The course the crew chose to fly, flown or armed.
    fn on(&self, course: Lateral) -> bool {
        self.lateral == course || self.lateral_armed == Some(course)
    }

    fn on_a_course(&self) -> bool {
        self.lateral_armed.is_some()
            || matches!(
                self.lateral,
                Gps | Vor | VorApproach | Lateral::Localizer | BackCourse
            )
    }

    /// The path of an approach is flown or armed.
    fn on_a_path(&self) -> bool {
        self.path_armed.is_some() || matches!(self.vertical, Glidepath | Glideslope)
    }

    /// Everything off (9.2, Flight Director Operation).
    fn turn_off(&mut self) {
        self.director = false;
        (self.lateral, self.vertical) = (Roll, Pitch);
        self.disarm();
    }

    fn disarm(&mut self) {
        (self.lateral_armed, self.path_armed, self.descent_armed) = (None, None, None);
    }

    fn leave_path(&mut self) {
        self.path_armed = None;
        if matches!(self.vertical, Glidepath | Glideslope) {
            self.vertical = Pitch;
        }
    }

    fn choose(&mut self, mode: Vertical) {
        // Another vertical mode chosen while a descent is flown arms it again (9.3, Vertical
        // Navigation Mode).
        if self.vertical == Vertical::Descent {
            self.descent_armed = Some(ArmedDescent::Interrupted);
        }
        self.vertical = if self.vertical == mode { Pitch } else { mode };
    }

    /// What follows from the modes themselves: a path has its course, and a vertical mode
    /// that climbs or descends has an altitude to capture (9.3, Vertical Modes).
    fn settled(mut self, facts: Facts) -> Self {
        self.approach_course = self.approach_course.filter(|course| self.on(*course));
        let course = |path| course_of(path, facts);
        if course(self.vertical).is_some_and(|course| self.lateral != course) {
            self.vertical = Pitch;
        }
        self.path_armed = self
            .path_armed
            .filter(|p| course(*p).is_none_or(|c| self.on(c)));
        let along = course(Vertical::Descent).is_none_or(|c| self.lateral == c);
        self.descent_armed = self.descent_armed.filter(|_| along);
        self.altitude_armed = match self.vertical {
            _ if !self.director => None,
            Vertical::SelectedCapture | Vertical::DescentCapture => Some(Vertical::Altitude),
            Vertical::Altitude | Vertical::Level | Glidepath | Glideslope => None,
            _ if !facts.has(Air) => None,
            mode if facts.descent_is(Down::EndsFirst)
                && (mode == Vertical::Descent || self.descent_armed.is_some()) =>
            {
                Some(Vertical::DescentCapture)
            }
            _ => Some(Vertical::SelectedCapture),
        };
        self
    }
}

/// What there is no descent with (supplement, section 4, Vertical Navigation).
fn barred(facts: Facts) -> Option<Refusal> {
    if facts.has(Ground) {
        Some(Refusal::OnGround)
    } else if !facts.has(GpsSource) {
        Some(Refusal::DescentWithReceiver)
    } else if facts.has(CourseHeld) {
        Some(Refusal::DescentWithHeldCourse)
    } else if facts.has(PastFinal) {
        Some(Refusal::DescentPastFinalFix)
    } else {
        None
    }
}

/// The lateral mode a path is flown with (2.3; 9.3, Glidepath Mode and Glideslope Mode).
fn course_of(path: Vertical, facts: Facts) -> Option<Lateral> {
    match path {
        Glideslope => Some(LOC),
        Glidepath => Some(Gps),
        Vertical::Descent if !facts.descent_is(Down::Free) => Some(Gps),
        _ => None,
    }
}

/// The course that the source gives, once it can be followed (9.4, Navigation Modes).
fn course_given(facts: Facts) -> Lateral {
    if facts.has(GpsSource) {
        Gps
    } else if facts.has(Range) {
        Vor
    } else if facts.has(Back) {
        BackCourse
    } else {
        LOC
    }
}
