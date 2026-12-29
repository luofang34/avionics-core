// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The plan waits at the missed approach point, and then the approach changes.

use avionics_base::navdata::AltitudeLimit;

use super::*;

const DIRECT: PlanRules = PlanRules {
    active_removed: ActiveRemoved::DirectToIt,
    ..RULES
};

/// The approach to BBBB, flown beyond its missed approach point.
fn beyond(rules: PlanRules) -> Flight {
    let mut plan = with_approach(rules);
    activate(&mut plan, 5, NOWHERE);
    let mut flight = Flight::new(plan, 3.95, 0.0, 0.0);
    assert!(flight.fly(6.0).is_empty());
    assert_eq!(flight.plan.waits(), Some(Waits::AtMissedPoint));
    flight
}

/// Loads the approach again, now with an altitude at its missed approach point.
fn load_again(flight: &mut Flight) {
    let mut legs = approach_legs();
    legs[2].leg.altitude = Some(AltitudeLimit::At(500.0));
    let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
    let here = Here {
        at: Some(flight.at),
    };
    let loaded = flight
        .plan
        .change(here, |plan, numbers| plan.load(approach, &legs, numbers));
    loaded.unwrap();
    assert_eq!(flight.goal(), names(["RW36"])[0]);
    assert!(flight.plan.flown().is_none(), "its line is drawn again");
}

#[test]
fn a_missed_approach_point_behind_stays_so_when_its_leg_changes() {
    let mut flight = beyond(RULES);
    load_again(&mut flight);
    let revision = flight.plan.revision();
    flight.look();
    assert_eq!(flight.plan.waits(), Some(Waits::AtMissedPoint));
    assert_ne!(flight.plan.revision(), revision);
    flight.command(&PlanCommand::GoOn);
    let role = flight.plan.active().unwrap().leg().role();
    assert_eq!(role, FixRole::Missed);
}

/// On the final leg, which has a course of its own or none, from before its point and from beyond it. The
/// role of the leg that is to be flown when the crew has chosen the missed approach.
fn on_final() -> Vec<(Flight, FixRole)> {
    let last = FixRole::MissedApproachPoint;
    let mut coded = approach_legs();
    let given = Given {
        fix: coded[2].leg.fix().cloned(),
        course_deg: Some(0.0),
        ..Given::default()
    };
    coded[2].leg = Leg::coded(Code::Cf, &given).unwrap();
    coded[2].leg.role = last;
    let mut flights = Vec::new();
    for legs in [approach_legs(), coded] {
        for (north, role) in [(3.95, last), (4.05, FixRole::Missed)] {
            let mut plan = small_by(RULES);
            let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
            plan.change(NOWHERE, |plan, numbers| plan.load(approach, &legs, numbers))
                .unwrap();
            activate(&mut plan, 5, NOWHERE);
            flights.push((Flight::new(plan, north, 0.0, 0.0), role));
        }
    }
    flights
}

/// The plan did not cross the point, so it does not wait there. It is no use to fly back to it first when
/// the crew wants the missed approach.
#[test]
fn a_missed_approach_is_flown_at_once_with_its_point_behind() {
    for (mut flight, role) in on_final() {
        flight.look();
        assert_eq!(flight.goal(), names(["RW36"])[0]);
        assert_eq!(flight.plan.waits(), None);
        flight.command(&PlanCommand::GoMissed);
        assert_eq!(flight.plan.active().unwrap().leg().role(), role);
    }
}

/// So it is when the crew has chosen it before the plan knows where the aircraft is.
#[test]
fn a_missed_approach_chosen_without_a_position_does_not_wait_for_its_point() {
    for (mut flight, role) in on_final() {
        assert!(carry_out(&mut flight.plan, &PlanCommand::GoMissed, &NOWHERE).is_ok());
        assert_eq!(flight.goal(), names(["RW36"])[0]);
        let _outcome = flight.step();
        assert_eq!(flight.plan.active().unwrap().leg().role(), role);
        assert_eq!(flight.plan.goes_missed(), role != FixRole::Missed);
    }
}

/// And so it is when the satellites were lost before the point and come back far beyond it, or far to its side:
/// no step has seen it crossed.
#[test]
fn a_missed_approach_does_not_wait_for_a_point_that_was_passed_without_a_position() {
    for (mut flight, _) in on_final().into_iter().step_by(2) {
        flight.look();
        flight.command(&PlanCommand::GoMissed);
        let _outcome = flight.step();
        assert_eq!(flight.goal(), names(["RW36"])[0]);
        for (north, east) in [(4.05, 0.0), (4.01, 0.05)] {
            let mut flight = Flight {
                plan: flight.plan.clone(),
                at: LatLon::new(north, east),
                ..flight
            };
            assert!(flight.step().active_changed);
            assert_eq!(flight.plan.active().unwrap().leg().role(), FixRole::Missed);
            assert!(!flight.plan.goes_missed());
        }
    }
}

/// The crew has the last word: a plan that it has stopped stays, and goes on when it is told to.
#[test]
fn a_plan_that_is_stopped_stays_at_a_point_that_was_passed_without_a_position() {
    for (mut flight, _) in on_final().into_iter().step_by(2) {
        flight.look();
        flight.command(&PlanCommand::GoMissed);
        flight.command(&PlanCommand::Stop);
        let _outcome = flight.step();
        flight.at = LatLon::new(4.05, 0.0);
        assert!(!flight.step().active_changed);
        assert_eq!(flight.goal(), names(["RW36"])[0]);
        assert_eq!(flight.plan.waits(), Some(Waits::Stopped));
        flight.command(&PlanCommand::GoOn);
        let _outcome = flight.step();
        assert_eq!(flight.plan.active().unwrap().leg().role(), FixRole::Missed);
    }
}

/// The line of its first leg is the published one, whether the crew has asked for it before or after the plan
/// knew where the aircraft is.
#[test]
fn a_missed_approach_begins_on_the_same_line_however_it_was_chosen() {
    for ((mut early, role), (mut late, _)) in on_final().into_iter().zip(on_final()) {
        if role != FixRole::Missed {
            continue;
        }
        (early.at, late.at) = (LatLon::new(4.05, 0.02), LatLon::new(4.05, 0.02));
        assert!(carry_out(&mut early.plan, &PlanCommand::GoMissed, &NOWHERE).is_ok());
        let _outcome = early.step();
        late.look();
        late.command(&PlanCommand::GoMissed);
        let _outcome = late.step();
        assert!(early.across_nm() > 1.0, "{}", early.across_nm());
        assert_eq!(early.plan.guidance(early.at), late.plan.guidance(late.at));
        assert_eq!(early.plan.active(), late.plan.active());
    }
}

#[test]
fn a_changed_leg_to_a_missed_approach_point_ahead_is_flown_again() {
    let mut flight = beyond(RULES);
    // Back before the point, on the final course.
    (flight.at, flight.track_deg) = (LatLon::new(3.92, 0.0), 0.0);
    load_again(&mut flight);
    assert_eq!(flight.plan.waits(), None);
    flight.refused(&PlanCommand::GoOn, PlanRefusal::NothingWaits);
    flight.look();
    assert!(flight.plan.guidance(flight.at).unwrap().is_to);
    assert_eq!(flight.plan.waits(), None);
    flight.refused(&PlanCommand::GoOn, PlanRefusal::NothingWaits);
    assert!(flight.fly(6.0).is_empty());
    assert_eq!(flight.plan.waits(), Some(Waits::AtMissedPoint));
}

#[test]
fn a_missed_approach_point_outside_the_plan_holds_nothing_up() {
    for is_direct in [false, true] {
        let mut flight = beyond(DIRECT);
        if is_direct {
            flight.at = LatLon::new(3.95, 0.0);
            let leg = id(&flight.plan, 5);
            let direct = Direct::default();
            flight.command(&PlanCommand::DirectTo { leg, direct });
            assert!(flight.fly(6.0).is_empty());
            assert_eq!(flight.plan.waits(), Some(Waits::AtMissedPoint));
        }
        flight.command(&PlanCommand::RemovePart(Part::Approach));
        assert_eq!(flight.goal(), names(["RW36"])[0]);
        assert_eq!(flight.plan.active_place(), None);
        assert_eq!(flight.plan.waits(), None, "direct before: {is_direct}");
        // Nor when it is flown on, or come to again.
        assert!(flight.fly(3.0).is_empty());
        assert_eq!(flight.plan.waits(), None, "direct before: {is_direct}");
    }
}

#[test]
fn a_missed_approach_point_that_leaves_the_plan_is_passed_like_any_other() {
    let mut plan = with_approach(DIRECT);
    activate(&mut plan, 5, NOWHERE);
    let mut flight = Flight::new(plan, 3.95, 0.0, 0.0);
    flight.look();
    flight.command(&PlanCommand::RemovePart(Part::Approach));
    assert!(flight.fly(6.0).is_empty());
    assert!(!flight.plan.guidance(flight.at).unwrap().is_to);
    assert_eq!(flight.plan.waits(), None);
}

#[test]
fn a_stop_of_the_crew_outlives_a_change_of_the_leg() {
    let mut plan = with_approach(DIRECT);
    activate(&mut plan, 5, NOWHERE);
    let mut flight = Flight::new(plan, 3.95, 0.0, 0.0);
    flight.look();
    flight.command(&PlanCommand::Stop);
    load_again(&mut flight);
    assert_eq!(flight.plan.waits(), Some(Waits::Stopped));
    flight.look();
    assert_eq!(flight.plan.waits(), Some(Waits::Stopped));
    flight.command(&PlanCommand::RemovePart(Part::Approach));
    assert_eq!(flight.plan.active_place(), None);
    assert_eq!(flight.plan.waits(), Some(Waits::Stopped));
}
