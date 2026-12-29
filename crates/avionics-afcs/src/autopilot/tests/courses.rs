// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When a course that is waited for is flown.

use avionics_base::navdata::ApproachGuidance;

use super::flight::Flight;
use super::given::{self, TRUE_AIRSPEED_KT};
use crate::inputs::Inputs;
use crate::installation::tests::decks::FIRST;
use crate::installation::{CourseCapture, Installation};
use crate::keys::Key;
use crate::modes::Lateral;

/// What is shown at `inputs`, flown across to the north, `right_nm` to the right of its course to
/// the east. One dot is 0.2 nautical miles.
fn across(mut inputs: Inputs, right_nm: f64) -> Inputs {
    given::turns(&mut inputs, [0.0, 0.0], TRUE_AIRSPEED_KT);
    let course = inputs.course.as_mut().unwrap();
    course.needle = Some(-right_nm / 0.4);
    course.beside_nm = Some(right_nm);
    inputs
}

/// The lateral mode that is flown, and the one that waits.
fn lateral(flight: &Flight) -> (Lateral, Option<Lateral>) {
    let director = flight.shown().director.unwrap();
    (director.lateral, director.lateral_armed)
}

/// 190-02177-03_b, section 7.4: an armed course becomes active within one dot. The turn from
/// across takes more than half a mile, so an aircraft that waits for that flies through the course
/// and comes back.
#[test]
fn a_course_is_captured_where_the_installation_says() {
    let places: [(Lateral, fn() -> Inputs); 3] = [
        (Lateral::Gps, || given::along_plan(0.0)),
        (Lateral::Vor, given::on_radial),
        (Lateral::Localizer, || given::by_localizer(0.0, 0.6)),
    ];
    for (mode, place) in places {
        for capture in [CourseCapture::Ahead, CourseCapture::Near] {
            let mut of: Installation = FIRST;
            of.rules.course_capture = capture;
            let mut flight = Flight::of(of);
            flight.inputs = across(place(), 2.0);
            flight.press(Key::Navigation).unwrap();
            let waits = (Lateral::Roll, Some(mode));
            flight.step();
            assert_eq!(lateral(&flight), waits, "{capture:?}");
            flight.inputs = across(place(), 0.5);
            flight.step();
            let turns = capture == CourseCapture::Ahead;
            let there = if turns { (mode, None) } else { waits };
            assert_eq!(lateral(&flight), there, "{capture:?}");
            flight.inputs = across(place(), 0.19);
            flight.step();
            assert_eq!(lateral(&flight), (mode, None), "{capture:?}");
        }
    }
}

/// `inputs` on the arc of this number, or on another leg.
fn on_arc(mut inputs: Inputs, arc: Option<u32>) -> Inputs {
    inputs.plan.as_mut().unwrap().arc = arc;
    inputs
}

/// The same section: a localizer or a radial that is armed on an arc becomes active when the arc is
/// completed, though the needle comes to life long before.
#[test]
fn an_arc_is_flown_to_its_end_before_the_localizer() {
    for (is_flown_out, on_the_arc) in [
        (true, (Lateral::Gps, Some(Lateral::Localizer))),
        (false, (Lateral::Localizer, None)),
    ] {
        let mut of: Installation = FIRST;
        of.rules.arc.is_flown_out = is_flown_out;
        let switched = |right_nm: f64, arc| {
            let mut inputs = on_arc(given::switched(false, 0.6), arc);
            let course = inputs.course.as_mut().unwrap();
            course.needle = Some(-right_nm / 2.0);
            course.beside_nm = Some(right_nm);
            inputs
        };
        // The key for the approach arms the localizer, or the source does it when it changes.
        for is_by_key in [true, false] {
            let mut flight = Flight::of(of);
            flight.inputs = on_arc(given::to_approach(ApproachGuidance::Ils, true), Some(7));
            flight.press(Key::Navigation).unwrap();
            if is_by_key {
                flight.press(Key::Approach).unwrap();
            }
            flight.inputs = switched(1.6, Some(7));
            flight.step();
            let waits = (Lateral::Gps, Some(Lateral::Localizer));
            assert_eq!(lateral(&flight), waits, "{is_by_key}");
            flight.inputs = switched(0.1, Some(7));
            flight.step();
            assert_eq!(lateral(&flight), on_the_arc, "{is_by_key}");
            flight.inputs = switched(0.1, None);
            flight.step();
            assert_eq!(lateral(&flight), (Lateral::Localizer, None), "{is_by_key}");
        }
    }
}
