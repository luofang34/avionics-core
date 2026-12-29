// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a step makes of the modes: what has lost its source gives way, and what is met is
//! captured.

use super::super::super::super::modes::ArmedDescent;
use super::super::facts::Down::{Ahead, HasRoom, InScale, Met, Shown};
use super::super::facts::Fact::{self, *};
use super::super::facts::Facts;
use super::super::facts::Fitted::BackCourseKey;
use super::{Alert, LOC, Modes, barred, course_given, course_of};
use crate::modes::Lateral::{
    self, BackCourse, GoAround, Gps, Heading as Hdg, Level, Roll, Takeoff, Track as Trk, Vor,
    VorApproach,
};
use crate::modes::Vertical::{self, Glidepath, Glideslope, Pitch};

/// What an active lateral mode needs (9.4, Navigation Modes); any of the sets will do.
fn lateral_needs(mode: Lateral) -> &'static [&'static [Fact]] {
    match mode {
        Hdg => &[&[Heading]],
        Trk => &[&[Track]],
        Gps => &[&[Guided, GpsSource], &[Guided, Switched]],
        Vor | VorApproach => &[&[Range, RangeHeard, Position]],
        Lateral::Localizer | BackCourse => &[&[Localizer, Position]],
        Roll | Level | Takeoff | GoAround => &[&[]],
    }
}

/// What a lateral mode needs to be armed. A station may be out of reach, and a localizer may still
/// be ahead (9.4, Navigation Modes).
fn armed_lateral_needs(mode: Lateral) -> &'static [&'static [Fact]] {
    match mode {
        Gps => &[&[Guided, GpsSource]],
        Vor | VorApproach => &[&[Range]],
        Lateral::Localizer => &[&[Localizer, Position], &[LocalizerAhead, Position]],
        BackCourse => &[&[Localizer, Position]],
        _ => &[],
    }
}

/// What a vertical mode needs (9.3).
fn vertical_needs(mode: Vertical) -> &'static [&'static [Fact]] {
    match mode {
        Pitch | Vertical::Takeoff | Vertical::GoAround => &[&[]],
        Glidepath => &[&[Air, Path]],
        Glideslope => &[&[Air, Slope, Position]],
        _ => &[&[Air]],
    }
}

fn armed_vertical_needs(mode: Vertical) -> &'static [&'static [Fact]] {
    match mode {
        Glidepath => &[&[Air, GlidepathAhead]],
        Glideslope => &[
            &[Air, Localizer, Position],
            &[Air, LocalizerAhead, Position],
        ],
        Vertical::Descent => &[&[Air]],
        _ => &[],
    }
}

/// A lateral mode can stay as it is. What a receiver gives is not flown without a navigation
/// database (9.4, Approaches without Vertical Guidance).
fn lateral_stays(mode: Lateral, facts: Facts) -> bool {
    let receives = matches!(mode, Vor | VorApproach | Lateral::Localizer | BackCourse);
    !(receives && facts.has(NoNavdata)) && given(facts, lateral_needs(mode))
}

/// The same of an armed one. A station is waited for whatever is missing.
fn armed_lateral_stays(mode: Lateral, facts: Facts) -> bool {
    let receives = matches!(mode, Lateral::Localizer | BackCourse);
    !(receives && facts.has(NoNavdata)) && given(facts, armed_lateral_needs(mode))
}

/// A vertical mode can stay as it is, by what is there and by what bars it. A descent ends
/// too where the selected altitude is not below the aircraft (supplement, section 4).
fn vertical_stays(mode: Vertical, facts: Facts) -> bool {
    let descends = barred(facts).is_none() && facts.descent_is(HasRoom) && facts.descent_is(Shown);
    (mode != Vertical::Descent || descends) && given(facts, vertical_needs(mode))
}

/// The same of an armed one. A descent waits for a lower selected altitude.
fn armed_vertical_stays(mode: Vertical, facts: Facts) -> bool {
    let waits = barred(facts).is_none() && facts.descent_is(Ahead);
    (mode != Vertical::Descent || waits) && given(facts, armed_vertical_needs(mode))
}

fn given(facts: Facts, needs: &[&[Fact]]) -> bool {
    needs
        .iter()
        .any(|set| set.iter().all(|fact| facts.has(*fact)))
}

/// An armed mode of `modes` that has no source in the world, or not its course.
pub(in super::super) fn sourceless(modes: Modes, facts: Facts) -> bool {
    let lateral = modes.lateral_armed;
    let descent = modes.descent_armed.map(|_| Vertical::Descent);
    let paths = [modes.path_armed, descent];
    lateral.is_some_and(|mode| !armed_lateral_stays(mode, facts))
        || paths.into_iter().flatten().any(|path| {
            !armed_vertical_stays(path, facts)
                || course_of(path, facts).is_some_and(|course| !modes.on(course))
        })
}

/// What a step in a world makes of `modes`. Where an altitude is being captured this
/// depends on how near it is: those rows are flown, one by one, in the tables beside this.
pub(in super::super) fn stepped(modes: Modes, facts: Facts) -> Modes {
    let mut after = modes;
    let fails = |modes: &mut Modes, alert| {
        if modes.engaged {
            (modes.engaged, modes.alert) = (false, alert);
        }
    };
    if !facts.has(Attitude) {
        fails(&mut after, Alert::Failure);
        after.turn_off();
        return after.settled(facts);
    }
    if !facts.has(Servos) || !facts.has(Air) {
        fails(&mut after, Alert::Failure);
    }
    if facts.has(Held) || facts.has(Trims) {
        fails(&mut after, Alert::ByHand);
    }
    if after.director {
        after = loses(after, facts);
        after = captures(after, facts);
    }
    after.settled(facts)
}

/// Every mode whose source is gone gives way (9.2, Flight Director Operation).
fn loses(mut modes: Modes, facts: Facts) -> Modes {
    let keeps = |mode: &Lateral| armed_lateral_stays(*mode, facts);
    // The source that has changed itself brings its localizer (9.4, Navigation Modes).
    let now = facts.has(SwitchedItself) && !modes.switch_answered;
    modes.switch_answered = facts.has(SwitchedItself);
    let flown = modes.lateral == Gps && modes.lateral_armed.is_none();
    if now && (flown || modes.lateral_armed == Some(Gps)) {
        modes.lateral_armed = Some(LOC);
    }
    modes.lateral_armed = modes.lateral_armed.filter(keeps);
    if !lateral_stays(modes.lateral, facts) {
        if matches!(modes.lateral, Vor | VorApproach) && facts.has(Range) {
            modes.lateral_armed = Some(modes.lateral);
        }
        modes.lateral = Roll;
    }
    let keeps = |mode: Vertical| armed_vertical_stays(mode, facts);
    modes.path_armed = modes.path_armed.filter(|path| keeps(*path));
    modes.descent_armed = modes.descent_armed.filter(|_| keeps(Vertical::Descent));
    if !vertical_stays(modes.vertical, facts) {
        // The descent may be met again, but not where it was given up (9.3, Vertical Navigation
        // Mode).
        if modes.vertical == Vertical::Descent && keeps(Vertical::Descent) {
            modes.descent_armed = Some(ArmedDescent::Crossing);
        }
        modes.vertical = Pitch;
    }
    modes.settled(facts)
}

/// Every armed mode whose course or path is reached becomes active.
fn captures(mut modes: Modes, facts: Facts) -> Modes {
    if let Some(armed) = modes.lateral_armed {
        let localizer = matches!(armed, Lateral::Localizer | BackCourse) && facts.has(Localizer);
        // Which way a localizer is flown shows in the heading, but with a glide slope it is the
        // front course that is meant (9.4, Selecting BC Mode).
        let slope = modes.path_armed == Some(Glideslope);
        let by_key = localizer && facts.is_fitted(BackCourseKey);
        let course = if by_key {
            armed
        } else if localizer && slope {
            LOC
        } else if armed == VorApproach {
            armed
        } else {
            course_given(facts)
        };
        if localizer && !by_key && facts.has(Heading) {
            modes.lateral_armed = (modes.lateral != course).then_some(course);
        }
        let there = match armed {
            // Localizer Approach Mode: it is not captured with the heading far off its course.
            Lateral::Localizer if by_key => facts.has(Heading) && !facts.has(Back),
            BackCourse if by_key => true,
            Lateral::Localizer | BackCourse => {
                localizer && facts.has(Heading) && !(slope && facts.has(Back))
            }
            Gps => facts.has(GpsSource),
            _ => facts.has(RangeHeard),
        };
        let located = facts.has(GpsSource) || (facts.has(Position) && !facts.has(NoNavdata));
        if there && located && facts.has(Near) {
            (modes.lateral, modes.lateral_armed) = (course, None);
        }
        modes = modes.settled(facts);
    }
    if !facts.has(Air) {
        return modes;
    }
    let along = |path| course_of(path, facts).is_none_or(|course| modes.lateral == course);
    let on_path = |path: &Vertical| along(*path) && facts.has(PathMet);
    if let Some(path) = modes.path_armed.filter(on_path) {
        (modes.vertical, modes.path_armed, modes.descent_armed) = (path, None, None);
        return modes;
    }
    let met = match modes.descent_armed {
        Some(ArmedDescent::InScale) => facts.descent_is(InScale),
        Some(ArmedDescent::Crossing) => facts.descent_is(InScale) && facts.descent_is(Met),
        Some(ArmedDescent::Interrupted) => {
            if along(Vertical::Descent) && facts.descent_is(InScale) && !facts.descent_is(Met) {
                modes.descent_armed = Some(ArmedDescent::Crossing);
            }
            false
        }
        // This aircraft arms none by itself.
        Some(ArmedDescent::Next) | None => false,
    };
    if met && along(Vertical::Descent) && facts.descent_is(HasRoom) {
        (modes.vertical, modes.descent_armed) = (Vertical::Descent, None);
    }
    modes
}
