// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When a course that is waited for is flown.

use avionics_base::navdata::ApproachGuidance;

use super::flight::Flight;
use super::given::{self, TRUE_AIRSPEED_KT};
use crate::inputs::Inputs;
use crate::installation::tests::decks::FIRST;
use crate::installation::{CourseCapture, Installation};
use crate::keys::{Event, Key};
use crate::modes::{Lateral, Vertical};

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

/// The lateral mode while the director is on.
fn lateral_mode(flight: &Flight) -> Option<Lateral> {
    flight.shown().director.map(|director| director.lateral)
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

/// 190-02177-03_b, section 7.4: a key for the back course arms and flies that, and the localizer is
/// not captured with the heading more than 105 degrees off its course. The guide is silent on one
/// of the keys pressed in the mode of another; there the one that is flown goes on until the other
/// is captured.
#[test]
fn a_key_for_the_back_course_leaves_the_front_course_to_the_others() {
    let mut of: Installation = FIRST;
    of.fitted.back_course_key = true;
    for front in [Key::Navigation, Key::Approach] {
        let mut flight = Flight::of(of);
        flight.inputs = given::back_along_localizer(4.0);
        flight.press(Key::BackCourse).unwrap();
        flight.step();
        let waits = (Lateral::Roll, Some(Lateral::BackCourse));
        assert_eq!(lateral(&flight), waits);
        flight.inputs = given::back_along_localizer(0.0);
        flight.step();
        assert_eq!(lateral(&flight), (Lateral::BackCourse, None));
        flight.press(front).unwrap();
        flight.step();
        let both = (Lateral::BackCourse, Some(Lateral::Localizer));
        assert_eq!(lateral(&flight), both, "{front:?}");
        flight.inputs = given::by_localizer(0.0, 0.6);
        flight.step();
        assert_eq!(lateral(&flight), (Lateral::Localizer, None), "{front:?}");
        // A glide slope that is armed or flown ends with its course.
        flight.inputs = given::by_localizer(0.0, 0.05);
        flight.step();
        let vertical = |flight: &Flight| flight.shown().director.unwrap().vertical;
        let is_approach = front == Key::Approach;
        assert_eq!(vertical(&flight) == Vertical::Glideslope, is_approach);
        flight.press(Key::BackCourse).unwrap();
        assert_eq!(lateral(&flight), (Lateral::BackCourse, None), "{front:?}");
        assert_eq!(vertical(&flight), Vertical::Pitch);
        flight.press(Key::BackCourse).unwrap();
        assert_eq!(lateral(&flight), (Lateral::Roll, None), "{front:?}");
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

/// On the arc of this number and along it, with the course to the east as its line here.
fn along_arc(arc: Option<u32>) -> Inputs {
    on_arc(given::by_glidepath(0.5), arc)
}

/// The same section: an arc that the crew has left for a heading or for roll hold is flown again
/// only when its leg was activated anew.
#[test]
fn an_arc_that_the_crew_has_left_is_not_taken_up_again() {
    let leave = [
        Key::Heading,
        Key::Track,
        Key::Navigation,
        Key::Level,
        Key::TakeoffGoAround,
        Key::Director,
    ];
    let flown = (Lateral::Gps, None);
    for (ends_when_left, key, back) in leave
        .iter()
        .flat_map(|key| [Key::Navigation, Key::Approach].map(|back| (*key, back)))
        .flat_map(|(key, back)| [true, false].map(|ends| (ends, key, back)))
    {
        let mut of: Installation = FIRST;
        of.rules.arc.ends_when_left = ends_when_left;
        let mut flight = Flight::of(of);
        flight.inputs = along_arc(Some(7));
        flight.press(Key::Navigation).unwrap();
        flight.step();
        assert_eq!(lateral(&flight), flown);
        flight.press(key).unwrap();
        flight.step();
        let left = lateral_mode(&flight);
        assert_ne!(left, Some(Lateral::Gps), "{key:?}");
        flight.press(back).unwrap();
        flight.step();
        if !ends_when_left {
            assert_eq!(lateral(&flight), flown, "{key:?}, {back:?}");
            continue;
        }
        let waits = (left.unwrap_or_default(), Some(Lateral::Gps));
        assert_eq!(lateral(&flight), waits, "{key:?}, {back:?}");
        // The next leg, or the same one activated anew.
        for next in [None, Some(8)] {
            let mut flight = flight.clone();
            flight.inputs = along_arc(next);
            flight.step();
            assert_eq!(lateral(&flight), flown, "{key:?}, {back:?}, {next:?}");
        }
    }
}

/// Whoever has not left it on the arc flies it: it becomes the active leg while the course is
/// armed, or the plan leads nowhere for a while.
#[test]
fn an_arc_that_the_crew_has_not_left_is_flown() {
    let mut of: Installation = FIRST;
    of.rules.arc.ends_when_left = true;
    let mut flight = Flight::of(of);
    flight.inputs = along_arc(None);
    flight.press(Key::Navigation).unwrap();
    flight.press(Key::Heading).unwrap();
    flight.inputs = on_arc(given::along_plan(8.0), None);
    flight.press(Key::Navigation).unwrap();
    assert_eq!(lateral(&flight), (Lateral::Heading, Some(Lateral::Gps)));
    flight.inputs = along_arc(Some(7));
    flight.step();
    assert_eq!(lateral(&flight), (Lateral::Gps, None));
    flight.inputs.plan.as_mut().unwrap().steering = None;
    flight.step();
    assert_eq!(lateral(&flight), (Lateral::Roll, None));
    flight.inputs = along_arc(Some(7));
    // The first press answers the loss, and does what it always does.
    flight.press(Key::Navigation).unwrap();
    flight.step();
    assert_eq!(lateral(&flight), (Lateral::Gps, None));
}

/// 190-02177-03_b, section 7.4: when vectors to the final course are activated with an approach mode
/// active, the wings go level. What the other keys have chosen goes on, and so does what waits. In
/// a deck without that all of it goes on.
#[test]
fn vectors_to_the_final_course_end_an_approach_that_is_flown() {
    let mut of: Installation = FIRST;
    of.fitted.vor_approach = true;
    of.rules.approach_ends_with_vectors = true;
    let mut unmoved = of;
    unmoved.rules.approach_ends_with_vectors = false;
    let places: [(fn() -> Inputs, Lateral); 5] = [
        (|| given::along_plan(0.0), Lateral::Gps),
        (|| given::by_glidepath(0.5), Lateral::Gps),
        (|| given::by_glidepath(0.05), Lateral::Gps),
        (|| given::by_localizer(0.0, 0.05), Lateral::Localizer),
        (given::on_radial, Lateral::VorApproach),
    ];
    for (place, mode) in places {
        for (of, key) in [
            (of, Key::Approach),
            (of, Key::Navigation),
            (unmoved, Key::Approach),
        ] {
            let mut flight = Flight::of(of);
            flight.inputs = place();
            flight.press(key).unwrap();
            flight.step();
            let before = lateral(&flight);
            if key == Key::Approach {
                assert_eq!(before, (mode, None));
            }
            flight.tell(Event::VectorsToFinal);
            flight.step();
            if key == Key::Navigation || of == unmoved {
                assert_eq!(lateral(&flight), before, "{mode:?}");
                continue;
            }
            let director = flight.shown().director.unwrap();
            assert_eq!(lateral(&flight), (Lateral::Roll, None), "{mode:?}");
            assert_eq!(director.vertical, Vertical::Pitch, "{mode:?}");
            assert_eq!(director.commands.unwrap().roll_deg, 0.0, "{mode:?}");
            let lost = director.flashing.lost_lateral.unwrap();
            assert_eq!(lost.mode, mode);
            flight.press(Key::Approach).unwrap();
            flight.step();
            assert_eq!(lateral(&flight), before, "{mode:?}");
        }
    }
    // The plan is flown by its own key here, and the localizer waits.
    let mut flight = Flight::of(of);
    flight.inputs = given::to_approach(ApproachGuidance::Ils, true);
    flight.press(Key::Navigation).unwrap();
    flight.press(Key::Approach).unwrap();
    let before = (Lateral::Gps, Some(Lateral::Localizer));
    assert_eq!(lateral(&flight), before);
    flight.tell(Event::VectorsToFinal);
    flight.step();
    assert_eq!(lateral(&flight), before);
}

/// 190-02177-03_b, sections 7.3 and 7.4: a mode that loses its signal gives way to level wings, and
/// a radial is armed again where another station is tuned.
#[test]
fn a_radial_without_its_signal_waits_only_where_the_installation_says_so() {
    let mut of: Installation = FIRST;
    of.fitted.vor_approach = true;
    for (key, mode) in [
        (Key::Navigation, Lateral::Vor),
        (Key::Approach, Lateral::VorApproach),
    ] {
        for ends in [false, true] {
            of.rules.radial_ends_with_signal = ends;
            for is_tuned in [false, true] {
                let mut flight = Flight::of(of);
                flight.inputs = given::on_radial();
                flight.press(key).unwrap();
                flight.step();
                assert_eq!(lateral(&flight), (mode, None));
                let course = flight.inputs.course.as_mut().unwrap();
                course.needle = None;
                course.beside_nm = None;
                if is_tuned {
                    flight.tell(Event::StationTuned);
                }
                flight.step();
                let waits = is_tuned || !ends;
                let expected = (Lateral::Roll, waits.then_some(mode));
                assert_eq!(lateral(&flight), expected, "{ends} {is_tuned}");
                flight.inputs.course = given::on_radial().course;
                flight.step();
                let now = if waits { mode } else { Lateral::Roll };
                assert_eq!(lateral(&flight), (now, None), "{ends} {is_tuned}");
            }
        }
    }
}
