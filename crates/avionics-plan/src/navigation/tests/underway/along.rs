// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Points that are put on the way while it is flown.

use avionics_base::navdata::AltitudeLimit;

use super::*;
use crate::{CrewAltitude, LegSource};

/// On the leg from AAAA to ONE, half a degree or thirty miles before that.
fn on_the_way() -> Flight {
    let mut plan = small();
    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 0.5, 0.0, 0.0);
    flight.look();
    flight
}

fn along(flight: &Flight, place: usize, nm: f64) -> PlanCommand {
    PlanCommand::InsertAlong {
        of: id(&flight.plan, place),
        nm,
    }
}

fn degrees(nm: f64) -> f64 {
    nm / degree_nm()
}

#[test]
fn a_point_ahead_on_the_active_leg_is_flown_to_first() {
    let mut flight = on_the_way();
    flight.command(&along(&flight, 1, -10.0));
    assert_eq!(flight.plan.active_place(), Some(1));
    let active = flight.plan.active().unwrap();
    assert!(matches!(active.leg().source(), LegSource::Along(_)));
    assert_eq!(active.from(), Some(LatLon::new(0.0, 0.0)));
    assert!(flight.plan.flown().is_none(), "the old line is not shown");
    flight.look();
    let guidance = flight.plan.guidance(flight.at).unwrap();
    close(guidance.to_go_nm, 0.5 * degree_nm() - 10.0);
    close(guidance.across_nm.unwrap(), 0.0);
    flight.fly(0.5 * degree_nm() - 5.0);
    assert_eq!(flight.plan.active_place(), Some(2));
    assert_eq!(flight.goal(), names(["ONE"])[0]);
}

#[test]
fn it_lies_ahead_of_the_aircraft_or_on_a_leg_that_is_not_flown() {
    let mut flight = on_the_way();
    flight.refused(&along(&flight, 1, -31.0), PlanRefusal::NotOnWay);
    flight.refused(&along(&flight, 0, 29.0), PlanRefusal::NotOnWay);
    flight.command(&along(&flight, 0, 32.0));
    assert_eq!(flight.plan.active_place(), Some(1));
    // On the leg behind the active one it changes nothing of what is flown.
    flight.command(&along(&flight, 2, 5.0));
    assert_eq!(flight.plan.active_place(), Some(1));
    assert_eq!(flight.plan.plan().legs().len(), 6);
}

#[test]
fn on_a_direct_course_it_lies_on_the_line_that_is_flown() {
    let own = CrewAltitude::Own(AltitudeLimit::At(5_000.0));
    for (course_deg, altitude) in [(None, own), (Some(300.0), CrewAltitude::Level(50))] {
        let mut plan = small();
        let direct = Direct {
            course_deg,
            altitude,
            before_nm: 2.0,
        };
        let leg = id(&plan, 1);
        let here = LatLon::new(0.8, 0.3);
        let command = PlanCommand::DirectTo { leg, direct };
        let _done = carry_out(&mut plan, &command, &Here { at: Some(here) }).unwrap();
        let mut flight = Flight::new(plan, 0.8, 0.3, 300.0);
        flight.look();
        // It is not measured from AAAA, where the line does not come from.
        flight.refused(&along(&flight, 0, 55.0), PlanRefusal::NotOnWay);
        flight.command(&along(&flight, 1, -4.0));
        let one = LatLon::new(1.0, 0.0);
        let active = flight.plan.active().unwrap();
        let at = active.leg().known_end().unwrap();
        close(at.distance_nm(one), 4.0);
        let back_deg = course_deg.map_or_else(|| one.course_deg(here), |deg| deg - 180.0);
        close(one.course_deg(at), back_deg);
        let direct = active.direct().unwrap();
        assert_eq!((direct.course_deg, direct.before_nm), (course_deg, 0.0));
        assert_eq!(active.leg().altitude(), None);
        let behind = &flight.plan.plan().legs()[2];
        assert_eq!(behind.crew_altitude(), altitude);
    }
}

/// The one that the crew has given the point in the plan stays there.
#[test]
fn a_point_before_one_that_is_flown_direct_to_leaves_its_altitude() {
    let mut plan = small();
    let (leg, direct) = (id(&plan, 1), Direct::STRAIGHT);
    let altitude = CrewAltitude::Level(50);
    let here = at(0.5);
    for command in [
        PlanCommand::SetAltitude { leg, altitude },
        PlanCommand::DirectTo { leg, direct },
        PlanCommand::InsertAlong { of: leg, nm: -4.0 },
    ] {
        let _done = carry_out(&mut plan, &command, &here).unwrap();
    }
    assert_eq!(plan.plan().legs()[2].crew_altitude(), altitude);
}

#[test]
fn without_a_position_the_whole_leg_counts() {
    let mut plan = small();
    activate(&mut plan, 1, NOWHERE);
    let command = PlanCommand::InsertAlong {
        of: id(&plan, 1),
        nm: -degrees(1.0).recip() + 1.0,
    };
    assert_eq!(can(&plan, &command, &NOWHERE), Ok(()));
    assert_eq!(can(&plan, &command, &at(0.5)), Err(PlanRefusal::NotOnWay));
}

#[test]
fn a_hold_that_is_flown_has_no_way_to_put_it_on() {
    let mut plan = with_approach(RULES);
    activate(&mut plan, 7, NOWHERE);
    let mut flight = Flight::new(plan, 4.2, 0.0, 0.0);
    flight.refused(&along(&flight, 7, -1.0), PlanRefusal::NotOnWay);
}

#[test]
fn an_altitude_leaves_the_line_that_is_flown_as_it_is() {
    let mut plan = corner();
    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 0.0, 0.05, 0.0);
    flight.fly(3.0);
    let row = flight.plan.flown().unwrap().row().clone();
    let command = PlanCommand::SetAltitude {
        leg: id(&flight.plan, 1),
        altitude: crate::CrewAltitude::Own(AltitudeLimit::At(3_000.0)),
    };
    flight.command(&command);
    assert_eq!(*flight.plan.flown().unwrap().row(), row);
    flight.look();
    assert_eq!(*flight.plan.flown().unwrap().row(), row);
}
