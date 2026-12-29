// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the modes are after one has been chosen.

use super::super::super::facts::Fact::{GlidepathAhead, GpsSource, Heading, Near};
use super::super::super::facts::Facts;
use super::super::super::facts::Fitted::RadialApproach;
use super::super::{LOC, Modes, course_given};
use crate::modes::Lateral::{self, Gps, Vor, VorApproach};
use crate::modes::Vertical::{self, Glidepath, Glideslope};

/// The course of the source, active within a dot and armed further off.
pub(super) fn navigates(modes: &mut Modes, facts: Facts) {
    follows(modes, facts, course_given(facts));
}

/// The same for an approach without a path.
pub(super) fn approaches_without_path(modes: &mut Modes, facts: Facts) {
    let course = match course_given(facts) {
        Vor if facts.is_fitted(RadialApproach) => VorApproach,
        course => course,
    };
    follows(modes, facts, course);
    modes.approach_course = Some(course);
}

fn follows(modes: &mut Modes, facts: Facts, course: Lateral) {
    modes.director = true;
    modes.approach_course = None;
    if facts.has(Near) {
        (modes.lateral, modes.lateral_armed) = (course, None);
    } else {
        modes.lateral_armed = Some(course);
    }
}

/// The course and the path of the approach. Only the front course of a localizer has a glide slope.
pub(super) fn approaches(modes: &mut Modes, facts: Facts) {
    modes.director = true;
    modes.approach_course = None;
    let (course, path) = if facts.has(GlidepathAhead) {
        (Gps, Glidepath)
    } else {
        (LOC, Glideslope)
    };
    modes.path_armed = Some(path);
    if modes.lateral == course {
        return;
    }
    let met = facts.has(Near) && course_given(facts) == course;
    if met && (facts.has(GpsSource) || facts.has(Heading)) {
        (modes.lateral, modes.lateral_armed) = (course, None);
    } else {
        modes.lateral_armed = Some(course);
    }
}

pub(super) fn chooses(modes: &mut Modes, mode: Vertical) {
    modes.director = true;
    modes.choose(mode);
}
