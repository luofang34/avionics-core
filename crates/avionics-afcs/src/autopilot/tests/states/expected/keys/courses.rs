// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The keys of a deck that has more modes for the course of a receiver. These rows come before the
//! others of the same keys.

use super::super::super::facts::Fact::*;
use super::super::super::facts::Facts;
use super::super::super::facts::Fitted::{BackCourseKey, RadialApproach};
use super::super::{LOC, Modes};
use super::chosen::follows;
use super::{CONTROLS, Does, Row, approach_given, has_course, needs_attitude, refuses, row};
use crate::inputs::ReceiverBar;
use crate::keys::{Key, Refusal};
use crate::modes::Lateral::{self, BackCourse, Roll, Vor, VorApproach};

/// The guide has no word on what the other of the two keys does.
const RADIAL_APPROACH: &str = "190-02177-03_b, 7.4, VOR Approach Mode, and our reading of it";

const BACK_COURSE: &str = "190-02177-03_b, 7.4, Backcourse Mode, and our reading of it";

/// The back course is what the crew has chosen last, and there is a key for it.
fn is_back_by_key(modes: &Modes, facts: Facts) -> bool {
    facts.is_fitted(BackCourseKey) && modes.on(BackCourse) && !modes.on(LOC)
}

/// `mode` takes the place of the other mode that follows the radial.
fn other(flown: &mut Lateral, armed: &mut Option<Lateral>, mode: Lateral) {
    match armed {
        Some(armed) => *armed = mode,
        None => *flown = mode,
    }
}

pub(super) const KEYS: &[Row] = &[
    row(
        Key::Navigation,
        RADIAL_APPROACH,
        |m, f| f.has(Attitude) && m.on(VorApproach),
        Does::Changes(|m, _| other(&mut m.lateral, &mut m.lateral_armed, Vor)),
    ),
    row(
        Key::Approach,
        RADIAL_APPROACH,
        |m, f| f.has(Attitude) && f.is_fitted(RadialApproach) && m.on(Vor) && !approach_given(f),
        Does::Changes(|m, _| {
            other(&mut m.lateral, &mut m.lateral_armed, VorApproach);
            m.approach_course = Some(VorApproach);
        }),
    ),
    row(
        Key::Navigation,
        BACK_COURSE,
        |m, f| f.has(Attitude) && is_back_by_key(m, f) && !m.on_a_path() && !has_course(f),
        refuses(Refusal::NoGuidance),
    ),
    row(
        Key::Navigation,
        BACK_COURSE,
        |m, f| f.has(Attitude) && is_back_by_key(m, f) && !m.on_a_path(),
        Does::Changes(|m, f| follows(m, f, LOC)),
    ),
    needs_attitude(Key::BackCourse),
    row(
        Key::BackCourse,
        CONTROLS,
        |_, f| !f.is_fitted(BackCourseKey),
        refuses(Refusal::NotFitted),
    ),
    row(
        Key::BackCourse,
        BACK_COURSE,
        |m, _| m.on(BackCourse) && m.lateral_armed.is_some(),
        Does::Changes(|m, _| m.lateral_armed = None),
    ),
    row(
        Key::BackCourse,
        BACK_COURSE,
        |m, _| m.lateral == BackCourse,
        Does::Changes(|m, _| m.lateral = Roll),
    ),
    row(
        Key::BackCourse,
        BACK_COURSE,
        |_, f| !f.has(GpsSource) && !f.has(Position),
        refuses(Refusal::Receiver(ReceiverBar::NoPosition)),
    ),
    row(
        Key::BackCourse,
        BACK_COURSE,
        |_, f| !f.has(GpsSource) && f.has(NoNavdata),
        refuses(Refusal::Receiver(ReceiverBar::NoDatabase)),
    ),
    row(
        Key::BackCourse,
        BACK_COURSE,
        |_, f| !f.has(Localizer) || !has_course(f),
        refuses(Refusal::NoGuidance),
    ),
    row(
        Key::BackCourse,
        BACK_COURSE,
        |_, _| true,
        Does::Changes(|m, f| {
            m.leave_path();
            follows(m, f, BackCourse);
        }),
    ),
];
