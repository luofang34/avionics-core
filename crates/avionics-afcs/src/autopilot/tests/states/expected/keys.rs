// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The table of keys. A row names the section of the guide that it comes from; the first row of a key
//! that fits holds.

use super::super::facts::Fact::*;
use super::super::facts::Facts;
use super::super::facts::Fitted::*;
use super::{Alert, LOC, Modes, course_given};
use crate::inputs::ReceiverBar;
use crate::keys::{Key, Refusal};
use crate::modes::Lateral::{GoAround, Gps, Heading as Hdg, Level, Roll, Takeoff, Track as Trk};
use crate::modes::Vertical::{self, Glidepath, Glideslope, Pitch};

mod chosen;
mod descent;

use chosen::{approaches, chooses, navigates};

/// What a key does.
enum Does {
    Changes(fn(&mut Modes, Facts)),
    Refuses(Refusal),
}

const fn refuses(why: Refusal) -> Does {
    Does::Refuses(why)
}

/// A row of the table of keys.
struct Row {
    key: Key,
    section: &'static str,
    when: fn(&Modes, Facts) -> bool,
    does: Does,
}

const fn row(key: Key, section: &'static str, when: fn(&Modes, Facts) -> bool, does: Does) -> Row {
    Row {
        key,
        section,
        when,
        does,
    }
}

const CONTROLS: &str = "9.2, AFCS Controls";
const ENGAGING: &str = "9.2, Engaging the Autopilot";
const DISENGAGING: &str = "9.2, Disengaging the Autopilot";
const DIRECTOR: &str = "9.2, Flight Director Operation";
const VERTICAL: &str = "9.3, Vertical Modes";
const GOING_AROUND: &str = "9.3, Go Around and Takeoff Modes";
const NAVIGATION: &str = "9.4, Navigation Modes";
const WITHOUT_PATH: &str = "9.4, Approaches without Vertical Guidance";
const WITH_PATH: &str = "9.4, Approaches with Lateral and Vertical Guidance";
const LEVEL: &str = "9.4, Level Mode";

const fn approach_given(facts: Facts) -> bool {
    facts.has(Localizer) || facts.has(LocalizerAhead) || facts.has(GlidepathAhead)
}

/// The source has a course: there is a needle, and a heading to tell the localizer's front
/// from its back.
const fn has_course(facts: Facts) -> bool {
    if facts.has(GpsSource) {
        facts.has(Guided)
    } else {
        facts.has(RangeHeard) || (facts.has(Localizer) && facts.has(Heading))
    }
}

const fn needs_attitude(key: Key) -> Row {
    let refused = refuses(Refusal::NoAttitude);
    row(key, DIRECTOR, |_, f| !f.has(Attitude), refused)
}

const fn needs_air(key: Key) -> Row {
    row(
        key,
        DIRECTOR,
        |_, f| !f.has(Air),
        refuses(Refusal::NoAirData),
    )
}

const fn always(_: &Modes, _: Facts) -> bool {
    true
}

const fn off(modes: &Modes, _: Facts) -> bool {
    !modes.director
}

/// Neither servos nor a released button: the autopilot cannot engage.
const fn powerless(_: &Modes, facts: Facts) -> bool {
    !facts.has(Servos) || facts.has(Held)
}

const KEYS: &[Row] = &[
    row(
        Key::Protection(true),
        "8.10, Electronic Stability & Protection",
        always,
        Does::Changes(|_, _| {}),
    ),
    row(
        Key::Protection(false),
        "8.10, Electronic Stability & Protection",
        always,
        Does::Changes(|_, _| {}),
    ),
    row(
        Key::Acknowledge,
        DISENGAGING,
        always,
        Does::Changes(|m, _| m.alert = Alert::None),
    ),
    row(
        Key::Disconnect,
        DISENGAGING,
        |m, _| m.engaged,
        Does::Changes(|m, _| (m.engaged, m.alert) = (false, Alert::ByHand)),
    ),
    row(
        Key::Disconnect,
        DISENGAGING,
        always,
        Does::Changes(|m, _| m.alert = Alert::None),
    ),
    // The autopilot.
    row(
        Key::Autopilot,
        DISENGAGING,
        |m, f| m.engaged && f.has(Attitude) && f.has(Air),
        Does::Changes(|m, _| (m.engaged, m.alert) = (false, Alert::ByHand)),
    ),
    row(
        Key::Autopilot,
        DISENGAGING,
        |m, _| m.alert != Alert::None,
        Does::Changes(|m, _| m.alert = Alert::None),
    ),
    needs_attitude(Key::Autopilot),
    needs_air(Key::Autopilot),
    row(
        Key::Autopilot,
        ENGAGING,
        powerless,
        refuses(Refusal::ServosNotReady),
    ),
    row(
        Key::Autopilot,
        ENGAGING,
        always,
        Does::Changes(|m, _| (m.director, m.engaged, m.alert) = (true, true, Alert::None)),
    ),
    needs_attitude(Key::Level),
    needs_air(Key::Level),
    row(
        Key::Level,
        CONTROLS,
        |_, f| !f.is_fitted(LevelKey),
        refuses(Refusal::NotFitted),
    ),
    row(
        Key::Level,
        LEVEL,
        |m, f| !m.engaged && powerless(m, f),
        refuses(Refusal::ServosNotReady),
    ),
    row(
        Key::Level,
        LEVEL,
        always,
        Does::Changes(|m, _| {
            m.alert = if m.engaged { m.alert } else { Alert::None };
            (m.director, m.engaged) = (true, true);
            m.disarm();
            (m.lateral, m.vertical) = (Level, Vertical::Level);
        }),
    ),
    // The director.
    needs_attitude(Key::Director),
    row(
        Key::Director,
        CONTROLS,
        |m, _| m.engaged,
        refuses(Refusal::AutopilotEngaged),
    ),
    row(
        Key::Director,
        CONTROLS,
        off,
        Does::Changes(|m, _| m.director = true),
    ),
    row(
        Key::Director,
        CONTROLS,
        always,
        Does::Changes(|m, _| m.turn_off()),
    ),
    needs_attitude(Key::YawDamper),
    row(
        Key::YawDamper,
        CONTROLS,
        always,
        refuses(Refusal::NotFitted),
    ),
    needs_attitude(Key::TakeoffGoAround),
    row(
        Key::TakeoffGoAround,
        GOING_AROUND,
        |_, f| f.has(Ground) && !f.is_fitted(TakeoffMode),
        refuses(Refusal::NotFitted),
    ),
    row(
        Key::TakeoffGoAround,
        GOING_AROUND,
        always,
        Does::Changes(|m, f| {
            m.director = true;
            if m.engaged && !f.has(Ground) && !f.is_fitted(FliesGoAround) {
                (m.engaged, m.alert) = (false, Alert::ByHand);
            }
            m.disarm();
            (m.lateral, m.vertical) = if f.has(Ground) {
                (Takeoff, Vertical::Takeoff)
            } else {
                (GoAround, Vertical::GoAround)
            };
        }),
    ),
    // The lateral modes.
    needs_attitude(Key::Heading),
    row(
        Key::Heading,
        DIRECTOR,
        |m, f| !f.has(Heading) && m.lateral != Hdg,
        refuses(Refusal::NoHeading),
    ),
    row(
        Key::Heading,
        "9.4, Heading Select Mode",
        always,
        Does::Changes(|m, _| {
            m.director = true;
            m.lateral = if m.lateral == Hdg { Roll } else { Hdg };
        }),
    ),
    needs_attitude(Key::Track),
    row(
        Key::Track,
        CONTROLS,
        |_, f| !f.is_fitted(TrackMode),
        refuses(Refusal::NotFitted),
    ),
    row(
        Key::Track,
        DIRECTOR,
        |m, f| !f.has(Track) && m.lateral != Trk,
        refuses(Refusal::NoPosition),
    ),
    row(
        Key::Track,
        "9.4, Track Select Mode",
        always,
        Does::Changes(|m, _| {
            m.director = true;
            m.lateral = if m.lateral == Trk { Roll } else { Trk };
        }),
    ),
    needs_attitude(Key::Navigation),
    row(
        Key::Navigation,
        CONTROLS,
        |m, _| m.on_a_path(),
        Does::Changes(|m, _| m.leave_path()),
    ),
    row(
        Key::Navigation,
        CONTROLS,
        |m, _| m.lateral_armed.is_some(),
        Does::Changes(|m, _| m.lateral_armed = None),
    ),
    row(
        Key::Navigation,
        DIRECTOR,
        |m, _| m.on_a_course(),
        Does::Changes(|m, _| m.lateral = Roll),
    ),
    row(
        Key::Navigation,
        NAVIGATION,
        |_, f| !f.has(GpsSource) && !f.has(Position),
        refuses(Refusal::Receiver(ReceiverBar::NoPosition)),
    ),
    row(
        Key::Navigation,
        WITHOUT_PATH,
        |_, f| !f.has(GpsSource) && f.has(NoNavdata),
        refuses(Refusal::Receiver(ReceiverBar::NoDatabase)),
    ),
    row(
        Key::Navigation,
        NAVIGATION,
        |_, f| !has_course(f),
        refuses(Refusal::NoGuidance),
    ),
    row(
        Key::Navigation,
        NAVIGATION,
        always,
        Does::Changes(navigates),
    ),
    needs_attitude(Key::Approach),
    row(
        Key::Approach,
        DIRECTOR,
        |m, _| m.on_a_path(),
        Does::Changes(|m, _| {
            // The course flown until the localizer is met is not the approach's.
            let leads = m.lateral_armed == Some(LOC);
            m.leave_path();
            m.lateral_armed = None;
            if m.on_a_course() && !leads {
                m.lateral = Roll;
            }
        }),
    ),
    row(
        Key::Approach,
        CONTROLS,
        |m, f| !approach_given(f) && m.approach_course.is_some(),
        Does::Changes(|m, _| {
            if m.lateral_armed == m.approach_course {
                m.lateral_armed = None;
            } else {
                m.lateral = Roll;
            }
            m.approach_course = None;
        }),
    ),
    row(
        Key::Approach,
        WITHOUT_PATH,
        |m, f| !approach_given(f) && m.on_a_course(),
        refuses(Refusal::NoPath),
    ),
    row(
        Key::Approach,
        WITHOUT_PATH,
        |_, f| !f.has(GpsSource) && !f.has(Position) && !approach_given(f),
        refuses(Refusal::Receiver(ReceiverBar::NoPosition)),
    ),
    row(
        Key::Approach,
        WITHOUT_PATH,
        |_, f| !f.has(GpsSource) && f.has(NoNavdata) && !approach_given(f),
        refuses(Refusal::Receiver(ReceiverBar::NoDatabase)),
    ),
    row(
        Key::Approach,
        NAVIGATION,
        |_, f| !has_course(f) && !f.has(Localizer),
        refuses(Refusal::NoGuidance),
    ),
    row(
        Key::Approach,
        WITH_PATH,
        |_, f| approach_given(f) && !f.has(Position),
        refuses(Refusal::Receiver(ReceiverBar::NoPosition)),
    ),
    row(
        Key::Approach,
        WITHOUT_PATH,
        |_, f| f.has(Localizer) && f.has(NoNavdata),
        refuses(Refusal::Receiver(ReceiverBar::NoDatabase)),
    ),
    row(
        Key::Approach,
        DIRECTOR,
        |_, f| approach_given(f) && !f.has(Air),
        refuses(Refusal::NoAirData),
    ),
    row(
        Key::Approach,
        WITHOUT_PATH,
        |_, f| !approach_given(f),
        Does::Changes(|m, f| {
            navigates(m, f);
            m.approach_course = Some(course_given(f));
        }),
    ),
    row(Key::Approach, WITH_PATH, always, Does::Changes(approaches)),
    // The vertical modes.
    needs_attitude(Key::Altitude),
    needs_air(Key::Altitude),
    row(
        Key::Altitude,
        "9.3, Altitude Hold Mode",
        always,
        Does::Changes(|m, _| chooses(m, Vertical::Altitude)),
    ),
    needs_attitude(Key::VerticalSpeed),
    needs_air(Key::VerticalSpeed),
    row(
        Key::VerticalSpeed,
        "9.3, Vertical Speed Mode",
        always,
        Does::Changes(|m, _| chooses(m, Vertical::VerticalSpeed)),
    ),
    needs_attitude(Key::Airspeed),
    needs_air(Key::Airspeed),
    row(
        Key::Airspeed,
        "9.3, Indicated Airspeed Mode",
        always,
        Does::Changes(|m, _| chooses(m, Vertical::Airspeed)),
    ),
    // The references.
    needs_attitude(Key::Wheel(0)),
    row(Key::Wheel(0), CONTROLS, off, refuses(Refusal::DirectorOff)),
    row(
        Key::Wheel(0),
        VERTICAL,
        |m, _| {
            matches!(
                m.vertical,
                Pitch | Vertical::Altitude | Vertical::VerticalSpeed | Vertical::Airspeed
            )
        },
        Does::Changes(|_, _| {}),
    ),
    row(
        Key::Wheel(0),
        VERTICAL,
        always,
        refuses(Refusal::NothingToAdjust),
    ),
    needs_attitude(Key::Bank(0)),
    row(
        Key::Bank(0),
        "9.4, Roll Hold Mode",
        off,
        refuses(Refusal::DirectorOff),
    ),
    // Everything here flies with its wings level, where no bank is kept.
    row(
        Key::Bank(0),
        "9.4, Roll Hold Mode",
        always,
        refuses(Refusal::NothingToAdjust),
    ),
];

/// The keys of the table: one of each, however far a wheel is turned.
fn same_key(a: Key, b: Key) -> bool {
    core::mem::discriminant(&a) == core::mem::discriminant(&b)
}

/// What `key` makes of `modes`, with the section that says so; none where the table has no row.
pub(in super::super) fn pressed(
    key: Key,
    modes: Modes,
    facts: Facts,
) -> Option<(&'static str, Result<Modes, Refusal>)> {
    let mut rows = KEYS.iter().chain(descent::KEY);
    let row = rows.find(|row| same_key(row.key, key) && (row.when)(&modes, facts))?;
    let after = match row.does {
        Does::Refuses(why) => Err(why),
        Does::Changes(change) => {
            let mut after = modes;
            change(&mut after, facts);
            Ok(after.settled(facts))
        }
    };
    Some((row.section, after))
}
