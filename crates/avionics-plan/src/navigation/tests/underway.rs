// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! An aircraft that flies along its plan.

use avionics_base::earth::wrap_180;
use avionics_base::legs::{Moving, Pace, Turning, Wind};
use avionics_base::memory::Ident;
use avionics_base::navdata::{FixRole, PointKind};

use super::*;
use crate::plan::tests::{idents, point};
use crate::{ActiveRemoved, Direct, Part, PlanOutcome, Waits};

mod along;
mod missed;
mod phase;
mod reach;
pub(crate) mod waits;

/// How far it flies between two steps, nautical miles.
pub(crate) const STEP_NM: f64 = 0.02;

const PACE: Pace = Pace {
    airspeed_kt: 120.0,
    wind: Wind {
        from_deg: 0.0,
        kt: 0.0,
    },
    climb_ft_nm: 300.0,
    limit_deg: 25.0,
    turning: Turning {
        bank_deg: 15.0,
        steep_deg: 20.0,
        margin_deg: 3.0,
        most_deg: 120.0,
        most_nm: 10.0,
        join_deg: 45.0,
    },
};

#[derive(Clone)]
pub(crate) struct Flight {
    pub(crate) plan: Small,
    pub(crate) at: LatLon,
    track_deg: f64,
    altitude_ft: Option<f64>,
}

impl Flight {
    pub(crate) fn new(plan: Small, lat_deg: f64, lon_deg: f64, track_deg: f64) -> Self {
        Self {
            plan,
            at: LatLon::new(lat_deg, lon_deg),
            track_deg,
            altitude_ft: None,
        }
    }

    fn moving(&self) -> Moving {
        Moving {
            at: self.at,
            track_deg: self.track_deg,
            heading_deg: Some(self.track_deg),
            altitude_ft: self.altitude_ft,
            pace: PACE,
            near_nm: 1.0,
        }
    }

    pub(crate) fn step(&mut self) -> PlanOutcome {
        let moving = self.moving();
        self.plan.step(&moving)
    }

    /// A step in which the plan stays on its leg.
    fn look(&mut self) {
        assert_eq!(self.step(), PlanOutcome::default());
    }

    /// Flies `nm` along what it is guided on. The points that became active meanwhile.
    pub(crate) fn fly(&mut self, nm: f64) -> Vec<Ident> {
        let mut passed = Vec::new();
        let mut left_nm = nm;
        while left_nm > 0.0 {
            if self.step().active_changed {
                passed.push(self.goal());
            }
            if let Some(guidance) = self.plan.guidance(self.at) {
                let back_deg = guidance
                    .across_nm
                    .map_or(0.0, |nm| (nm * 90.0).clamp(-45.0, 45.0));
                self.track_deg = guidance.course_deg - back_deg;
            }
            self.at = self.at.moved(self.track_deg, STEP_NM);
            left_nm -= STEP_NM;
        }
        passed
    }

    fn goal(&self) -> Ident {
        self.plan.active().unwrap().leg().point().unwrap().ident
    }

    fn across_nm(&self) -> f64 {
        self.plan.guidance(self.at).unwrap().across_nm.unwrap()
    }

    pub(crate) fn command(&mut self, command: &PlanCommand) {
        let here = Here { at: Some(self.at) };
        assert_eq!(can(&self.plan, command, &here), Ok(()));
        assert!(carry_out(&mut self.plan, command, &here).is_ok());
    }

    fn refused(&mut self, command: &PlanCommand, why: PlanRefusal) {
        let here = Here { at: Some(self.at) };
        let before = self.plan.clone();
        assert_eq!(carry_out(&mut self.plan, command, &here), Err(why));
        assert_eq!(self.plan, before);
    }
}

fn names<const N: usize>(names: [&str; N]) -> Vec<Ident> {
    names.map(|name| Ident::new(name).unwrap()).to_vec()
}

/// North over ONE, and there a right angle to the east.
pub(crate) fn corner() -> Small {
    let mut flown = Small::new(RULES, UnitNumber::ONLY);
    let points = [
        fix("START", 0.0),
        fix("ONE", 0.2),
        point("EAST", PointKind::Fix, 0.2, 0.2),
        point("LAST", PointKind::Fix, 0.2, 0.4),
    ];
    for point in points {
        flown
            .change(NOWHERE, |plan, numbers| plan.add(point, numbers))
            .unwrap();
    }
    flown
}

pub(crate) fn with_approach(rules: PlanRules) -> Small {
    let mut flown = small_by(rules);
    let loaded = procedure(ProcedureKind::Approach, "BBBB", "KEY");
    flown
        .change(NOWHERE, |plan, numbers| {
            plan.load(loaded, &approach_legs(), numbers)
        })
        .unwrap();
    flown
}

#[test]
fn the_plan_goes_on_by_itself_and_ends_with_its_last_leg() {
    let mut plan = corner();
    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 0.0, 0.0, 0.0);
    assert!(flight.plan.flown().is_none() && flight.plan.guidance(flight.at).is_none());
    let revision = flight.plan.revision();
    // Twelve miles to the corner, and twelve on each of the other legs.
    assert_eq!(flight.fly(10.0), names([]));
    assert_eq!(flight.plan.revision(), revision);
    assert_eq!(flight.fly(4.0), names(["EAST"]));
    assert_ne!(flight.plan.revision(), revision);
    assert_eq!(flight.fly(12.0), names(["LAST"]));
    assert!(flight.plan.guidance(flight.at).unwrap().is_to);
    // Beyond the last point the line goes straight on.
    assert_eq!(flight.fly(15.0), names([]));
    assert_eq!(flight.goal(), "LAST");
    let guidance = flight.plan.guidance(flight.at).unwrap();
    assert!(!guidance.is_to && guidance.to_go_nm < 0.0);
    assert!(flight.across_nm().abs() < 0.01);
}

#[test]
fn a_corner_is_cut_and_its_turn_leads_onto_the_next_leg() {
    let mut plan = corner();
    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 0.0, 0.0, 0.0);
    let corner = LatLon::new(0.2, 0.0);
    let (mut nearest_nm, mut farthest_nm) = (f64::MAX, 0.0_f64);
    for _ in 0..800 {
        flight.fly(STEP_NM);
        nearest_nm = nearest_nm.min(flight.at.distance_nm(corner));
        farthest_nm = farthest_nm.max(flight.across_nm().abs());
    }
    assert!(nearest_nm > 0.1, "{nearest_nm}");
    assert!(farthest_nm < 0.05, "{farthest_nm}");
    let guidance = flight.plan.guidance(flight.at).unwrap();
    close(guidance.shown_deg, 90.0);
}

#[test]
fn guidance_tells_the_side_and_whether_the_end_lies_ahead() {
    let mut plan = small();
    activate(&mut plan, 2, NOWHERE);
    let flight = {
        let mut flight = Flight::new(plan, 1.5, 0.1, 0.0);
        flight.look();
        flight
    };
    let right = flight.plan.guidance(flight.at).unwrap();
    close(right.across_nm.unwrap(), 0.1 * degree_nm());
    close(right.course_deg, 0.0);
    close(right.to_go_nm, 0.5 * degree_nm());
    assert!(right.is_to && right.turn.is_none());
    let left = flight.plan.guidance(LatLon::new(1.5, -0.1)).unwrap();
    close(left.across_nm.unwrap(), -0.1 * degree_nm());
    assert!(!flight.plan.guidance(LatLon::new(2.1, 0.0)).unwrap().is_to);
}

#[test]
fn a_point_outside_the_plan_is_not_left_by_itself() {
    let mut flight = Flight::new(small(), 0.5, 0.0, 0.0);
    flight.command(&PlanCommand::DirectToPoint {
        point: fix("AWAY", 0.6),
        direct: Direct::default(),
    });
    assert_eq!(flight.fly(10.0), names([]));
    assert_eq!(flight.goal(), "AWAY");
}

#[test]
fn a_course_of_the_crew_is_joined_and_the_plan_goes_on_behind_it() {
    let mut flight = Flight::new(small(), 0.8, -0.1, 0.0);
    flight.command(&PlanCommand::DirectTo {
        leg: id(&flight.plan, 1),
        direct: Direct {
            course_deg: Some(45.0),
            ..Direct::STRAIGHT
        },
    });
    flight.look();
    // It is to the left of the line that leads north-east through ONE.
    assert_eq!(flight.fly(16.0), names(["TWO"]));
}

#[test]
fn a_stopped_plan_stays_on_its_leg_until_it_goes_on() {
    let mut plan = corner();
    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 0.0, 0.0, 0.0);
    flight.fly(1.0);
    flight.refused(&PlanCommand::GoOn, PlanRefusal::NothingWaits);
    let revision = flight.plan.revision();
    flight.command(&PlanCommand::Stop);
    assert_ne!(flight.plan.revision(), revision);
    assert_eq!(flight.plan.waits(), Some(Waits::Stopped));
    flight.refused(&PlanCommand::Stop, PlanRefusal::NothingToStop);
    // A change of the plan elsewhere leaves it stopped.
    let last = id(&flight.plan, 3);
    flight.command(&PlanCommand::Remove(last));
    assert_eq!(flight.fly(15.0), names([]));
    assert!(flight.across_nm().abs() < 0.01);
    close(flight.at.lon_deg, 0.0);
    flight.command(&PlanCommand::GoOn);
    assert_eq!(flight.plan.waits(), None);
    // It is four miles beyond the corner.
    assert_eq!(flight.goal(), "EAST");
    assert_eq!(flight.fly(1.0), names([]));
}

#[test]
fn a_plan_that_goes_on_in_time_flies_its_leg_to_the_end() {
    let mut plan = corner();
    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 0.0, 0.0, 0.0);
    flight.fly(5.0);
    flight.command(&PlanCommand::Stop);
    flight.fly(1.0);
    flight.command(&PlanCommand::GoOn);
    assert_eq!(flight.goal(), "ONE");
    assert_eq!(flight.plan.waits(), None);
    assert_eq!(flight.fly(8.0), names(["EAST"]));
}

#[test]
fn another_leg_lets_a_stopped_plan_go_on() {
    let mut flight = Flight::new(small(), 0.5, 0.0, 0.0);
    flight.refused(&PlanCommand::Stop, PlanRefusal::NothingToStop);
    for (place, command) in [
        (1, None),
        (2, Some(PlanCommand::Remove(id(&flight.plan, 2)))),
    ] {
        flight.command(&PlanCommand::Activate(id(&flight.plan, place)));
        assert_eq!(flight.plan.waits(), None);
        flight.command(&PlanCommand::Stop);
        // The leg that is flown goes, and with the rule of this deck the next one follows.
        if let Some(command) = command {
            flight.command(&command);
            assert_eq!(flight.plan.waits(), None);
        }
    }
}

#[test]
fn the_plan_waits_at_the_missed_approach_point() {
    let mut plan = with_approach(RULES);
    activate(&mut plan, 5, NOWHERE);
    let mut flight = Flight::new(plan, 3.95, 0.0, 0.0);
    let revision = flight.plan.revision();
    assert_eq!(flight.plan.waits(), None);
    assert_eq!(flight.fly(6.0), names([]));
    assert_eq!(flight.plan.waits(), Some(Waits::AtMissedPoint));
    assert_ne!(flight.plan.revision(), revision);
    assert!(!flight.plan.guidance(flight.at).unwrap().is_to);
    flight.command(&PlanCommand::GoOn);
    let role = flight.plan.active().unwrap().leg().role();
    assert_eq!((role, flight.plan.waits()), (FixRole::Missed, None));
}

#[test]
fn a_change_of_the_plan_leaves_the_line_that_is_flown() {
    let mut plan = corner();
    activate(&mut plan, 2, NOWHERE);
    let mut flight = Flight::new(plan, 0.2, 0.05, 90.0);
    flight.fly(1.0);
    let first = flight.plan.flown().unwrap().row().segments[0].start();
    let one = id(&flight.plan, 1);
    // What lies behind it goes, and what follows is another point.
    flight.command(&PlanCommand::Remove(one));
    let last = id(&flight.plan, 2);
    flight.command(&PlanCommand::Remove(last));
    flight.command(&PlanCommand::Insert {
        point: point("NORTH", PointKind::Fix, 0.4, 0.2),
        before: None,
    });
    let line = flight.plan.flown().unwrap();
    assert_eq!(line.row().segments[0].start(), first);
    assert_eq!(flight.fly(10.0), names(["NORTH"]));
    assert!(wrap_180(flight.plan.guidance(flight.at).unwrap().shown_deg).abs() < 1.0);
}

#[test]
fn a_leg_that_leads_elsewhere_gets_a_new_line() {
    let rules = PlanRules {
        active_removed: ActiveRemoved::DirectToIt,
        ..RULES
    };
    let mut plan = small_by(rules);
    activate(&mut plan, 2, NOWHERE);
    let mut flight = Flight::new(plan, 1.5, 0.1, 0.0);
    flight.look();
    assert!(flight.across_nm() > 1.0);
    let two = id(&flight.plan, 2);
    flight.command(&PlanCommand::Remove(two));
    assert!(flight.plan.flown().is_none());
    flight.look();
    // Direct from where it was.
    close(flight.across_nm(), 0.0);
    flight.command(&PlanCommand::Clear);
    assert!(flight.plan.flown().is_none() && flight.plan.waits().is_none());
    assert_eq!(flight.step(), PlanOutcome::default());
}

#[test]
fn legs_shorter_than_a_step_are_over_together() {
    let mut plan = Small::new(RULES, UnitNumber::ONLY);
    for (ident, lat_deg) in [
        ("START", 0.0),
        ("A", 0.1),
        ("B", 0.1001),
        ("C", 0.1002),
        ("FAR", 0.5),
    ] {
        plan.change(NOWHERE, |plan, numbers| {
            plan.add(fix(ident, lat_deg), numbers)
        })
        .unwrap();
    }
    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 0.05, 0.0, 0.0);
    flight.look();
    flight.at = LatLon::new(0.101, 0.0);
    assert!(flight.step().active_changed);
    assert_eq!(flight.goal(), "FAR");
    assert_eq!(idents(flight.plan.plan()).len(), 5);
    assert_eq!(flight.plan.plan().part(Part::Enroute).len(), 5);
}

#[test]
fn a_leg_activated_past_its_end_stays_active_until_crossed() {
    let mut plan = corner();
    // Activate ONE (0.2 N, 0 E) from far east/north past its end with infinite near_nm.
    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 2.5, 2.0, 0.0);
    let moving = Moving {
        near_nm: f64::INFINITY,
        ..flight.moving()
    };
    assert_eq!(flight.plan.step(&moving), PlanOutcome::default());
    assert_eq!(flight.goal(), "ONE");
    assert_eq!(flight.plan.step(&moving), PlanOutcome::default());
    assert_eq!(flight.goal(), "ONE");
    // Move before ONE's end, then cross past it: now it sequences to EAST.
    flight.at = LatLon::new(0.1, 0.0);
    let before = Moving {
        near_nm: f64::INFINITY,
        ..flight.moving()
    };
    assert_eq!(flight.plan.step(&before), PlanOutcome::default());
    assert_eq!(flight.goal(), "ONE");
    flight.at = LatLon::new(0.25, 0.0);
    let after = Moving {
        near_nm: f64::INFINITY,
        ..flight.moving()
    };
    assert!(flight.plan.step(&after).active_changed);
    assert_eq!(flight.goal(), "EAST");
}

#[test]
fn a_cut_corner_activated_just_past_its_bisector_stays_active_until_crossed() {
    let mut plan = corner();
    // Place just past the 45-degree cut-corner bisector of ONE (0.2 N, 0 E) with default near_nm.
    activate(&mut plan, 1, NOWHERE);
    let corner_pt = LatLon::new(0.2, 0.0);
    let just_past = corner_pt.moved(90.0, 0.30).moved(0.0, -0.22);
    let far_past = corner_pt.moved(90.0, 0.30).moved(0.0, 0.21);
    let mut flight = Flight::new(plan, far_past.lat_deg, far_past.lon_deg, 0.0);
    // Activating past the corner keeps ONE active.
    assert_eq!(flight.step(), PlanOutcome::default());
    assert_eq!(flight.goal(), "ONE");
    // Moving back to just past the 45-degree bisector still keeps ONE active.
    flight.at = just_past;
    assert_eq!(flight.step(), PlanOutcome::default());
    assert_eq!(flight.goal(), "ONE");
    // Check direct activation at the same just-past point with default near_nm.
    let mut direct = corner();
    activate(&mut direct, 1, NOWHERE);
    let mut direct = Flight::new(direct, just_past.lat_deg, just_past.lon_deg, 0.0);
    assert_eq!(direct.step(), PlanOutcome::default());
    assert_eq!(direct.goal(), "ONE");
    // Moving well ahead of the corner and then crossing past it sequences to EAST.
    direct.at = LatLon::new(0.1, 0.0);
    assert_eq!(direct.step(), PlanOutcome::default());
    direct.at = LatLon::new(0.2, 0.008);
    assert!(direct.step().active_changed);
    assert_eq!(direct.goal(), "EAST");
}
