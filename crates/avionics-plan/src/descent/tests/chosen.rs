// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the crew chooses.

use avionics_base::navdata::PointKind;

use super::*;
use crate::Direct;
use crate::plan::tests::point;

fn angle(path: &mut DescentPath, flown: &Small, aircraft: &Aircraft) -> f64 {
    let descent = path.step(flown, aircraft, wanted).unwrap();
    descent.crossing.angle_deg
}

#[test]
fn an_angle_or_a_rate_of_the_crew_counts_for_one_crossing() {
    let mut flown = north(&[(1, 9_000.0), (2, 3_000.0)]);
    let here = aircraft(0.5, 12_000.0);
    let mut path = path();
    let [one, two] = [1, 2].map(|place| id(&flown, place));
    path.choose_angle(one, 3.5).unwrap();
    assert_eq!(angle(&mut path, &flown, &here), 3.5);
    // 3 degrees are 318.4 ft for each mile, and two miles are flown in a minute.
    path.choose_rate(one, 636.9, 120.0).unwrap();
    assert!((angle(&mut path, &flown, &here) - 3.0).abs() < 0.001);
    let descent = path.step(&flown, &here, wanted).unwrap();
    near(descent.path_fpm.unwrap(), 636.9);
    // The next one has the usual one, and an own one again.
    assert_eq!(descent.next.unwrap().angle_deg, 2.5);
    path.choose_angle(two, 4.0).unwrap();
    assert_eq!(angle(&mut path, &flown, &here), 2.5);
    activate(&mut flown, 2, NOWHERE);
    assert_eq!(angle(&mut path, &flown, &aircraft(1.5, 9_000.0)), 4.0);
    path.forget();
    assert_eq!(angle(&mut path, &flown, &aircraft(1.5, 9_000.0)), 2.5);
}

/// The path would pass below the crossing before.
#[test]
fn an_angle_that_is_too_flat_for_two_crossings_is_that_of_the_line_between_them() {
    let flown = north(&[(1, 30_000.0), (2, 3_000.0)]);
    let mut path = path();
    path.choose_angle(id(&flown, 2), 3.0).unwrap();
    let next = path
        .step(&flown, &aircraft(0.5, 31_000.0), wanted)
        .unwrap()
        .next;
    assert!(next.unwrap().angle_deg > 4.0);
}

#[test]
fn what_leads_not_down_or_too_steeply_down_is_refused() {
    let flown = north(&[(2, 3_000.0)]);
    let two = id(&flown, 2);
    let mut path = path();
    path.choose_angle(two, 6.0).unwrap();
    let before = path;
    for deg in [0.0, -2.0, 90.0, f64::NAN, f64::INFINITY] {
        assert_eq!(path.choose_angle(two, deg), Err(DescentRefusal::NotDown));
    }
    assert_eq!(path.choose_angle(two, 6.01), Err(DescentRefusal::TooSteep));
    for (fpm, kt, why) in [
        (4_001.0, 600.0, DescentRefusal::TooSteep),
        (3_000.0, 120.0, DescentRefusal::TooSteep),
        (500.0, 0.0, DescentRefusal::NotDown),
        (500.0, -5.0, DescentRefusal::NotDown),
        (0.0, 120.0, DescentRefusal::NotDown),
        (f64::NAN, 120.0, DescentRefusal::NotDown),
        (500.0, f64::NAN, DescentRefusal::NotDown),
    ] {
        assert_eq!(path.choose_rate(two, fpm, kt), Err(why), "{fpm} {kt}");
    }
    assert_eq!(path, before);
}

/// It must not come back when the crew gives the same leg an altitude again.
#[test]
fn what_was_chosen_goes_with_its_crossing() {
    let here = aircraft(0.5, 12_000.0);
    let flown = north(&[(1, 9_000.0), (2, 3_000.0)]);
    let [one, two] = [1, 2].map(|place| id(&flown, place));
    // Behind the aircraft, without an altitude, and out of the plan.
    let mut behind = flown.clone();
    activate(&mut behind, 2, NOWHERE);
    let mut without = flown.clone();
    let altitude = CrewAltitude::Off;
    let command = PlanCommand::SetAltitude { leg: one, altitude };
    let _done = carry_out(&mut without, &command, &NOWHERE).unwrap();
    for changed in [behind, without] {
        let mut path = path();
        path.choose_angle(one, 3.5).unwrap();
        let _descent = path.step(&changed, &here, wanted);
        assert_eq!(angle(&mut path, &flown, &here), 2.5);
    }
    // For the one that comes later it stays meanwhile.
    let mut path = path();
    path.choose_angle(two, 3.5).unwrap();
    let next = path.step(&flown, &here, wanted).unwrap().next;
    assert_eq!(next.unwrap().angle_deg, 3.5);
}

#[test]
fn the_crew_goes_down_at_once_past_what_lies_before() {
    let mut flown = north(&[(1, 9_000.0), (2, 3_000.0), (3, 2_000.0)]);
    let here = aircraft(0.5, 12_000.0);
    let mut path = path();
    let two = id(&flown, 2);
    path.fly_direct(two, &flown, &here, wanted).unwrap();
    let descent = path.step(&flown, &here, wanted).unwrap();
    assert_eq!((descent.crossing.leg, descent.is_direct), (two, true));
    // The path begins here and is spread over all of the way.
    near(descent.above_path_ft, 0.0);
    near(descent.top_nm, 0.0);
    near(descent.to_go_nm, 1.5 * degree_nm());
    assert_eq!(descent.next.unwrap().leg, id(&flown, 3));
    let ends: Vec<_> = path.profile(&flown, wanted).ends().collect();
    let why = Unfit::PassedOver;
    assert_eq!(ends[1], AtEnd::Unfit { ft: 9_000.0, why });
    assert!(descent.has_begun);
    // On the way the line stays where it is.
    let later = path
        .step(&flown, &aircraft(0.75, 12_000.0), wanted)
        .unwrap();
    near(later.above_path_ft, 9_000.0 / 6.0);
    // Another angle leads to the same one.
    path.choose_angle(two, 2.0).unwrap();
    let steeper = path.step(&flown, &here, wanted).unwrap();
    assert_eq!((steeper.crossing.leg, steeper.is_direct), (two, true));
    // What is chosen for another one ends it.
    let mut other = path;
    other.choose_angle(id(&flown, 1), 3.0).unwrap();
    let first = other.step(&flown, &here, wanted).unwrap();
    assert_eq!(
        (first.is_direct, first.crossing.leg),
        (false, id(&flown, 1))
    );
    // Behind it the plan goes on as ever.
    activate(&mut flown, 3, NOWHERE);
    let behind = path.step(&flown, &aircraft(2.5, 3_000.0), wanted).unwrap();
    assert_eq!((behind.is_direct, behind.crossing.angle_deg), (false, 2.5));
}

#[test]
fn what_cannot_be_flown_direct_down_to_is_refused_and_changes_nothing() {
    let flown = north(&[(1, 9_000.0), (2, 3_000.0)]);
    let [one, two, three] = [1, 2, 3].map(|place| id(&flown, place));
    let mut path = path();
    let before = path;
    let near_it = 1.0 - 5.0 / degree_nm();
    let nowhere = Aircraft {
        at: None,
        ..aircraft(0.5, 12_000.0)
    };
    let blind = Aircraft {
        altitude_ft: None,
        ..aircraft(0.5, 12_000.0)
    };
    let no_path = DescentRefusal::NoPath;
    for (leg, aircraft, why) in [
        (three, aircraft(0.5, 12_000.0), DescentRefusal::NoCrossing),
        (one, aircraft(near_it, 9_000.0), DescentRefusal::NotDown),
        (one, aircraft(near_it, 8_000.0), DescentRefusal::NotDown),
        // Here no foot more than the steepest path is let pass.
        (one, aircraft(near_it, 12_210.0), DescentRefusal::TooSteep),
        (two, nowhere, no_path(NoDescent::NoPlace)),
        (two, blind, no_path(NoDescent::NoAltitude)),
    ] {
        let refused = path.fly_direct(leg, &flown, &aircraft, wanted);
        assert_eq!(refused, Err(why));
        assert_eq!(path, before);
    }
    let just = aircraft(near_it, 12_180.0);
    // 4,000 ft in a minute are 500 for a mile at this speed.
    let fast = Aircraft {
        ground_kt: Some(480.0),
        ..just
    };
    let refused = path.fly_direct(one, &flown, &fast, wanted);
    assert_eq!(refused, Err(DescentRefusal::TooSteep));
    let kt = fast.ground_kt;
    for (ft, is_done) in [(11_520.0, false), (11_480.0, true)] {
        let aircraft = Aircraft {
            ground_kt: kt,
            ..aircraft(near_it, ft)
        };
        let done = path.clone().fly_direct(one, &flown, &aircraft, wanted);
        assert_eq!(done.is_ok(), is_done, "{ft}");
    }
    path.fly_direct(one, &flown, &just, wanted).unwrap();
}

/// The top lies at the aircraft itself, by a hair before or behind it.
#[test]
fn a_descent_at_once_has_begun_from_any_height() {
    let flown = north(&[(2, 3_000.0)]);
    for step in 0..200 {
        let here = aircraft(0.5, 3_100.0 + 45.7 * f64::from(step));
        let mut path = path();
        path.fly_direct(id(&flown, 2), &flown, &here, wanted)
            .unwrap();
        assert!(path.step(&flown, &here, wanted).unwrap().has_begun);
        // It has begun for good, as any other.
        let lower = Aircraft {
            altitude_ft: here.altitude_ft.map(|ft| ft - 50.0),
            ..here
        };
        let _descent = path.step(&flown, &here, wanted).unwrap();
        let descent = path.step(&flown, &lower, wanted).unwrap();
        assert!(descent.has_begun || descent.top_s.unwrap() > RULES.begins_again_s);
    }
}

#[test]
fn what_is_chosen_before_the_flight_stays() {
    let mut flown = small();
    set(&mut flown, 2, 3_000.0);
    let two = id(&flown, 2);
    let here = aircraft(0.5, 9_000.0);
    let mut path = path();
    path.choose_angle(two, 4.0).unwrap();
    assert_eq!(path.step(&flown, &here, wanted), Err(NoDescent::NoCrossing));
    activate(&mut flown, 1, NOWHERE);
    assert_eq!(angle(&mut path, &flown, &here), 4.0);
}

/// The altitude that the crew gives with a direct course counts, in the plan and outside it.
#[test]
fn an_altitude_given_with_a_direct_course_is_come_down_to() {
    let direct = Direct {
        altitude: CrewAltitude::Own(At(4_000.0)),
        ..Direct::STRAIGHT
    };
    let flown = north(&[(1, 9_000.0), (2, 3_000.0)]);
    let elsewhere = point("ELSE", PointKind::Fix, 2.0, 0.0);
    for command in [
        PlanCommand::DirectTo {
            leg: id(&flown, 2),
            direct,
        },
        PlanCommand::DirectToPoint {
            point: elsewhere,
            direct,
        },
    ] {
        let mut flown = flown.clone();
        let _done = carry_out(&mut flown, &command, &at(0.5)).unwrap();
        let mut path = path();
        let here = aircraft(0.5, 12_000.0);
        let descent = path.step(&flown, &here, wanted).unwrap();
        assert_eq!(
            (descent.crossing.ft, descent.crossing.angle_deg),
            (4_000.0, 2.5)
        );
        near(descent.to_go_nm, 1.5 * degree_nm());
        assert_eq!(descent.next, None);
        let leg = flown.active().unwrap().leg().id();
        path.choose_angle(leg, 3.5).unwrap();
        assert_eq!(angle(&mut path, &flown, &here), 3.5);
        path.fly_direct(leg, &flown, &here, wanted).unwrap();
        near(path.step(&flown, &here, wanted).unwrap().above_path_ft, 0.0);
    }
}
