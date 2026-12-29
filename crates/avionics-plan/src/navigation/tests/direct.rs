// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Flying direct to a point, and going back to the plan.

use avionics_base::navdata::{AltitudeLimit, NavPoint, PointKind};

use super::*;
use crate::plan::tests::point;
use crate::{CrewAltitude, Direct};

const STRAIGHT: Direct = Direct::STRAIGHT;

fn off(lat_deg: f64, lon_deg: f64) -> Here {
    Here {
        at: Some(LatLon::new(lat_deg, lon_deg)),
    }
}

fn aside() -> NavPoint {
    point("ASIDE", PointKind::Fix, 1.5, 1.0)
}

/// Flies direct to the leg at `place`.
fn to_leg(flown: &mut Small, place: usize, direct: Direct, here: Here) {
    let leg = id(flown, place);
    fly(flown, &PlanCommand::DirectTo { leg, direct }, here);
}

fn to_point(flown: &mut Small, point: NavPoint, here: Here) {
    let direct = STRAIGHT;
    fly(flown, &PlanCommand::DirectToPoint { point, direct }, here);
}

fn fly(flown: &mut Small, command: &PlanCommand, here: Here) {
    let outcome = carry_out(flown, command, &here).unwrap();
    assert!(outcome.active_changed && !outcome.plan_changed);
}

fn refused(flown: &mut Small, command: &PlanCommand, here: Here, why: PlanRefusal) {
    let before = flown.clone();
    assert_eq!(can(flown, command, &here), Err(why));
    assert_eq!(carry_out(flown, command, &here).err(), Some(why));
    assert!(*flown == before, "{why:?} has changed something");
}

#[test]
fn direct_to_a_leg_the_plan_goes_on_from_there() {
    let mut flown = small();
    to_leg(&mut flown, 2, STRAIGHT, off(0.0, 1.0));
    let active = flown.active().unwrap();
    assert_eq!(active.direct(), Some(STRAIGHT));
    assert_eq!(active.from(), off(0.0, 1.0).at);
    assert_eq!(active.leg().leg().path(), &Path::Direct);
    let long = LatLon::new(0.0, 1.0).distance_nm(LatLon::new(2.0, 0.0));
    close(active.figures().nm.unwrap(), long);
    let progress: Vec<_> = (0..4).map(|place| flown.progress(place)).collect();
    let [behind, active, next] = [Progress::Behind, Progress::Active, Progress::Next].map(Some);
    assert_eq!(progress, [behind, behind, active, next]);
    close(
        flown.remaining(off(0.0, 1.0)).unwrap().nm,
        long + 2.0 * degree_nm(),
    );
    // Asked for again, it begins again from the present place.
    to_leg(&mut flown, 2, STRAIGHT, off(1.0, 0.5));
    assert_eq!(flown.active().unwrap().from(), off(1.0, 0.5).at);
}

#[test]
fn direct_to_a_point_outside_the_plan_the_plan_does_not_go_on() {
    let mut flown = small();
    activate(&mut flown, 1, NOWHERE);
    let here = off(1.5, 0.0);
    to_point(&mut flown, aside(), here);
    assert_eq!(flown.active().unwrap().leg().point(), Some(&aside()));
    assert_eq!((flown.active_place(), flown.next_place()), (None, None));
    assert_eq!(
        (flown.progress(1), flown.distance_to(1, here)),
        (None, None)
    );
    let way = flown.remaining(here).unwrap();
    assert!(way.is_whole);
    close(way.nm, here.at.unwrap().distance_nm(aside().at));
    // Changes of the plan do not touch it.
    let active = flown.active().cloned();
    flown
        .change(here, |plan, _| {
            plan.clear();
            Ok(())
        })
        .unwrap();
    assert_eq!(flown.active().cloned(), active);
}

#[test]
fn a_point_of_the_plan_is_found_in_it() {
    let mut flown = small();
    let again = fix("ONE", 1.0);
    flown
        .change(NOWHERE, |plan, numbers| plan.add(again, numbers))
        .unwrap();
    to_point(&mut flown, fix("ONE", 1.0), at(0.5));
    assert_eq!(flown.active_place(), Some(1), "nothing is flown: the first");
    activate(&mut flown, 2, NOWHERE);
    to_point(&mut flown, fix("ONE", 1.0), at(0.5));
    assert_eq!(flown.active_place(), Some(3), "the one ahead");
    activate(&mut flown, 4, NOWHERE);
    to_point(&mut flown, fix("ONE", 1.0), at(0.5));
    assert_eq!(flown.active_place(), Some(1), "none is ahead: the first");
}

#[test]
fn the_crew_can_choose_a_course_and_an_altitude() {
    let mut flown = small();
    let chosen = Direct {
        course_deg: Some(40.0),
        altitude: CrewAltitude::Own(AltitudeLimit::At(3_000.0)),
        ..Direct::STRAIGHT
    };
    to_leg(&mut flown, 2, chosen, off(0.0, 1.0));
    let look = |flown: &Small| {
        let active = flown.active().unwrap();
        assert_eq!(active.figures().course_deg, Some(40.0));
        assert_eq!(active.from(), None);
        assert_eq!(active.leg().altitude(), Some(AltitudeLimit::At(3_000.0)));
        assert_eq!(
            flown.plan().legs()[flown.active_place().unwrap()].altitude(),
            None
        );
    };
    look(&flown);
    // Both stay when the plan changes elsewhere.
    let first = id(&flown, 1);
    let outcome = carry_out(&mut flown, &PlanCommand::Remove(first), &at(0.0)).unwrap();
    assert!(outcome.plan_changed && !outcome.active_changed);
    assert_eq!(flown.active_place(), Some(1));
    look(&flown);
}

#[test]
fn a_hold_is_flown_after_the_way_to_its_fix() {
    let mut flown = small();
    let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
    let legs = approach_legs();
    flown
        .change(NOWHERE, |plan, numbers| plan.load(approach, &legs, numbers))
        .unwrap();
    to_leg(&mut flown, 7, STRAIGHT, at(4.0));
    assert_eq!(
        (flown.active_place(), flown.next_place()),
        (Some(7), Some(7))
    );
    assert_eq!(flown.progress(7), Some(Progress::Active));
    close(flown.remaining(at(4.0)).unwrap().nm, 0.3 * degree_nm());
}

#[test]
fn what_cannot_be_flown_direct_to_is_refused() {
    let mut flown = small();
    let given = Given {
        course_deg: Some(30.0),
        altitude_ft: Some(800.0),
        ..Given::default()
    };
    let climb = ProcedureLeg {
        leg: Leg::coded(Code::Va, &given).unwrap(),
        point: None,
    };
    let departure = procedure(ProcedureKind::Departure, "AAAA", "OUT1");
    let load = |flown: &mut Small| {
        let legs = [climb.clone()];
        flown.change(NOWHERE, |plan, numbers| {
            plan.load(departure, &legs, numbers)
        })
    };
    load(&mut flown).unwrap();
    let [climb, one] = [id(&flown, 1), id(&flown, 2)];
    let gone = Numbers::of(UnitNumber::new(7).unwrap()).next().unwrap();
    for (leg, here, why) in [
        (climb, at(0.0), PlanRefusal::NoPoint),
        (gone, at(0.0), PlanRefusal::NoSuchLeg),
        (one, NOWHERE, PlanRefusal::NoPosition),
    ] {
        let direct = STRAIGHT;
        refused(
            &mut flown,
            &PlanCommand::DirectTo { leg, direct },
            here,
            why,
        );
    }
    for (ident, lat_deg, here, why) in [
        ("BAD", 91.0, at(0.0), PlanRefusal::NotSound),
        ("NEW", 5.0, NOWHERE, PlanRefusal::NoPosition),
        ("ONE", 1.0, NOWHERE, PlanRefusal::NoPosition),
    ] {
        let (point, direct) = (fix(ident, lat_deg), STRAIGHT);
        let command = PlanCommand::DirectToPoint { point, direct };
        refused(&mut flown, &command, here, why);
    }
    refused(
        &mut flown,
        &PlanCommand::CancelDirect,
        at(0.0),
        PlanRefusal::NoDirect,
    );
    activate(&mut flown, 2, NOWHERE);
    refused(
        &mut flown,
        &PlanCommand::CancelDirect,
        at(0.0),
        PlanRefusal::NoDirect,
    );
}

#[test]
fn cancelled_the_closest_leg_of_the_plan_is_flown() {
    let mut flown = small();
    for (here, place) in [(0.4, 1), (1.6, 2), (3.0, 3), (-1.0, 1), (9.0, 3)] {
        to_point(&mut flown, aside(), off(here, 0.3));
        let outcome = carry_out(&mut flown, &PlanCommand::CancelDirect, &off(here, 0.3));
        assert!(outcome.unwrap().active_changed);
        assert_eq!(flown.active_place(), Some(place), "{here}");
        assert_eq!(flown.active().unwrap().direct(), None);
    }
}

#[test]
fn cancelled_the_missed_approach_counts_only_when_it_was_flown_to() {
    let mut flown = small();
    let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
    let legs = approach_legs();
    flown
        .change(NOWHERE, |plan, numbers| plan.load(approach, &legs, numbers))
        .unwrap();
    let here = at(4.2);
    for (goal, place) in [(1, 5), (6, 6)] {
        to_leg(&mut flown, goal, STRAIGHT, here);
        let outcome = carry_out(&mut flown, &PlanCommand::CancelDirect, &here);
        assert!(outcome.unwrap().active_changed);
        assert_eq!(flown.active_place(), Some(place));
    }
}

#[test]
fn cancelled_without_a_position_the_plan_goes_on_where_it_was() {
    let mut flown = small();
    to_leg(&mut flown, 2, STRAIGHT, at(0.0));
    assert!(
        carry_out(&mut flown, &PlanCommand::CancelDirect, &NOWHERE)
            .unwrap()
            .active_changed
    );
    assert_eq!(flown.active_place(), Some(2));
    to_point(&mut flown, aside(), at(0.0));
    assert!(
        carry_out(&mut flown, &PlanCommand::CancelDirect, &NOWHERE)
            .unwrap()
            .active_changed
    );
    assert_eq!(flown.active_place(), Some(1), "the first that can be flown");
    // Without a plan nothing is flown any more.
    let mut flown = Small::new(RULES, UnitNumber::ONLY);
    to_point(&mut flown, aside(), at(0.0));
    assert!(
        carry_out(&mut flown, &PlanCommand::CancelDirect, &at(0.0))
            .unwrap()
            .active_changed
    );
    assert!(flown.active().is_none());
}

#[test]
fn a_course_or_an_altitude_that_is_no_number_is_refused() {
    let mut flown = small();
    let no_course = Direct {
        course_deg: Some(f64::NAN),
        ..Direct::STRAIGHT
    };
    let altitudes = [
        CrewAltitude::Own(AltitudeLimit::Between(1_000.0, f64::INFINITY)),
        CrewAltitude::Level(1_000),
    ];
    let no_height = altitudes.map(|altitude| Direct {
        altitude,
        ..Direct::STRAIGHT
    });
    let no_place = [f64::NAN, f64::INFINITY, -1.0].map(|before_nm| Direct {
        before_nm,
        ..Direct::STRAIGHT
    });
    let all = no_height.into_iter().chain(no_place).chain([no_course]);
    for direct in all {
        let leg = id(&flown, 2);
        let command = PlanCommand::DirectTo { leg, direct };
        refused(&mut flown, &command, at(0.0), PlanRefusal::NotSound);
        let point = aside();
        let command = PlanCommand::DirectToPoint { point, direct };
        refused(&mut flown, &command, at(0.0), PlanRefusal::NotSound);
    }
}

#[test]
fn a_leg_is_only_as_long_as_it_is_when_the_closest_is_sought() {
    let mut flown = small();
    let east = point("EAST", PointKind::Fix, 1.0, 1.0);
    let before = Some(id(&flown, 2));
    flown
        .change(NOWHERE, |plan, numbers| plan.insert(east, before, numbers))
        .unwrap();
    // The line from ONE to the east passes closer, but only behind its beginning.
    let here = off(0.5, -0.6);
    to_point(&mut flown, aside(), here);
    let outcome = carry_out(&mut flown, &PlanCommand::CancelDirect, &here);
    assert!(outcome.unwrap().active_changed);
    assert_eq!(flown.active_place(), Some(1));
}

/// A row of points without ends.
fn row(points: &[(&str, f64)]) -> Small {
    let mut flown = Small::new(
        PlanRules {
            procedure_airport: crate::ProcedureAirport::ItsOwn,
            ..RULES
        },
        UnitNumber::ONLY,
    );
    for (ident, lat_deg) in points {
        flown
            .change(NOWHERE, |plan, numbers| {
                plan.add(fix(ident, *lat_deg), numbers)
            })
            .unwrap();
    }
    flown
}

#[test]
fn cancelled_in_a_row_of_one_point_nothing_is_flown() {
    for here in [at(0.0), NOWHERE] {
        for is_in_plan in [true, false] {
            let mut flown = row(&[("ONE", 1.0)]);
            if is_in_plan {
                to_leg(&mut flown, 0, STRAIGHT, at(0.0));
            } else {
                to_point(&mut flown, aside(), at(0.0));
            }
            let outcome = carry_out(&mut flown, &PlanCommand::CancelDirect, &here);
            assert!(outcome.unwrap().active_changed);
            assert!(flown.active().is_none());
        }
    }
    // With a second point there is a leg to come back to.
    let mut flown = row(&[("ONE", 1.0), ("TWO", 2.0)]);
    to_point(&mut flown, aside(), at(0.0));
    let outcome = carry_out(&mut flown, &PlanCommand::CancelDirect, &at(0.0));
    assert!(outcome.unwrap().active_changed);
    assert_eq!(flown.active_place(), Some(1));
}

#[test]
fn cancelled_with_a_destination_alone_that_is_flown_to() {
    let mut flown = Small::new(RULES, UnitNumber::ONLY);
    flown
        .change(NOWHERE, |plan, numbers| {
            plan.set_destination(Some(airport("BBBB", 4.0)), numbers)
        })
        .unwrap();
    to_point(&mut flown, aside(), at(0.0));
    let outcome = carry_out(&mut flown, &PlanCommand::CancelDirect, &at(0.0));
    assert!(outcome.unwrap().active_changed);
    assert_eq!(flown.active_place(), Some(0));
}
