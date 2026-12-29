// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The active leg is taken out, alone or with its procedure.

use avionics_base::navdata::PointKind;

use super::*;
use crate::{ActiveRemoved, Direct, Part};

const DIRECT: PlanRules = PlanRules {
    active_removed: ActiveRemoved::DirectToIt,
    ..RULES
};

fn ident(flown: &Small) -> &str {
    let point = flown.active().and_then(|active| active.leg().point());
    point.map_or("", |point| &point.ident)
}

fn next_ident(flown: &Small) -> &str {
    let next = flown
        .next_place()
        .and_then(|next| flown.plan().legs().get(next));
    next.and_then(|leg| leg.point())
        .map_or("", |point| &point.ident)
}

/// Loads a departure over `names`.
fn load(flown: &mut Small, names: &[&str], here: Here) {
    let departure = procedure(ProcedureKind::Departure, "AAAA", "OUT");
    let legs: Vec<_> = names
        .iter()
        .zip(1_u8..)
        .map(|(name, at)| leg(name, 0.1 * f64::from(at)))
        .collect();
    flown
        .change(here, |plan, numbers| plan.load(departure, &legs, numbers))
        .unwrap();
}

fn with_departure(rules: PlanRules, names: &[&str], active: usize) -> Small {
    let mut flown = small_by(rules);
    load(&mut flown, names, NOWHERE);
    activate(&mut flown, active, NOWHERE);
    flown
}

/// The active leg leads direct to `to` from `here`, outside the plan, which does not
/// go on.
fn is_direct(flown: &Small, to: &str, here: Here) {
    assert_eq!((ident(flown), next_ident(flown)), (to, ""));
    assert_eq!(flown.active_place(), None);
    let active = flown.active().unwrap();
    assert_eq!(
        (active.from(), active.direct()),
        (here.at, Some(Direct::default()))
    );
}

#[test]
fn a_longer_procedure_with_the_same_fix_goes_on_to_it() {
    for rules in [RULES, DIRECT] {
        let mut flown = with_departure(rules, &["OUTA", "OUTB"], 2);
        let from = flown.active().unwrap().from();
        load(&mut flown, &["NEWA", "OUTB", "NEWC", "NEWD"], at(0.15));
        assert_eq!((ident(&flown), flown.active_place()), ("OUTB", Some(2)));
        assert_eq!(flown.active().unwrap().from(), from, "its line stays");
    }
}

#[test]
fn a_longer_procedure_without_it_follows_the_rule() {
    let names = ["NEWA", "NEWB", "NEWC", "NEWD"];
    let mut flown = with_departure(RULES, &["OUTA", "OUTB"], 2);
    load(&mut flown, &names, at(0.15));
    assert_eq!((ident(&flown), flown.active_place()), ("NEWA", Some(1)));
    let mut flown = with_departure(DIRECT, &["OUTA", "OUTB"], 2);
    load(&mut flown, &names, at(0.15));
    is_direct(&flown, "OUTB", at(0.15));
    close(flown.active().unwrap().figures().course_deg.unwrap(), 0.0);
}

#[test]
fn a_shorter_procedure_follows_the_rule_and_not_the_place() {
    let old = ["OUTA", "OUTB", "OUTC"];
    let mut flown = with_departure(RULES, &old, 3);
    load(&mut flown, &["NEWA"], at(0.15));
    assert_eq!(ident(&flown), "NEWA");
    let mut flown = with_departure(DIRECT, &old, 3);
    load(&mut flown, &["NEWA"], at(0.15));
    is_direct(&flown, "OUTC", at(0.15));
}

#[test]
fn a_plan_that_is_shorter_than_the_old_place_is_flown_on() {
    for rules in [RULES, DIRECT] {
        let mut flown = small_by(rules);
        let approach = |key| procedure(ProcedureKind::Approach, "BBBB", key);
        let legs = approach_legs();
        flown
            .change(NOWHERE, |plan, numbers| {
                plan.load(approach("R36"), &legs, numbers)
            })
            .unwrap();
        activate(&mut flown, 6, NOWHERE);
        let other = [leg("NEWA", 3.8)];
        flown
            .change(at(4.1), |plan, numbers| {
                plan.load(approach("R18"), &other, numbers)
            })
            .unwrap();
        assert_eq!(flown.plan().legs().len(), 4);
        if rules == RULES {
            assert_eq!((ident(&flown), flown.active_place()), ("NEWA", Some(3)));
        } else {
            is_direct(&flown, "HOLDS", at(4.1));
        }
    }
}

#[test]
fn a_procedure_that_goes_leaves_the_flight_to_the_rule() {
    let remove = PlanCommand::RemovePart(Part::Departure);
    let mut flown = with_departure(RULES, &["OUTA", "OUTB"], 1);
    let outcome = carry_out(&mut flown, &remove, &at(0.05)).unwrap();
    assert!(outcome.plan_changed && outcome.active_changed);
    assert_eq!(ident(&flown), "ONE");
    let mut flown = with_departure(DIRECT, &["OUTA", "OUTB"], 1);
    let outcome = carry_out(&mut flown, &remove, &at(0.05)).unwrap();
    assert!(outcome.plan_changed && outcome.active_changed);
    is_direct(&flown, "OUTA", at(0.05));
}

#[test]
fn a_removed_waypoint_is_flown_to_or_left_out() {
    let mut flown = small();
    activate(&mut flown, 1, NOWHERE);
    let command = PlanCommand::Remove(id(&flown, 1));
    assert!(
        carry_out(&mut flown, &command, &at(0.5))
            .unwrap()
            .active_changed
    );
    assert_eq!((ident(&flown), flown.active_place()), ("TWO", Some(1)));
    let mut flown = small_by(DIRECT);
    activate(&mut flown, 1, NOWHERE);
    let command = PlanCommand::Remove(id(&flown, 1));
    assert!(
        carry_out(&mut flown, &command, &at(0.5))
            .unwrap()
            .active_changed
    );
    is_direct(&flown, "ONE", at(0.5));
    let way = flown.remaining(at(0.5)).unwrap();
    assert!(way.is_whole);
    close(way.nm, 0.5 * degree_nm());
    assert!((0..3).all(|place| flown.progress(place).is_none()));
    // Whatever else goes, the point stays the one that is flown to.
    let command = PlanCommand::RemovePart(Part::Enroute);
    let outcome = carry_out(&mut flown, &command, &at(0.6)).unwrap();
    assert!(outcome.plan_changed && !outcome.active_changed);
    is_direct(&flown, "ONE", at(0.5));
    // The crew goes back to the plan.
    let outcome = carry_out(&mut flown, &PlanCommand::CancelDirect, &at(0.6)).unwrap();
    assert!(outcome.active_changed);
    assert_eq!((ident(&flown), flown.active_place()), ("BBBB", Some(1)));
}

#[test]
fn a_point_that_stands_twice_does_not_lead_back() {
    let mut flown = small();
    flown
        .change(NOWHERE, |plan, numbers| plan.add(fix("ONE", 1.0), numbers))
        .unwrap();
    activate(&mut flown, 3, NOWHERE);
    let command = PlanCommand::Remove(id(&flown, 3));
    assert!(
        carry_out(&mut flown, &command, &at(1.5))
            .unwrap()
            .active_changed
    );
    assert_eq!(ident(&flown), "BBBB");
}

#[test]
fn a_direct_course_goes_on_when_its_point_is_removed() {
    let mut flown = small_by(DIRECT);
    let direct = Direct {
        course_deg: Some(20.0),
        ..Direct::STRAIGHT
    };
    let leg = id(&flown, 2);
    assert!(
        carry_out(&mut flown, &PlanCommand::DirectTo { leg, direct }, &at(0.5))
            .unwrap()
            .active_changed
    );
    let was = flown.active().unwrap().clone();
    let command = PlanCommand::Remove(id(&flown, 2));
    assert!(
        carry_out(&mut flown, &command, &at(1.0))
            .unwrap()
            .plan_changed
    );
    let is = flown.active().unwrap();
    assert_eq!(
        (is.leg(), is.from(), is.direct()),
        (was.leg(), was.from(), Some(direct))
    );
    assert_eq!(next_ident(&flown), "");
}

#[test]
fn the_last_leg_can_go_too() {
    let mut flown = small_by(DIRECT);
    activate(&mut flown, 3, NOWHERE);
    let command = PlanCommand::RemovePart(Part::Destination);
    assert!(
        carry_out(&mut flown, &command, &at(3.0))
            .unwrap()
            .active_changed
    );
    is_direct(&flown, "BBBB", at(3.0));
    close(flown.remaining(at(3.0)).unwrap().nm, degree_nm());
    let mut flown = small();
    activate(&mut flown, 3, NOWHERE);
    assert!(
        carry_out(&mut flown, &command, &at(3.0))
            .unwrap()
            .active_changed
    );
    assert!(flown.active().is_none(), "nothing comes after it");
}

#[test]
fn a_leg_without_a_point_is_never_flown_direct_to() {
    let mut flown = small_by(DIRECT);
    let given = Given {
        course_deg: Some(30.0),
        altitude_ft: Some(800.0),
        ..Given::default()
    };
    let climb = ProcedureLeg {
        leg: Leg::coded(Code::Va, &given).unwrap(),
        point: None,
    };
    let departure = procedure(ProcedureKind::Departure, "AAAA", "OUT");
    flown
        .change(NOWHERE, |plan, numbers| {
            plan.load(departure, &[climb], numbers)
        })
        .unwrap();
    activate(&mut flown, 1, NOWHERE);
    let command = PlanCommand::RemovePart(Part::Departure);
    assert!(
        carry_out(&mut flown, &command, &at(0.1))
            .unwrap()
            .active_changed
    );
    assert_eq!((ident(&flown), flown.active_place()), ("ONE", Some(1)));
}

#[test]
fn a_new_airport_at_the_end_follows_the_rule() {
    let end = || {
        crate::PlanEnd::at(crate::plan::tests::point(
            "CCCC",
            PointKind::Airport,
            3.0,
            1.0,
        ))
    };
    for rules in [RULES, DIRECT] {
        let mut flown = small_by(rules);
        activate(&mut flown, 3, NOWHERE);
        flown
            .change(at(2.5), |plan, numbers| {
                plan.set_destination(Some(end()), numbers)
            })
            .unwrap();
        if rules == RULES {
            assert_eq!(ident(&flown), "CCCC");
        } else {
            is_direct(&flown, "BBBB", at(2.5));
        }
    }
}

#[test]
fn a_departure_that_goes_does_not_lead_back_to_the_points_before_it() {
    for rules in [RULES, DIRECT] {
        let mut flown = with_departure(rules, &["OUTA", "OUTB"], 1);
        let early = PlanCommand::Insert {
            point: fix("EARLY", 0.05),
            before: Some(id(&flown, 1)),
        };
        assert!(
            carry_out(&mut flown, &early, &at(0.1))
                .unwrap()
                .plan_changed
        );
        assert_eq!(ident(&flown), "OUTA");
        let remove = PlanCommand::RemovePart(Part::Departure);
        assert!(
            carry_out(&mut flown, &remove, &at(0.1))
                .unwrap()
                .active_changed
        );
        if rules == RULES {
            assert_eq!(ident(&flown), "ONE");
        } else {
            is_direct(&flown, "OUTA", at(0.1));
        }
    }
}

#[test]
fn an_approach_that_goes_leads_to_the_destination_that_comes_back() {
    let mut flown = small();
    let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
    let legs = approach_legs();
    flown
        .change(NOWHERE, |plan, numbers| plan.load(approach, &legs, numbers))
        .unwrap();
    activate(&mut flown, 4, NOWHERE);
    let remove = PlanCommand::RemovePart(Part::Approach);
    assert!(
        carry_out(&mut flown, &remove, &at(3.8))
            .unwrap()
            .active_changed
    );
    assert_eq!((ident(&flown), flown.active_place()), ("BBBB", Some(3)));
}

#[test]
fn the_point_stays_the_goal_when_the_whole_plan_goes() {
    let clear = |flown: &mut Small| {
        activate(flown, 1, NOWHERE);
        let done = flown.change(at(0.5), |plan, _| {
            plan.clear();
            Ok(())
        });
        done.unwrap();
        assert!(flown.plan().legs().is_empty());
    };
    let mut flown = small_by(DIRECT);
    clear(&mut flown);
    is_direct(&flown, "ONE", at(0.5));
    close(flown.remaining(at(0.5)).unwrap().nm, 0.5 * degree_nm());
    let mut flown = small();
    clear(&mut flown);
    assert!(flown.active().is_none());
}
