// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When there is no path to follow.

use avionics_base::legs::Code;

use super::*;
use crate::navigation::tests::underway::waits::{coded, departure};
use crate::navigation::tests::underway::{Flight, with_approach};
use crate::plan::tests::leg;

fn why(flown: &Small, aircraft: &Aircraft) -> Option<NoDescent> {
    path().step(flown, aircraft, wanted).err()
}

#[test]
fn without_a_leg_or_an_altitude_ahead_there_is_none() {
    let here = aircraft(0.5, 8_000.0);
    let mut still = small();
    set(&mut still, 2, 3_000.0);
    assert_eq!(why(&still, &here), Some(NoDescent::NoCrossing));
    assert_eq!(why(&north(&[]), &here), Some(NoDescent::NoCrossing));
    let mut behind = north(&[(1, 3_000.0)]);
    activate(&mut behind, 2, NOWHERE);
    assert_eq!(why(&behind, &here), Some(NoDescent::Passed));
}

/// Each value that is lost takes the path with it, and gives it back.
#[test]
fn what_is_not_known_is_told_and_nothing_is_reckoned_from_it() {
    let flown = to_two(&[(2, 3_000.0)]);
    let here = aircraft(2.0 - 10.0 / degree_nm(), 5_600.0);
    let nowhere = Aircraft { at: None, ..here };
    let mut path = path();
    let mut has_begun = |aircraft: &Aircraft| {
        let descent = path.step(&flown, aircraft, wanted);
        descent.map(|descent| descent.has_begun)
    };
    let lower = Aircraft {
        altitude_ft: Some(5_700.0),
        ..here
    };
    assert_eq!(has_begun(&lower), Ok(true));
    assert_eq!(has_begun(&nowhere), Err(NoDescent::NoPlace));
    for altitude_ft in [None, Some(f64::NAN)] {
        let blind = Aircraft {
            altitude_ft,
            ..here
        };
        assert_eq!(has_begun(&blind), Err(NoDescent::NoAltitude));
    }
    // The descent goes on from where it was.
    assert_eq!(has_begun(&here), Ok(true));
}

#[test]
fn a_plan_that_is_stopped_leads_nowhere_down() {
    let mut flown = north(&[(2, 3_000.0)]);
    let here = Here { at: at(0.5).at };
    let _done = carry_out(&mut flown, &PlanCommand::Stop, &here).unwrap();
    let aircraft = aircraft(0.5, 8_000.0);
    assert_eq!(why(&flown, &aircraft), Some(NoDescent::Suspended));
    let _done = carry_out(&mut flown, &PlanCommand::GoOn, &here).unwrap();
    assert_eq!(why(&flown, &aircraft), None);
}

/// The leg that is flown, or one that comes later. It is told which.
#[test]
fn a_leg_of_unknown_length_before_the_altitude_leaves_no_path() {
    for code in [Code::Va, Code::Vi, Code::Vm, Code::Hm, Code::Pi] {
        let legs = [leg("NEAR", 0.1), coded(code, "HERE"), leg("THERE", 0.5)];
        let mut flight = departure(&legs);
        set(&mut flight.plan, 3, 2_000.0);
        let gap = Some(NoDescent::Gap(id(&flight.plan, 2)));
        let here = aircraft(0.05, 8_000.0);
        assert_eq!(why(&flight.plan, &here), gap, "{code:?}");
        activate(&mut flight.plan, 2, Here { at: at(0.05).at });
        let _outcome = flight.step();
        assert_eq!(why(&flight.plan, &here), gap, "{code:?}");
        // One before it is reached all the same.
        activate(&mut flight.plan, 1, Here { at: at(0.05).at });
        set(&mut flight.plan, 1, 7_500.0);
        assert_eq!(why(&flight.plan, &here), None, "{code:?}");
    }
}

/// It ends at the runway, and the crew says whether it goes on from there.
#[test]
fn there_is_none_at_the_missed_approach_point() {
    let mut plan = with_approach(crate::plan::tests::RULES);
    activate(&mut plan, 5, NOWHERE);
    set(&mut plan, 5, 2_000.0);
    let mut flight = Flight::new(plan, 3.95, 0.0, 0.0);
    let here = |flight: &Flight| Aircraft {
        at: Some(flight.at),
        ..aircraft(0.0, 2_100.0)
    };
    assert_eq!(why(&flight.plan, &here(&flight)), None);
    flight.fly(6.0);
    assert_eq!(
        why(&flight.plan, &here(&flight)),
        Some(NoDescent::Suspended)
    );
}

/// While it is flown the hold waits for the crew, and the plan is stopped with it.
#[test]
fn there_is_none_in_a_hold() {
    let hold = coded(Code::Hm, "HOLDS");
    let mut flight = departure(&[leg("HOLDS", 0.2), hold, leg("BEHIND", 0.5)]);
    set(&mut flight.plan, 3, 2_000.0);
    flight.fly(20.0);
    let here = Aircraft {
        at: Some(flight.at),
        ..aircraft(0.0, 8_000.0)
    };
    assert_eq!(why(&flight.plan, &here), Some(NoDescent::Suspended));
}
