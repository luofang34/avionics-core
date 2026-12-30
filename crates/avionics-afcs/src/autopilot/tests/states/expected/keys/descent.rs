// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The rows of the key of the descent.

use super::super::super::super::super::modes::ArmedDescent;
use super::super::super::facts::Down;
use super::super::barred;
use super::*;

const DESCENT: &str = "9.3, Vertical Navigation Mode";
const PAIRED: &str = "2.3, Vertical Navigation";
const SUPPLEMENT: &str = "supplement, section 4, Vertical Navigation";

pub(super) const KEY: &[Row] = &[
    needs_attitude(Key::Descent),
    needs_air(Key::Descent),
    row(
        Key::Descent,
        DIRECTOR,
        |m, _| m.vertical == Vertical::Descent,
        Does::Changes(|m, _| m.vertical = Pitch),
    ),
    row(
        Key::Descent,
        DIRECTOR,
        |m, _| m.descent_armed.is_some(),
        Does::Changes(|m, _| m.descent_armed = None),
    ),
    row(
        Key::Descent,
        PAIRED,
        |m, _| matches!(m.vertical, Glidepath | Glideslope),
        refuses(Refusal::DescentOnApproachPath),
    ),
    row(
        Key::Descent,
        DESCENT,
        |_, f| !f.descent_is(Down::Ahead),
        refuses(Refusal::NoDescent),
    ),
    row(
        Key::Descent,
        SUPPLEMENT,
        |_, f| barred(f) == Some(Refusal::OnGround),
        refuses(Refusal::OnGround),
    ),
    row(
        Key::Descent,
        SUPPLEMENT,
        |_, f| barred(f) == Some(Refusal::DescentWithReceiver),
        refuses(Refusal::DescentWithReceiver),
    ),
    row(
        Key::Descent,
        SUPPLEMENT,
        |_, f| barred(f) == Some(Refusal::DescentWithHeldCourse),
        refuses(Refusal::DescentWithHeldCourse),
    ),
    row(
        Key::Descent,
        SUPPLEMENT,
        |_, f| barred(f) == Some(Refusal::DescentPastFinalFix),
        refuses(Refusal::DescentPastFinalFix),
    ),
    row(
        Key::Descent,
        DESCENT,
        |_, f| !f.has(Position),
        refuses(Refusal::NoDescent),
    ),
    row(
        Key::Descent,
        PAIRED,
        |m, f| !f.descent_is(Down::Free) && m.lateral != Gps,
        refuses(Refusal::DescentNotAlongPlan),
    ),
    row(
        Key::Descent,
        DESCENT,
        always,
        Does::Changes(|m, _| (m.director, m.descent_armed) = (true, Some(ArmedDescent::InScale))),
    ),
];
