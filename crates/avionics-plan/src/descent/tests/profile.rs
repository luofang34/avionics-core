// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The path at each leg, wherever the aircraft is.

use avionics_base::legs::Code;
use avionics_base::navdata::ProcedureKind;

use super::*;
use crate::Part;
use crate::navigation::tests::underway::waits::{coded, departure};
use crate::plan::tests::{approach_legs, leg, procedure};

fn ends(flown: &Small) -> Vec<AtEnd> {
    path().profile(flown, wanted).ends().collect()
}

fn unfit(ft: f64, why: Unfit) -> AtEnd {
    AtEnd::Unfit { ft, why }
}

fn crossing(end: AtEnd) -> (f64, f64) {
    let crossing = end.crossing().unwrap();
    (crossing.ft, crossing.angle_deg)
}

fn angle_of(feet: f64, nm: f64) -> f64 {
    (feet / (nm * FEET_PER_NM)).atan().to_degrees()
}

#[test]
fn two_altitudes_near_each_other_are_joined_by_a_line() {
    // One degree is 60 miles, and 2.5 degrees are 15,900 ft in that.
    let ends = ends(&north(&[(1, 30_000.0), (2, 3_000.0)]));
    let (ft, angle_deg) = crossing(ends[2]);
    assert_eq!(ft, 3_000.0);
    assert!((angle_deg - angle_of(27_000.0, degree_nm())).abs() < 0.001);
    assert_eq!(crossing(ends[1]), (30_000.0, 2.5));
}

#[test]
fn a_path_never_climbs_and_is_never_too_steep() {
    let climbs = ends(&north(&[(1, 3_000.0), (2, 5_000.0), (3, 2_000.0)]));
    assert_eq!(climbs[2], unfit(5_000.0, Unfit::Climbs));
    assert_eq!(crossing(climbs[3]), (2_000.0, 2.5));
    // Six degrees are 38,300 ft in 60 miles.
    let steep = ends(&north(&[(1, 52_000.0), (2, 5_000.0), (3, 2_000.0)]));
    assert_eq!(steep[2], unfit(5_000.0, Unfit::TooSteep));
    // The next one is judged from the last that can be used, and over all of the way from there.
    let angle_deg = angle_of(50_000.0, 3.0 * degree_nm());
    assert!((crossing(steep[3]).1 - angle_deg).abs() < 0.001);
    // The same altitude again is level.
    let level = ends(&north(&[(1, 3_000.0), (2, 3_000.0)]));
    assert_eq!(crossing(level[2]), (3_000.0, 2.5));
}

#[test]
fn between_two_altitudes_the_path_is_told_and_is_never_above_the_first() {
    let told = ends(&north(&[(1, 9_000.0), (3, 1_000.0)]));
    assert_eq!(
        told[0],
        AtEnd::Between(9_000.0 + degree_nm() * feet_per_nm(2.5))
    );
    // Two degrees before the last the path alone would be at 32,900 ft.
    assert_eq!(told[2], AtEnd::Between(9_000.0));
    let told = ends(&north(&[(1, 45_000.0), (3, 1_000.0)]));
    let AtEnd::Between(ft) = told[2] else {
        panic!("{told:?}");
    };
    near(
        ft / 10.0,
        (1_000.0 + 2.0 * degree_nm() * USUAL_FT_NM) / 10.0,
    );
    // Behind the last one there is nothing to come down to.
    let told = ends(&north(&[(1, 9_000.0)]));
    assert_eq!(told[2..], [AtEnd::Nothing; 2]);
}

/// The crew goes up on a departure, and comes down from the height it flies at.
#[test]
fn a_departure_does_not_bind_what_follows_it() {
    let mut flown = small();
    let legs = [leg("DEPA", 0.2), leg("DEPB", 0.3)];
    let departure = procedure(ProcedureKind::Departure, "AAAA", "DEPA1.36");
    flown.load(NOWHERE, departure, None, &legs).unwrap();
    for (place, ft) in [(1, 3_000.0), (2, 5_000.0), (3, 9_000.0), (4, 9_500.0)] {
        set(&mut flown, place, ft);
    }
    let ends = ends(&flown);
    assert_eq!(crossing(ends[1]).0, 3_000.0);
    assert_eq!(ends[2], unfit(5_000.0, Unfit::Climbs));
    assert_eq!(crossing(ends[3]).0, 9_000.0);
    assert_eq!(ends[4], unfit(9_500.0, Unfit::Climbs));
}

#[test]
fn no_path_leads_along_a_missed_approach_or_round_a_hold() {
    let mut flown = small();
    let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
    let mut legs = approach_legs();
    for leg in &mut legs {
        leg.leg.altitude = Some(At(2_000.0));
    }
    flown.load(NOWHERE, approach, None, &legs).unwrap();
    let ends = ends(&flown);
    let crossings = ends.iter().filter(|end| end.crossing().is_some());
    assert_eq!(crossings.count(), 3);
    assert_eq!(ends[ends.len() - 2..], [AtEnd::Nothing; 2]);
}

/// The altitude of a hold is that at which it is flown, and that of the origin is where the climb begins.
#[test]
fn neither_a_hold_nor_the_origin_is_a_crossing() {
    let legs = [
        leg("HOLDS", 0.2),
        coded(Code::Hm, "HOLDS"),
        leg("BEHIND", 0.5),
    ];
    let flown = departure(&legs).plan;
    let ft = |leg: &PlanLeg| match (leg.part(), leg.is_hold()) {
        (Part::Origin, _) => 500.0,
        (_, true) => 4_000.0,
        _ => 6_000.0,
    };
    let profile = path().profile(&flown, |leg| Some(ft(leg)));
    let ends: Vec<_> = profile.ends().map(AtEnd::crossing).collect();
    let six = Some(6_000.0);
    let ft: Vec<_> = ends.iter().map(|end| end.map(|end| end.ft)).collect();
    assert_eq!(ft, [None, six, None, six]);
}

/// Nobody knows how far the wind carries it, or how long the hold is flown. No path is told before
/// that, and none leads from the altitude there.
#[test]
fn a_leg_of_unknown_length_parts_the_path() {
    for code in [Code::Va, Code::Vi, Code::Hm, Code::Pi] {
        let legs = [leg("NEAR", 0.1), coded(code, "HERE"), leg("THERE", 0.5)];
        let mut flown = departure(&legs).plan;
        for (place, ft) in [(1, 40_000.0), (3, 2_000.0)] {
            set(&mut flown, place, ft);
        }
        let ends = ends(&flown);
        assert_eq!(crossing(ends[1]), (40_000.0, 2.5));
        // With a known way this would be too steep.
        assert_eq!(crossing(ends[3]), (2_000.0, 2.5));
        assert!(matches!(ends[0], AtEnd::Between(_)));
        let mut alone = departure(&legs).plan;
        set(&mut alone, 3, 2_000.0);
        let told: Vec<_> = path().profile(&alone, wanted).ends().collect();
        assert_eq!(told[..2], [AtEnd::Nothing; 2], "{code:?}");
    }
}

#[test]
fn an_altitude_that_is_no_number_is_none() {
    let flown = north(&[(2, 3_000.0)]);
    for ft in [f64::NAN, f64::INFINITY] {
        let profile = path().profile(&flown, |_| Some(ft));
        assert!(profile.ends().all(|end| end == AtEnd::Nothing));
        assert_eq!(profile.active(), None);
    }
}
