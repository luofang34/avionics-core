// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use std::vec::Vec;

use avionics_base::command::{can, carry_out};
use avionics_base::earth::LatLon;
use avionics_base::legs::{Code, Given, Leg, Path};
use avionics_base::navdata::{ProcedureKind, ProcedureLeg};

use crate::plan::tests::{RULES, airport, approach_legs, fix, leg, procedure};
use crate::{
    Here, LegId, Navigation, Numbers, PlanCommand, PlanRefusal, PlanRules, Progress, UnitNumber,
};

mod altitudes;
mod direct;
mod edits;
mod hold;
mod locked;
mod replaced;
pub(crate) mod underway;
mod whole;

pub(crate) type Small = Navigation<12>;

pub(crate) const NOWHERE: Here = Here { at: None };

pub(crate) fn at(lat_deg: f64) -> Here {
    Here {
        at: Some(LatLon::new(lat_deg, 0.0)),
    }
}

/// From AAAA at the equator over ONE and TWO to BBBB four degrees north of it.
pub(crate) fn small() -> Small {
    small_by(RULES)
}

fn small_by(rules: PlanRules) -> Small {
    let mut flown = Small::new(rules, UnitNumber::ONLY);
    let filled = flown.change(NOWHERE, |plan, numbers| {
        plan.set_origin(Some(airport("AAAA", 0.0)), numbers)?;
        plan.set_destination(Some(airport("BBBB", 4.0)), numbers)?;
        plan.add(fix("ONE", 1.0), numbers)?;
        plan.add(fix("TWO", 2.0), numbers)
    });
    filled.unwrap();
    flown
}

pub(crate) fn id(flown: &Small, place: usize) -> LegId {
    flown.plan().legs()[place].id()
}

pub(crate) fn activate(flown: &mut Small, place: usize, here: Here) {
    let command = PlanCommand::Activate(id(flown, place));
    let outcome = carry_out(flown, &command, &here).unwrap();
    assert!(!outcome.plan_changed);
    assert_eq!(flown.active_place(), Some(place));
}

pub(crate) fn close(one: f64, other: f64) {
    assert!((one - other).abs() < 0.01, "{one} is not {other}");
}

pub(crate) fn degree_nm() -> f64 {
    LatLon::new(0.0, 0.0).distance_nm(LatLon::new(1.0, 0.0))
}

#[test]
fn a_plan_that_is_not_flown_has_no_active_leg() {
    let flown = small();
    assert!(flown.active().is_none() && flown.active_place().is_none());
    assert_eq!(flown.progress(1), None);
    assert_eq!(flown.to_active(at(0.0)), None);
    assert_eq!(flown.remaining(at(0.0)), None);
}

#[test]
fn any_leg_but_the_first_can_be_made_active() {
    let mut flown = small();
    for place in [1, 3, 2] {
        activate(&mut flown, place, NOWHERE);
        let before = flown.plan().legs()[place - 1].known_end();
        assert_eq!(flown.active().unwrap().from(), before);
    }
    let progress: Vec<_> = (0..5).map(|place| flown.progress(place)).collect();
    let [behind, active, next] = [Progress::Behind, Progress::Active, Progress::Next].map(Some);
    assert_eq!(progress, [behind, behind, active, next, None]);
    activate(&mut flown, 1, NOWHERE);
    assert_eq!(flown.progress(3), Some(Progress::Ahead));
}

#[test]
fn what_cannot_be_activated_changes_nothing() {
    let mut flown = small();
    activate(&mut flown, 2, NOWHERE);
    let before = flown.clone();
    let gone = Numbers::of(UnitNumber::new(7).unwrap()).next().unwrap();
    for (id, why) in [
        (id(&flown, 0), PlanRefusal::BeginsThere),
        (gone, PlanRefusal::NoSuchLeg),
    ] {
        let command = PlanCommand::Activate(id);
        assert_eq!(can(&flown, &command, &NOWHERE), Err(why));
        assert_eq!(carry_out(&mut flown, &command, &NOWHERE), Err(why));
        assert!(flown == before);
    }
}

#[test]
fn distances_count_from_the_present_place() {
    let mut flown = small();
    activate(&mut flown, 2, NOWHERE);
    let here = at(1.5);
    let to_active = flown.to_active(here).unwrap();
    close(to_active.nm.unwrap(), 0.5 * degree_nm());
    close(to_active.course_deg.unwrap(), 0.0);
    assert_eq!(flown.distance_to(1, here), None, "it is behind");
    assert_eq!(flown.distance_to(4, here), None, "there is no such leg");
    close(flown.distance_to(2, here).unwrap().nm, 0.5 * degree_nm());
    let left = flown.remaining(here).unwrap();
    assert!(left.is_whole);
    close(left.nm, 2.5 * degree_nm());
    // Without a position only what comes behind the active leg is known.
    let left = flown.remaining(NOWHERE).unwrap();
    assert!(!left.is_whole && flown.to_active(NOWHERE).unwrap().is_gap);
    close(left.nm, 2.0 * degree_nm());
}

#[test]
fn the_way_left_ends_at_the_landing_until_that_is_missed() {
    let mut flown = small();
    let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
    let loaded = flown.change(NOWHERE, |plan, numbers| {
        plan.load(approach, &approach_legs(), numbers)
    });
    loaded.unwrap();
    activate(&mut flown, 5, NOWHERE);
    close(flown.remaining(at(3.9)).unwrap().nm, 0.1 * degree_nm());
    activate(&mut flown, 6, NOWHERE);
    close(flown.remaining(at(4.1)).unwrap().nm, 0.2 * degree_nm());
    // The hold at the same fix follows, though it ends where this leg does.
    assert_eq!(flown.next_place(), Some(7));
    activate(&mut flown, 7, NOWHERE);
    assert_eq!(flown.next_place(), None);
}

#[test]
fn a_leg_that_ends_where_the_active_one_does_is_passed_over() {
    let mut flown = small();
    let departure = procedure(ProcedureKind::Departure, "AAAA", "OUT1");
    let legs = [leg("OUTA", 0.5), leg("ONE", 1.0)];
    flown
        .change(NOWHERE, |plan, numbers| {
            plan.load(departure, &legs, numbers)
        })
        .unwrap();
    activate(&mut flown, 2, NOWHERE);
    assert_eq!(flown.next_place(), Some(4));
}

#[test]
fn the_active_leg_is_found_again_by_its_number() {
    let mut flown = small();
    activate(&mut flown, 2, NOWHERE);
    let active = flown.active().cloned();
    let departure = procedure(ProcedureKind::Departure, "AAAA", "OUT1");
    let legs = [leg("OUTA", 0.2), leg("OUTB", 0.5)];
    flown
        .change(NOWHERE, |plan, numbers| {
            plan.load(departure, &legs, numbers)
        })
        .unwrap();
    assert_eq!(flown.active_place(), Some(4));
    assert_eq!(flown.active().cloned(), active);
    flown
        .change(NOWHERE, |plan, _| {
            plan.clear();
            Ok(())
        })
        .unwrap();
    assert!(flown.active().is_none());
}

#[test]
fn a_refused_change_still_leaves_the_active_leg_right() {
    let mut flown = small();
    activate(&mut flown, 2, NOWHERE);
    let refused = flown.change(NOWHERE, |plan, numbers| {
        plan.clear();
        plan.add(fix("BAD", f64::NAN), numbers)
    });
    assert_eq!(refused, Err(PlanRefusal::NotSound));
    assert!(flown.active().is_none());
}

#[test]
fn a_leg_behind_a_gap_begins_where_the_aircraft_is() {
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
    let legs = [climb, leg("OUTA", 0.5)];
    flown
        .change(NOWHERE, |plan, numbers| {
            plan.load(departure, &legs, numbers)
        })
        .unwrap();
    activate(&mut flown, 2, at(0.1));
    assert_eq!(flown.active().unwrap().from(), at(0.1).at);
    activate(&mut flown, 1, at(0.1));
    assert_eq!(flown.active().unwrap().from(), None);
    assert!(flown.to_active(at(0.1)).unwrap().is_gap);
    assert!(!flown.remaining(at(0.1)).unwrap().is_whole);
}

#[test]
fn a_procedure_that_begins_at_a_fix_is_flown_to_it() {
    let mut flown = small();
    let begins = ProcedureLeg {
        leg: Leg::start(*leg("IAFIX", 3.0).leg.fix().unwrap()),
        point: None,
    };
    let arrival = procedure(ProcedureKind::Arrival, "BBBB", "IN1");
    flown
        .change(NOWHERE, |plan, numbers| {
            plan.load(arrival, &[begins], numbers)
        })
        .unwrap();
    activate(&mut flown, 3, NOWHERE);
    let active = flown.active().unwrap();
    assert_eq!(active.leg().leg().path(), &Path::Track);
    assert_eq!(active.from(), Some(LatLon::new(2.0, 0.0)));
}

#[test]
fn what_takes_the_place_of_the_active_leg_is_flown() {
    let mut flown = small();
    let approach = |key| procedure(ProcedureKind::Approach, "BBBB", key);
    let legs = approach_legs();
    let load = |flown: &mut Small, key, legs: &[ProcedureLeg]| {
        let here = at(3.6);
        let loaded = flown.change(here, |plan, numbers| {
            plan.load(approach(key), legs, numbers)
        });
        loaded.unwrap();
    };
    // The leg to the destination gives way to the approach.
    activate(&mut flown, 3, NOWHERE);
    load(&mut flown, "R36", &legs);
    assert_eq!(flown.active_place(), Some(3));
    let active = flown.active().unwrap();
    assert_eq!(&*active.leg().point().unwrap().ident, "IAFIX");
    assert_eq!(active.from(), Some(LatLon::new(2.0, 0.0)));
    // Another approach without that point is begun at its first fix.
    activate(&mut flown, 6, NOWHERE);
    load(&mut flown, "R18", &legs[..2]);
    assert_eq!(flown.active_place(), Some(3));
}

#[test]
fn the_active_leg_has_its_own_course_and_length() {
    let mut flown = small();
    activate(&mut flown, 2, NOWHERE);
    let figures = flown.active().unwrap().figures();
    close(figures.course_deg.unwrap(), 0.0);
    close(figures.nm.unwrap(), degree_nm());
    // A point that is put before it changes the plan's figures of it, and not its line.
    let east = crate::plan::tests::point("EAST", avionics_base::navdata::PointKind::Fix, 1.0, 1.0);
    let before = Some(id(&flown, 2));
    flown
        .change(NOWHERE, |plan, numbers| plan.insert(east, before, numbers))
        .unwrap();
    assert_eq!(flown.active_place(), Some(3));
    let in_plan = flown.plan().figures().nth(3).unwrap();
    let course = LatLon::new(1.0, 1.0).course_deg(LatLon::new(2.0, 0.0));
    close(in_plan.course_deg.unwrap(), course);
    assert_eq!(flown.active().unwrap().figures(), figures);
}
