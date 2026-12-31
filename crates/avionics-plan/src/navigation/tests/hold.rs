// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Tests for crew-defined holding patterns, active hold state, and previews.

mod spec;

use avionics_base::earth::{LatLon, wrap_360};
use avionics_base::legs::{Entry, Length, Side};
use avionics_base::memory::Ident;
use avionics_base::navdata::{NavPoint, PointKind};

use super::underway::{Flight, STEP_NM};
use super::*;
use crate::plan::tests::{RULES, fix, idents, point};
use crate::{HoldSpec, StoredPlan, Waits};

fn spec(inbound_deg: f64, turn: Side, nm: f64) -> HoldSpec {
    HoldSpec {
        inbound_true_deg: inbound_deg,
        turn,
        length: Length::Distance(nm),
        efc_utc_s: Some(3_600.0),
    }
}

fn fly_entry(approach_track_deg: f64) -> Entry {
    let mut plan = small();
    let one = id(&plan, 1);
    let hold = spec(0.0, Side::Right, 4.0);
    let out = carry_out(
        &mut plan,
        &PlanCommand::HoldAtLeg { leg: one, hold },
        &NOWHERE,
    )
    .unwrap();
    assert!(out.plan_changed);
    // Approach ONE (1.0, 0.0) from 2 NM away along approach_track_deg.
    let target = LatLon::new(1.0, 0.0);
    let start = target.moved(wrap_360(approach_track_deg + 180.0), 2.0);
    let out = carry_out(
        &mut plan,
        &PlanCommand::DirectTo {
            leg: one,
            direct: crate::Direct::STRAIGHT,
        },
        &Here { at: Some(start) },
    )
    .unwrap();
    assert!(out.active_changed);
    let mut flight = Flight::new(plan, start.lat_deg, start.lon_deg, approach_track_deg);
    for _ in 0..400 {
        flight.fly(STEP_NM);
        if flight.plan.waits() == Some(Waits::Holding) {
            break;
        }
    }
    let active = flight.plan.active_hold().expect("hold should be active");
    assert!(active.is_crew_hold);
    active.entry.expect("entry should be selected")
}

#[test]
fn hold_at_leg_selects_all_three_entries() {
    assert_eq!(fly_entry(0.0), Entry::Direct);
    assert_eq!(fly_entry(150.0), Entry::Teardrop);
    assert_eq!(fly_entry(210.0), Entry::Parallel);
}

#[test]
fn hold_at_leg_orbits_and_go_on_sequences_to_next_leg() {
    let mut plan = small();
    let one = id(&plan, 1);
    let hold = spec(0.0, Side::Right, 4.0);
    let out = carry_out(
        &mut plan,
        &PlanCommand::HoldAtLeg { leg: one, hold },
        &NOWHERE,
    )
    .unwrap();
    assert!(out.plan_changed);
    assert_eq!(idents(plan.plan()), ["AAAA", "ONE", "ONE", "TWO", "BBBB"]);
    let hold_leg = &plan.plan().legs()[2];
    assert!(hold_leg.is_crew_hold());
    assert_eq!(hold_leg.efc_utc_s(), Some(3_600.0));

    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 0.9, 0.0, 0.0);
    for _ in 0..600 {
        flight.fly(STEP_NM);
        if flight.plan.waits() == Some(Waits::Holding) {
            break;
        }
    }
    assert_eq!(flight.plan.waits(), Some(Waits::Holding));
    let active = flight.plan.active_hold().unwrap();
    assert!(active.is_crew_hold);
    assert_eq!(active.ident.as_str(), "ONE");
    assert_eq!(active.efc_utc_s, Some(3_600.0));
    assert!(active.is_outbound);

    // Orbit multiple rounds and observe both outbound and inbound states.
    let mut saw_outbound = false;
    let mut saw_inbound = false;
    for _ in 0..1_200 {
        flight.fly(STEP_NM);
        assert_eq!(flight.plan.waits(), Some(Waits::Holding));
        if let Some(h) = flight.plan.active_hold() {
            saw_outbound |= h.is_outbound;
            saw_inbound |= !h.is_outbound;
        }
    }
    assert!(saw_outbound && saw_inbound);

    // Leave hold via GoOn and verify sequencing to TWO.
    flight.command(&PlanCommand::GoOn);
    let mut sequenced = false;
    for _ in 0..1_500 {
        flight.fly(STEP_NM);
        if flight
            .plan
            .active()
            .and_then(|a| a.leg().point())
            .is_some_and(|p| p.ident.as_str() == "TWO")
        {
            sequenced = true;
            break;
        }
    }
    assert!(sequenced);
    assert_eq!(flight.plan.waits(), None);
}

#[test]
fn hold_at_leg_replaces_existing_and_cascades_removal() {
    let mut plan = small();
    let one = id(&plan, 1);
    let first = spec(0.0, Side::Right, 4.0);
    let out = carry_out(
        &mut plan,
        &PlanCommand::HoldAtLeg {
            leg: one,
            hold: first,
        },
        &NOWHERE,
    )
    .unwrap();
    assert!(out.plan_changed);
    let hold_id = id(&plan, 2);

    // Replace via parent leg id.
    let updated = HoldSpec {
        inbound_true_deg: 90.0,
        turn: Side::Left,
        length: Length::Time(60.0),
        efc_utc_s: Some(4_200.0),
    };
    let out = carry_out(
        &mut plan,
        &PlanCommand::HoldAtLeg {
            leg: one,
            hold: updated,
        },
        &NOWHERE,
    )
    .unwrap();
    assert!(out.plan_changed);
    assert_eq!(plan.plan().legs().len(), 5);
    assert_eq!(id(&plan, 2), hold_id);
    assert_eq!(plan.plan().legs()[2].efc_utc_s(), Some(4_200.0));

    // Replace via crew hold's own leg id.
    let updated2 = spec(180.0, Side::Right, 5.0);
    let out = carry_out(
        &mut plan,
        &PlanCommand::HoldAtLeg {
            leg: hold_id,
            hold: updated2,
        },
        &NOWHERE,
    )
    .unwrap();
    assert!(out.plan_changed);
    assert_eq!(plan.plan().legs().len(), 5);
    assert_eq!(id(&plan, 2), hold_id);

    // Solo removal of the crew hold leaves parent ONE intact.
    let out = carry_out(&mut plan, &PlanCommand::Remove(hold_id), &NOWHERE).unwrap();
    assert!(out.plan_changed);
    assert_eq!(idents(plan.plan()), ["AAAA", "ONE", "TWO", "BBBB"]);

    // Re-add crew hold behind ONE, then remove parent ONE -> cascades hold removal.
    let out = carry_out(
        &mut plan,
        &PlanCommand::HoldAtLeg {
            leg: one,
            hold: first,
        },
        &NOWHERE,
    )
    .unwrap();
    assert!(out.plan_changed);
    assert_eq!(idents(plan.plan()), ["AAAA", "ONE", "ONE", "TWO", "BBBB"]);
    let out = carry_out(&mut plan, &PlanCommand::Remove(one), &NOWHERE).unwrap();
    assert!(out.plan_changed);
    assert_eq!(idents(plan.plan()), ["AAAA", "TWO", "BBBB"]);
}

#[test]
fn crew_hold_at_origin_cascades_and_stored_plan_omits_it() {
    let mut plan = small();
    let origin = id(&plan, 0);
    let out = carry_out(
        &mut plan,
        &PlanCommand::HoldAtLeg {
            leg: origin,
            hold: spec(90.0, Side::Right, 4.0),
        },
        &NOWHERE,
    )
    .unwrap();
    assert!(out.plan_changed);
    assert_eq!(idents(plan.plan()), ["AAAA", "AAAA", "ONE", "TWO", "BBBB"]);

    // StoredPlan omits crew hold so restore does not create a duplicate fix.
    let mut stored = StoredPlan::<12>::new();
    plan.plan().store(&mut stored);
    let mut restored = crate::Plan::<12>::new(RULES);
    let mut numbers = Numbers::of(UnitNumber::ONLY);
    restored.restore(&stored, &mut numbers).unwrap();
    assert_eq!(idents(&restored), ["AAAA", "ONE", "TWO", "BBBB"]);

    // Invert drops crew holds cleanly.
    let mut inverted = plan.clone();
    let out = carry_out(&mut inverted, &PlanCommand::Invert, &NOWHERE).unwrap();
    assert!(out.plan_changed);
    assert_eq!(idents(inverted.plan()), ["BBBB", "TWO", "ONE", "AAAA"]);

    // Removing Origin cascades removal of its attached crew hold in Enroute.
    let out = carry_out(&mut plan, &PlanCommand::Remove(origin), &NOWHERE).unwrap();
    assert!(out.plan_changed);
    assert_eq!(idents(plan.plan()), ["ONE", "TWO", "BBBB"]);
}

#[test]
fn hold_at_present_position_holds_immediately_and_exits() {
    let mut plan = small();
    let ppos = LatLon::new(1.2, 0.3);
    let hold = spec(270.0, Side::Right, 4.0);
    let out = carry_out(
        &mut plan,
        &PlanCommand::HoldAtPresentPosition { hold },
        &Here { at: Some(ppos) },
    )
    .unwrap();
    assert!(!out.plan_changed && out.active_changed);
    assert_eq!(plan.active_place(), None);
    let pt = plan.active().unwrap().leg().point().unwrap();
    assert_eq!(pt.ident.as_str(), "PPOS");
    assert_eq!(pt.kind, PointKind::User);
    assert_eq!(pt.at, ppos);

    let mut flight = Flight::new(plan, ppos.lat_deg, ppos.lon_deg, 270.0);
    flight.fly(STEP_NM);
    assert_eq!(flight.plan.waits(), Some(Waits::Holding));
    let active = flight.plan.active_hold().unwrap();
    assert!(active.is_crew_hold);
    assert_eq!(active.ident.as_str(), "PPOS");

    flight.fly(8.0);
    assert_eq!(flight.plan.waits(), Some(Waits::Holding));
    flight.command(&PlanCommand::GoOn);
    flight.fly(STEP_NM);
    assert_eq!(flight.plan.waits(), None);
}

#[test]
fn direct_to_hold_in_plan_by_id_and_by_point() {
    let mut plan = small();
    let one = id(&plan, 1);
    let hold = spec(0.0, Side::Right, 4.0);
    let start = LatLon::new(0.85, 0.05);
    let out = carry_out(
        &mut plan,
        &PlanCommand::DirectToHold {
            leg: Some(one),
            point: fix("IGNORED", 9.0),
            hold,
        },
        &Here { at: Some(start) },
    )
    .unwrap();
    assert!(out.plan_changed && out.active_changed);
    assert_eq!(idents(plan.plan()), ["AAAA", "ONE", "ONE", "TWO", "BBBB"]);

    let mut flight = Flight::new(plan, start.lat_deg, start.lon_deg, 340.0);
    for _ in 0..800 {
        flight.fly(STEP_NM);
        if flight.plan.waits() == Some(Waits::Holding) {
            break;
        }
    }
    assert_eq!(flight.plan.waits(), Some(Waits::Holding));
    assert_eq!(flight.plan.active_hold().unwrap().ident.as_str(), "ONE");
    flight.command(&PlanCommand::GoOn);
    let mut reached_two = false;
    for _ in 0..1_500 {
        flight.fly(STEP_NM);
        if flight
            .plan
            .active()
            .and_then(|a| a.leg().point())
            .is_some_and(|p| p.ident.as_str() == "TWO")
        {
            reached_two = true;
            break;
        }
    }
    assert!(reached_two);

    let mut by_point = small();
    let near = LatLon::new(1.0, 0.0).moved(90.0, 0.01);
    let near_pt = NavPoint::new(Ident::new("ONE").unwrap(), PointKind::Fix, near);
    let out = carry_out(
        &mut by_point,
        &PlanCommand::DirectToHold {
            leg: None,
            point: near_pt,
            hold,
        },
        &Here { at: Some(start) },
    )
    .unwrap();
    assert!(out.plan_changed && out.active_changed);
    assert_eq!(
        idents(by_point.plan()),
        ["AAAA", "ONE", "ONE", "TWO", "BBBB"]
    );
}

#[test]
fn direct_to_hold_off_route_transitions_into_hold() {
    let mut plan = small();
    let off = point("OFFRT", PointKind::Fix, 1.5, 0.5);
    let start = LatLon::new(1.5, 0.45);
    let hold = spec(90.0, Side::Right, 4.0);
    let out = carry_out(
        &mut plan,
        &PlanCommand::DirectToHold {
            leg: None,
            point: off,
            hold,
        },
        &Here { at: Some(start) },
    )
    .unwrap();
    assert!(!out.plan_changed && out.active_changed);
    assert_eq!(plan.plan().legs().len(), 4);
    assert_eq!(plan.active_hold(), None);

    let mut flight = Flight::new(plan, start.lat_deg, start.lon_deg, 90.0);
    let mut saw_transition = false;
    for _ in 0..400 {
        if flight.step().active_changed {
            saw_transition = true;
        }
        flight.fly(STEP_NM);
        if flight.plan.waits() == Some(Waits::Holding) {
            break;
        }
    }
    assert!(saw_transition || flight.plan.waits() == Some(Waits::Holding));
    assert_eq!(flight.plan.waits(), Some(Waits::Holding));
    let active = flight.plan.active_hold().unwrap();
    assert!(active.is_crew_hold);
    assert_eq!(active.ident.as_str(), "OFFRT");

    flight.command(&PlanCommand::GoOn);
    flight.fly(STEP_NM);
    assert_eq!(flight.plan.waits(), None);
}
