// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The turn that comes next, and the missed approach.

use avionics_base::legs::{Code, Given, Leg, Side, turn_bank_deg};

use super::reach::REACH;
use super::*;
use crate::{FlightPhase, MissedApproach};

/// `nm` south of a latitude.
pub(super) fn before(lat_deg: f64, nm: f64) -> LatLon {
    LatLon::new(lat_deg, 0.0).moved(180.0, nm)
}

/// With the approach to BBBB: IAFIX, FAFIX, RW36, HOLDS and the hold there.
pub(super) fn with_approach(rules: PlanRules) -> Small {
    let mut plan = small_by(rules);
    let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
    plan.load(NOWHERE, approach, None, &approach_legs())
        .unwrap();
    plan
}

/// From AAAA to the north, and at ONE to the east.
fn corner() -> Flight {
    let mut plan = Small::new(RULES, UnitNumber::ONLY);
    let filled = plan.change(NOWHERE, |plan, numbers| {
        plan.set_origin(Some(airport("AAAA", 0.0)), numbers)?;
        plan.add(fix("ONE", 0.5), numbers)?;
        plan.add(point("EAST", PointKind::Fix, 0.5, 0.5), numbers)
    });
    filled.unwrap();
    activate(&mut plan, 1, NOWHERE);
    Flight::new(plan, 0.2, 0.0, 0.0)
}

#[test]
fn the_turn_ahead_is_told_with_the_bank_it_takes() {
    let mut flight = corner();
    let moving = flight.moving();
    assert_eq!(
        flight.plan.turn_ahead(&moving),
        None,
        "nothing is flown yet"
    );
    flight.look();
    let turn = flight.plan.turn_ahead(&moving).unwrap();
    assert_eq!(turn.side, Side::Right);
    close(turn.by_deg / 45.0, 1.0);
    close(turn.change_deg / 90.0, 1.0);
    close(turn.bank_deg, turn_bank_deg(120.0, PACE.planned_nm()));
    // The corner is cut by one radius before the fix, as it turns by a right angle.
    let to_fix = flight.at.distance_nm(LatLon::new(0.5, 0.0));
    close(turn.to_go_nm, to_fix - PACE.planned_nm());
    // Faster, and with a wind, the same turn takes more bank.
    let mut faster = moving;
    faster.pace.airspeed_kt = 150.0;
    faster.pace.wind.kt = 20.0;
    let steeper = flight.plan.turn_ahead(&faster).unwrap();
    close(steeper.bank_deg, turn_bank_deg(170.0, PACE.planned_nm()));
    // It comes nearer, and once it is flown it is not ahead any more.
    assert!(flight.fly(5.0).is_empty());
    let nearer = flight.plan.turn_ahead(&flight.moving()).unwrap();
    assert!((nearer.to_go_nm - (turn.to_go_nm - 5.0)).abs() < 0.05);
    assert!(flight.fly(nearer.to_go_nm + 0.1).is_empty());
    assert_eq!(flight.plan.turn_ahead(&flight.moving()), None);
    // The last leg leads into no turn.
    assert_eq!(flight.fly(2.0), names(["EAST"]));
    flight.fly(2.0);
    assert_eq!(flight.plan.turn_ahead(&flight.moving()), None);
}

#[test]
fn a_turn_behind_a_point_that_is_flown_over_is_ahead_too() {
    let mut flight = over_and(away());
    let turn = flight.plan.turn_ahead(&flight.moving()).unwrap();
    assert_eq!(turn.side, Side::Right);
    // It swings beyond the line and comes back to it. The course changes by the right angle.
    assert!(turn.by_deg > 95.0);
    close(turn.change_deg / 90.0, 1.0);
    let to_fix = flight.at.distance_nm(LatLon::new(0.5, 0.0));
    close(turn.to_go_nm, to_fix);
    flight.command(&PlanCommand::Stop);
    assert_eq!(flight.plan.turn_ahead(&flight.moving()), None);
}

#[test]
fn the_change_behind_a_point_flown_over_goes_the_way_the_leg_says() {
    let mut left = away();
    left.leg.turn = Some(Side::Left);
    let flight = over_and(left);
    let turn = flight.plan.turn_ahead(&flight.moving()).unwrap();
    assert_eq!(turn.side, Side::Left);
    close(turn.change_deg / 270.0, 1.0);
    // Direct to the point no line is come back to: all of the turn is the change.
    let mut direct = away();
    direct.leg = direct.leg.directly();
    let flight = over_and(direct);
    let turn = flight.plan.turn_ahead(&flight.moving()).unwrap();
    assert!(turn.by_deg > 91.0);
    close(turn.change_deg, turn.by_deg);
}

#[test]
fn the_change_is_told_to_both_sides_and_along_an_arc() {
    let to = |ident, at: LatLon| {
        let place = point(ident, PointKind::Fix, at.lat_deg, at.lon_deg);
        ProcedureLeg::to(place, FixRole::Enroute)
    };
    let flight = over_and(to("WEST", LatLon::new(0.5, -0.5)));
    let turn = flight.plan.turn_ahead(&flight.moving()).unwrap();
    assert_eq!(turn.side, Side::Left);
    close(turn.change_deg / 90.0, 1.0);
    // An arc that begins on the present course is all of the change itself.
    let centre = LatLon::new(0.5, 0.0).moved(90.0, 5.0);
    let end = centre.moved(0.0, 5.0);
    let given = Given {
        fix: to("END", end).leg.fix().cloned(),
        centre: Some(centre),
        turn: Some(Side::Right),
        ..Given::default()
    };
    let mut round = to("END", end);
    round.leg = Leg::coded(Code::Rf, &given).unwrap();
    let flight = over_and(round);
    let turn = flight.plan.turn_ahead(&flight.moving()).unwrap();
    close(turn.change_deg / 90.0, 1.0);
    close(turn.change_deg, turn.by_deg);
}

#[test]
fn a_turn_onto_the_line_does_not_count_the_corner_behind_it() {
    // Over OUT to the right, back to the left onto the line to AWAY, and there to the south.
    let mut flight = over_and(away());
    let south = point("SOUTH", PointKind::Fix, 0.2, 0.5);
    let added = flight
        .plan
        .change(NOWHERE, |plan, numbers| plan.add(south, numbers));
    added.unwrap();
    let to_out = flight.at.distance_nm(LatLon::new(0.5, 0.0));
    assert_eq!(flight.fly(to_out + 0.2), names(["AWAY"]));
    let turn = flight.plan.turn_ahead(&flight.moving()).unwrap();
    assert_eq!(turn.side, Side::Left);
    close(turn.change_deg, turn.by_deg);
}

/// To the east of OUT.
fn away() -> ProcedureLeg {
    ProcedureLeg::to(point("AWAY", PointKind::Fix, 0.5, 0.5), FixRole::Enroute)
}

/// To the north over OUT, and then along `away`.
fn over_and(away: ProcedureLeg) -> Flight {
    let mut plan = Small::new(RULES, UnitNumber::ONLY);
    let mut over = leg("OUT", 0.5);
    over.leg.overfly = true;
    let filled = plan.change(NOWHERE, |plan, numbers| {
        plan.set_origin(Some(airport("AAAA", 0.0)), numbers)?;
        let departure = procedure(ProcedureKind::Departure, "AAAA", "OUT");
        plan.load(departure, &[over, away], numbers)
    });
    filled.unwrap();
    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 0.2, 0.0, 0.0);
    flight.look();
    flight
}

#[test]
fn a_hold_has_no_turn_ahead() {
    let mut plan = with_approach(RULES);
    activate(&mut plan, 7, NOWHERE);
    let mut flight = Flight::new(plan, 4.2, 0.0, 0.0);
    flight.look();
    assert!(flight.plan.flown().unwrap().row().segments.len() > 1);
    assert_eq!(flight.plan.turn_ahead(&flight.moving()), None);
    // Nor has the way to its fix, which it begins at.
    let mut plan = small();
    let mut legs = approach_legs();
    legs[3].leg.overfly = true;
    let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
    plan.load(NOWHERE, approach, None, &legs).unwrap();
    activate(&mut plan, 6, NOWHERE);
    let mut flight = Flight::new(plan, 4.2, 0.0, 0.0);
    flight.look();
    assert_eq!(flight.plan.turn_ahead(&flight.moving()), None);
}

#[test]
fn a_missed_approach_that_is_chosen_early_follows_the_final_course() {
    let mut plan = with_approach(RULES);
    activate(&mut plan, 4, NOWHERE);
    let mut flight = Flight::new(plan, 3.8, 0.0, 0.0);
    flight.look();
    let revision = flight.plan.revision();
    flight.command(&PlanCommand::GoMissed);
    assert!(flight.plan.goes_missed());
    assert_ne!(flight.plan.revision(), revision);
    flight.refused(&PlanCommand::GoMissed, PlanRefusal::NoMissedApproach);
    // The final fix, the runway, and on from there without a word of the crew.
    assert_eq!(flight.fly(11.0), names(["RW36"]));
    assert!(flight.plan.goes_missed());
    assert_eq!(flight.fly(3.0), names(["HOLDS"]));
    assert!(!flight.plan.goes_missed());
    assert_eq!(flight.plan.waits(), None);
    flight.refused(&PlanCommand::GoMissed, PlanRefusal::NoMissedApproach);
}

#[test]
fn at_its_point_the_missed_approach_is_flown_at_once() {
    for stopped in [false, true] {
        let mut plan = with_approach(RULES);
        activate(&mut plan, 5, NOWHERE);
        let mut flight = Flight::new(plan, 3.95, 0.0, 0.0);
        flight.look();
        if stopped {
            // Before the point a plan that was stopped goes on again.
            flight.command(&PlanCommand::Stop);
            flight.command(&PlanCommand::GoMissed);
            assert_eq!(flight.plan.waits(), None);
        } else {
            assert!(flight.fly(6.0).is_empty());
            flight.command(&PlanCommand::GoMissed);
            assert_eq!(flight.goal(), names(["HOLDS"])[0]);
        }
        assert_eq!(flight.plan.goes_missed(), stopped);
    }
}

#[test]
fn a_missed_approach_is_chosen_for_the_approach_that_is_flown() {
    let mut flight = Flight::new(with_approach(RULES), 1.5, 0.0, 0.0);
    flight.refused(&PlanCommand::GoMissed, PlanRefusal::NoMissedApproach);
    activate(&mut flight.plan, 2, NOWHERE);
    flight.refused(&PlanCommand::GoMissed, PlanRefusal::NoMissedApproach);
    // Another leg that the crew chooses ends it, and so does the approach that goes.
    for command in [
        PlanCommand::Activate(id(&flight.plan, 5)),
        PlanCommand::RemovePart(Part::Approach),
    ] {
        activate(&mut flight.plan, 4, NOWHERE);
        flight.command(&PlanCommand::GoMissed);
        flight.command(&command);
        assert!(!flight.plan.goes_missed());
    }
}

#[test]
fn an_approach_without_a_missed_approach_has_none_to_choose() {
    let mut plan = small_by(PlanRules {
        active_removed: ActiveRemoved::DirectToIt,
        ..RULES
    });
    let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
    let legs = approach_legs();
    plan.load(NOWHERE, approach, None, &legs[..3]).unwrap();
    activate(&mut plan, 4, NOWHERE);
    let mut flight = Flight::new(plan, 3.8, 0.0, 0.0);
    flight.refused(&PlanCommand::GoMissed, PlanRefusal::NoMissedApproach);
    flight.plan.load(NOWHERE, approach, None, &legs).unwrap();
    flight.command(&PlanCommand::GoMissed);
    // The point is flown to still, but the missed approach has gone.
    flight.command(&PlanCommand::RemovePart(Part::Approach));
    assert_eq!(flight.goal(), names(["FAFIX"])[0]);
    assert!(!flight.plan.goes_missed());
}

pub(super) const STAYS: PlanRules = PlanRules {
    missed_approach: MissedApproach::StaysWhileFlown,
    ..RULES
};

fn other_legs() -> [ProcedureLeg; 3] {
    [
        ProcedureLeg::to(fix("OTHER", 3.6), FixRole::Final),
        ProcedureLeg::to(fix("RW18", 3.95), FixRole::MissedApproachPoint),
        ProcedureLeg::to(fix("AWAY", 3.5), FixRole::Missed),
    ]
}

pub(super) fn load_other(plan: &mut Small, here: Here) {
    let other = procedure(ProcedureKind::Approach, "BBBB", "R18");
    plan.load(here, other, None, &other_legs()).unwrap();
}

#[test]
fn a_missed_approach_that_is_flown_stays_before_another_approach() {
    let mut plan = with_approach(STAYS);
    activate(&mut plan, 6, at(4.1));
    let flown = id(&plan, 6);
    load_other(&mut plan, at(4.1));
    let all = [
        "AAAA", "ONE", "TWO", "HOLDS", "HOLDS", "OTHER", "RW18", "AWAY",
    ];
    assert_eq!(idents(plan.plan()), all);
    assert_eq!(plan.active().unwrap().leg().id(), flown);
    assert_eq!(plan.active_place(), Some(3));
    assert_eq!(plan.plan().to_landing(), 0..7);
    let title = plan.plan().procedure(ProcedureKind::Approach).unwrap().key;
    assert_eq!(&*title, "R18");
    let phase = plan.phase(before(4.1, 0.0), &REACH);
    assert_eq!(phase, Some(FlightPhase::MissedApproach));
    // The way left leads to the new landing.
    let there = LatLon::new(4.3, 0.0).distance_nm(LatLon::new(3.6, 0.0));
    let more = LatLon::new(3.6, 0.0).distance_nm(LatLon::new(3.95, 0.0));
    let left = plan.remaining(at(4.3)).unwrap();
    assert!(left.nm >= there + more - 0.01, "{left:?}");
    // Loaded once more, only what is flown stays: nothing of the second one.
    load_other(&mut plan, at(4.1));
    assert_eq!(idents(plan.plan()), all);
    // On the new approach the old missed approach is of no use any more.
    activate(&mut plan, 5, at(4.1));
    load_other(&mut plan, at(4.1));
    assert_eq!(
        idents(plan.plan()),
        ["AAAA", "ONE", "TWO", "OTHER", "RW18", "AWAY"]
    );
}

#[test]
fn every_missed_approach_that_was_flown_stays_while_one_is_flown() {
    let mut plan = with_approach(STAYS);
    activate(&mut plan, 6, at(4.1));
    load_other(&mut plan, at(4.1));
    // The second approach is missed too.
    activate(&mut plan, 7, at(3.8));
    load_other(&mut plan, at(3.8));
    let all = [
        "AAAA", "ONE", "TWO", "HOLDS", "HOLDS", "AWAY", "OTHER", "RW18", "AWAY",
    ];
    assert_eq!(idents(plan.plan()), all);
    assert_eq!(plan.active_place(), Some(5));
    // While none is flown, both go.
    activate(&mut plan, 7, at(3.8));
    load_other(&mut plan, at(3.8));
    let left = ["AAAA", "ONE", "TWO", "OTHER", "RW18", "AWAY"];
    assert_eq!(idents(plan.plan()), left);
}

#[test]
fn the_flight_goes_on_from_the_missed_approach_to_the_new_one() {
    let mut plan = with_approach(STAYS);
    activate(&mut plan, 6, at(4.05));
    let mut flight = Flight::new(plan, 4.05, 0.0, 0.0);
    flight.look();
    let here = Here {
        at: Some(flight.at),
    };
    load_other(&mut flight.plan, here);
    flight.fly(25.0);
    assert_eq!(flight.plan.waits(), Some(Waits::Holding));
    flight.command(&PlanCommand::GoOn);
    let passed = flight.fly(20.0);
    assert_eq!(passed.first(), names(["OTHER"]).first());
}

#[test]
fn a_missed_approach_goes_with_its_approach_unless_it_is_flown_and_the_rule_keeps_it() {
    let gone = ["AAAA", "ONE", "TWO", "OTHER", "RW18", "AWAY"];
    for (rules, active) in [(RULES, 6), (STAYS, 5), (STAYS, 2)] {
        let mut plan = with_approach(rules);
        activate(&mut plan, active, at(3.95));
        load_other(&mut plan, at(3.95));
        assert_eq!(idents(plan.plan()), gone, "{active}");
    }
    // A departure leaves the approach as it is.
    let mut plan = with_approach(STAYS);
    activate(&mut plan, 6, at(4.1));
    let departure = procedure(ProcedureKind::Departure, "AAAA", "OUT");
    plan.load(at(4.1), departure, None, &[leg("OUT", 0.2)])
        .unwrap();
    assert_eq!(plan.plan().part(Part::Approach).len(), 5);
    // It counts once: with these the plan is just full.
    let four = [0.1, 0.2, 0.3, 0.4].map(|at| leg(&std::format!("D{at}"), at));
    assert_eq!(plan.load(at(4.1), departure, None, &four), Ok(()));
    assert_eq!(plan.plan().legs().len(), 12);
}

#[test]
fn a_missed_approach_that_stays_counts_when_the_plan_is_full() {
    let mut plan = with_approach(STAYS);
    activate(&mut plan, 6, at(4.1));
    // Three before the approach, two that stay, and room for seven more of twelve.
    let long = |count: u8| -> Vec<_> {
        let place = |at: u8| 3.0 + 0.1 * f64::from(at);
        let name = |at: u8| std::format!("P{at}");
        (0..count).map(|at| leg(&name(at), place(at))).collect()
    };
    let other = procedure(ProcedureKind::Approach, "BBBB", "R18");
    let before = plan.plan().clone();
    let refused = plan.load(at(4.1), other, None, &long(8));
    assert_eq!(refused, Err(PlanRefusal::Full));
    assert_eq!(*plan.plan(), before);
    assert_eq!(plan.load(at(4.1), other, None, &long(7)), Ok(()));
    assert_eq!(plan.plan().legs().len(), 12);
}

#[test]
fn a_direct_course_is_not_cancelled_onto_a_missed_approach_behind() {
    let mut plan = with_approach(STAYS);
    activate(&mut plan, 6, at(4.1));
    load_other(&mut plan, at(4.1));
    // To the new final fix from beside the old missed approach.
    let here = at(4.2);
    let command = PlanCommand::DirectTo {
        leg: id(&plan, 5),
        direct: Direct::default(),
    };
    assert!(carry_out(&mut plan, &command, &here).is_ok());
    assert!(carry_out(&mut plan, &PlanCommand::CancelDirect, &here).is_ok());
    assert!(!plan.active().unwrap().leg().is_missed());
}
