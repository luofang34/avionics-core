// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What lies behind, or was left out, does not bind the way down to what is ahead.

use avionics_base::legs::Code;
use avionics_base::navdata::{PointKind, ProcedureKind};

use super::*;
use crate::navigation::tests::underway::waits::{coded, departure};
use crate::navigation::tests::underway::with_approach;
use crate::plan::tests::{approach_legs, leg, point, procedure};
use crate::{Direct, MissedApproach, PlanRules};

const DIRECT: Direct = Direct::STRAIGHT;

fn direct_to(flown: &mut Small, place: usize, lat_deg: f64) {
    let leg = id(flown, place);
    let direct = DIRECT;
    let command = PlanCommand::DirectTo { leg, direct };
    let _done = carry_out(flown, &command, &at(lat_deg)).unwrap();
}

fn end(flown: &Small, place: usize) -> AtEnd {
    path().profile(flown, wanted).ends().nth(place).unwrap()
}

/// Lower than the first one ahead, or so high that the line from there is steeper than the usual path or than
/// any may be.
#[test]
fn what_is_left_out_by_flying_direct_counts_no_more() {
    let here = aircraft(0.5, 12_000.0);
    for (one, two) in [(3_000.0, 5_000.0), (30_000.0, 3_000.0), (45_000.0, 3_000.0)] {
        let mut flown = north(&[(1, one), (2, two), (3, 2_000.0)]);
        direct_to(&mut flown, 2, 0.5);
        let mut path = path();
        let descent = path.step(&flown, &here, wanted).unwrap();
        let to = id(&flown, 2);
        let (ft, angle_deg) = (two, 2.5);
        assert_eq!(
            descent.crossing,
            Crossing {
                leg: to,
                ft,
                angle_deg
            }
        );
        assert_eq!(descent.next.unwrap().leg, id(&flown, 3));
        path.choose_angle(to, 3.0).unwrap();
        let descent = path.step(&flown, &here, wanted).unwrap();
        assert_eq!(descent.crossing.angle_deg, 3.0);
    }
}

/// Whether the aircraft can come down to the first one ahead does not depend on what it has passed.
#[test]
fn an_altitude_that_was_unfit_counts_once_the_one_before_it_is_behind() {
    for (one, two, why) in [
        (3_000.0, 5_000.0, Unfit::Climbs),
        (45_000.0, 3_000.0, Unfit::TooSteep),
    ] {
        let mut flown = north(&[(1, one), (2, two)]);
        assert_eq!(end(&flown, 2), AtEnd::Unfit { ft: two, why });
        activate(&mut flown, 2, NOWHERE);
        let descent = path()
            .step(&flown, &aircraft(1.5, 9_000.0), wanted)
            .unwrap();
        assert_eq!(
            (descent.crossing.ft, descent.crossing.angle_deg),
            (two, 2.5)
        );
        // The one that it was before still has its own.
        assert!(end(&flown, 1).crossing().is_some());
    }
}

/// So does the path to a leg that leads straight to its fix from wherever the one before it ends.
#[test]
fn the_line_from_the_crossing_before_stays_when_that_is_passed() {
    for code in [Code::Tf, Code::Cf, Code::Df] {
        let legs = [leg("FIRST", 0.1), coded(code, "SECOND")];
        let mut plan = departure(&legs).plan;
        set(&mut plan, 1, 4_000.0);
        set(&mut plan, 2, 2_000.0);
        let line = angle_deg(2_000.0, 0.1 * degree_nm());
        assert!(line > 3.0);
        let mut path = path();
        for (place, lat_deg) in [(1, 0.05), (2, 0.12)] {
            activate(&mut plan, place, NOWHERE);
            let descent = path.step(&plan, &aircraft(lat_deg, 4_000.0), wanted);
            let descent = descent.unwrap();
            let second = descent.next.unwrap_or(descent.crossing);
            assert_eq!(second.leg, id(&plan, 2));
            near(second.angle_deg * 100.0, line * 100.0);
        }
    }
}

/// A point without an altitude is passed no higher than the crossing before it, and that crossing says nothing
/// when it is lower than what comes.
#[test]
fn between_two_altitudes_the_path_is_bound_by_the_one_behind_only_from_above() {
    for (one, three, want) in [(9_000.0, 3_000.0, Some(9_000.0)), (3_000.0, 5_000.0, None)] {
        let mut flown = north(&[(1, one), (3, three)]);
        activate(&mut flown, 2, NOWHERE);
        let AtEnd::Between(ft) = end(&flown, 2) else {
            panic!("no path over it");
        };
        let free = three + 2.0 * degree_nm() * USUAL_FT_NM;
        near(ft / 10.0, want.unwrap_or(free) / 10.0);
    }
}

/// The altitudes of the flight to the first one were crossed long ago.
#[test]
fn a_second_approach_begins_anew_behind_the_missed_one() {
    for (missed_approach, stay) in [
        (MissedApproach::GoesWithIt, 0),
        (MissedApproach::StaysWhileFlown, 2),
    ] {
        let rules = PlanRules {
            missed_approach,
            ..crate::plan::tests::RULES
        };
        let mut plan = with_approach(rules);
        set(&mut plan, 2, 3_000.0);
        activate(&mut plan, 6, NOWHERE);
        let mut legs = approach_legs();
        legs[0].leg.altitude = Some(At(4_000.0));
        legs[1].leg.altitude = Some(At(500.0));
        let approach = procedure(ProcedureKind::Approach, "BBBB", "R36");
        plan.load(at(4.2), approach, None, &legs).unwrap();
        let first = 3 + stay;
        // Elsewhere too the missed approach stands between the two.
        if stay > 0 {
            let mut elsewhere = plan.clone();
            let point = point("ELSE", PointKind::Fix, 4.0, 0.5);
            let direct = DIRECT;
            let command = PlanCommand::DirectToPoint { point, direct };
            let _done = carry_out(&mut elsewhere, &command, &at(4.2)).unwrap();
            assert!(end(&elsewhere, first).crossing().is_some());
        }
        activate(&mut plan, first, at(3.4));
        let descent = path().step(&plan, &aircraft(3.4, 6_000.0), wanted).unwrap();
        assert_eq!(
            descent.crossing.leg,
            id(&plan, first),
            "{missed_approach:?}"
        );
        assert_eq!(descent.crossing.ft, 4_000.0);
        assert_eq!(descent.next.unwrap().ft, 500.0);
    }
}

/// The fix is come down to. How often the aircraft goes round there nobody knows, so nothing leads farther.
#[test]
fn a_hold_whose_fix_is_flown_direct_to_ends_the_way() {
    for code in [Code::Hm, Code::Hf, Code::Ha] {
        let legs = [leg("NEAR", 0.1), coded(code, "HOLDS"), leg("BEHIND", 0.5)];
        let mut flown = departure(&legs).plan;
        set(&mut flown, 3, 2_000.0);
        let hold = id(&flown, 2);
        direct_to(&mut flown, 2, 0.05);
        let here = aircraft(0.05, 8_000.0);
        let gap = Err(NoDescent::Gap(hold));
        assert_eq!(path().step(&flown, &here, wanted), gap, "{code:?}");
        assert_eq!(end(&flown, 2), AtEnd::Nothing);
        set(&mut flown, 2, 7_000.0);
        let descent = path().step(&flown, &here, wanted).unwrap();
        // The one that follows is that behind the hold, and not the same again.
        let next = descent.next.unwrap().leg;
        assert_eq!((descent.crossing.leg, next), (hold, id(&flown, 3)));
        // The way in the hold is unknown, so the next path keeps its usual angle.
        assert_eq!(end(&flown, 3).crossing().unwrap().angle_deg, 2.5);
    }
}
