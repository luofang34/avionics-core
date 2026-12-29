// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use std::vec::Vec;

use avionics_base::command::carry_out;
use avionics_base::navdata::AltitudeLimit::{self, At};

use super::*;
use crate::navigation::tests::{NOWHERE, Small, activate, at, degree_nm, id, small};
use crate::{CrewAltitude, PlanCommand};

mod before;
mod behind;
mod chosen;
mod flight;
mod none;
mod profile;

const RULES: DescentRules = DescentRules {
    usual_deg: 2.5,
    steepest_deg: 6.0,
    fastest_fpm: 4_000.0,
    above_steepest_ft: 250.0,
    begins_again_s: 60.0,
};

/// A path of the usual angle goes down so many feet in a nautical mile.
const USUAL_FT_NM: f64 = 265.29;

/// Whatever is published counts as an altitude to cross at.
fn wanted(leg: &PlanLeg) -> Option<f64> {
    Some(match leg.altitude()? {
        At(ft) | AltitudeLimit::AtOrAbove(ft) | AltitudeLimit::AtOrBelow(ft) => ft,
        AltitudeLimit::Between(low, _) => low,
    })
}

fn set(flown: &mut Small, place: usize, ft: f64) {
    let altitude = CrewAltitude::Own(At(ft));
    let leg = id(flown, place);
    let command = PlanCommand::SetAltitude { leg, altitude };
    let _done = carry_out(flown, &command, &NOWHERE).unwrap();
}

/// From the equator to the north over points one, two and four degrees from it, with these
/// altitudes. The leg to the first of them is flown.
fn north(altitudes: &[(usize, f64)]) -> Small {
    let mut flown = small();
    for (place, ft) in altitudes {
        set(&mut flown, *place, *ft);
    }
    activate(&mut flown, 1, NOWHERE);
    flown
}

/// The same while the leg to the second point is flown.
fn to_two(altitudes: &[(usize, f64)]) -> Small {
    let mut flown = north(altitudes);
    activate(&mut flown, 2, NOWHERE);
    flown
}

/// At 120 knots, two miles in a minute.
fn aircraft(lat_deg: f64, altitude_ft: f64) -> Aircraft {
    Aircraft {
        at: at(lat_deg).at,
        altitude_ft: Some(altitude_ft),
        ground_kt: Some(120.0),
    }
}

fn path() -> DescentPath {
    DescentPath::new(RULES)
}

fn near(one: f64, other: f64) {
    assert!((one - other).abs() < 1.0, "{one} is not {other}");
}

#[test]
fn a_path_of_the_usual_angle_leads_down_to_the_first_altitude() {
    let flown = north(&[(2, 3_000.0)]);
    // A degree and a half before it, 5,000 ft above.
    let descent = path()
        .step(&flown, &aircraft(0.5, 8_000.0), wanted)
        .unwrap();
    let nm = 1.5 * degree_nm();
    let top_nm = nm - 5_000.0 / USUAL_FT_NM;
    assert_eq!(descent.crossing.leg, id(&flown, 2));
    assert_eq!(
        (descent.crossing.ft, descent.crossing.angle_deg),
        (3_000.0, 2.5)
    );
    near(descent.to_go_nm, nm);
    near(descent.to_go_s.unwrap(), nm * 30.0);
    near(descent.top_nm, top_nm);
    near(descent.top_s.unwrap(), top_nm * 30.0);
    near(descent.above_crossing_ft, 5_000.0);
    near(
        descent.above_path_ft / 10.0,
        (5_000.0 - nm * USUAL_FT_NM) / 10.0,
    );
    near(descent.path_fpm.unwrap(), 2.0 * USUAL_FT_NM);
    near(descent.needed_fpm.unwrap(), 5_000.0 / (nm / 2.0));
    let rest = (
        descent.next,
        descent.unable,
        descent.has_begun,
        descent.is_direct,
    );
    assert_eq!(rest, (None, None, false, false));
}

#[test]
fn behind_an_altitude_the_path_to_the_next_one_begins() {
    let flown = north(&[(1, 5_000.0), (2, 3_000.0), (3, 1_000.0)]);
    let mut path = path();
    let first = path.step(&flown, &aircraft(0.5, 9_000.0), wanted).unwrap();
    let to = |descent: &Descent| {
        (
            Some(descent.crossing.leg),
            descent.next.map(|next| next.leg),
        )
    };
    let [one, two, three] = [1, 2, 3].map(|place| Some(id(&flown, place)));
    assert_eq!(to(&first), (one, two));
    let mut flown = flown;
    activate(&mut flown, 2, NOWHERE);
    let level = path.step(&flown, &aircraft(1.0, 5_000.0), wanted).unwrap();
    assert_eq!(to(&level), (two, three));
    // It stays level until the usual angle leads down to the next.
    near(level.top_nm, degree_nm() - 2_000.0 / USUAL_FT_NM);
    assert!(!level.has_begun);
}

/// The altimeter setting, a gust and a level piece must not begin the descent anew.
#[test]
fn a_descent_that_has_begun_goes_on_until_its_top_is_well_ahead_again() {
    let flown = to_two(&[(2, 3_000.0)]);
    let mut path = path();
    // Ten miles before it the path is 2,653 ft higher.
    let here = |ft: f64| aircraft(2.0 - 10.0 / degree_nm(), 3_000.0 + ft);
    let mut begun = |ft: f64| {
        let descent = path.step(&flown, &here(ft), wanted).unwrap();
        (descent.has_begun, descent.top_s.unwrap() > 0.0)
    };
    assert_eq!(begun(2_600.0), (false, true));
    assert_eq!(begun(2_700.0), (true, false));
    assert_eq!(begun(2_600.0), (true, true));
    // Two miles, or a minute, are 531 ft.
    assert_eq!(begun(2_130.0), (true, true));
    assert_eq!(begun(2_110.0), (false, true));
    assert_eq!(begun(2_600.0), (false, true));
}

#[test]
fn without_a_speed_the_path_is_there_without_times_and_rates() {
    let flown = to_two(&[(2, 3_000.0)]);
    for ground_kt in [None, Some(0.0), Some(f64::NAN)] {
        let still = Aircraft {
            ground_kt,
            ..aircraft(1.5, 8_000.0)
        };
        let descent = path().step(&flown, &still, wanted).unwrap();
        assert_eq!((descent.to_go_s, descent.top_s), (None, None));
        assert_eq!((descent.path_fpm, descent.needed_fpm), (None, None));
        assert!(descent.above_path_ft.is_finite());
    }
}

#[test]
fn an_aircraft_below_the_altitude_needs_no_rate_and_the_top_is_at_the_crossing() {
    let flown = to_two(&[(2, 3_000.0)]);
    let descent = path()
        .step(&flown, &aircraft(1.5, 2_600.0), wanted)
        .unwrap();
    near(descent.above_crossing_ft, -400.0);
    assert_eq!(descent.needed_fpm, Some(0.0));
    near(descent.top_nm, descent.to_go_nm);
}

/// The way that is left goes to nothing there, and a rate would go beyond all bounds.
#[test]
fn in_the_last_second_no_rate_is_needed() {
    let flown = to_two(&[(2, 3_000.0)]);
    let before = |nm: f64| aircraft(2.0 - nm / degree_nm(), 3_010.0);
    let needed = |nm| path().step(&flown, &before(nm), wanted).unwrap().needed_fpm;
    assert_eq!(needed(0.01), None);
    assert!(needed(0.05).unwrap() < 600.0);
}

#[test]
fn one_that_cannot_be_reached_any_more_is_left_for_the_next() {
    let flown = to_two(&[(2, 3_000.0), (3, 1_000.0)]);
    let mut path = path();
    // The steepest path is 639 ft high for each mile, and 250 ft more are let pass.
    let here = |ft: f64| aircraft(2.0 - 5.0 / degree_nm(), 3_000.0 + ft);
    let mut goes = |ft: f64| {
        let descent = path.step(&flown, &here(ft), wanted).unwrap();
        (descent.crossing.leg, descent.unable)
    };
    let [two, three] = [2, 3].map(|place| id(&flown, place));
    assert_eq!(goes(3_430.0), (two, None));
    assert_eq!(goes(3_450.0), (three, Some(two)));
    // It is not taken up again until the steepest path is met, also when the altitude was lost.
    assert_eq!(goes(3_300.0), (three, Some(two)));
    let blind = Aircraft {
        altitude_ft: None,
        ..here(3_300.0)
    };
    assert_eq!(
        path.step(&flown, &blind, wanted),
        Err(NoDescent::NoAltitude)
    );
    let mut goes = |ft: f64| {
        let descent = path.step(&flown, &here(ft), wanted).unwrap();
        (descent.crossing.leg, descent.unable)
    };
    assert_eq!(goes(3_300.0), (three, Some(two)));
    assert_eq!(goes(3_190.0), (two, None));
    assert_eq!(goes(3_300.0), (two, None));
}

#[test]
fn the_last_one_that_cannot_be_reached_is_named() {
    let flown = to_two(&[(2, 3_000.0)]);
    let mut path = path();
    let here = |ft: f64| aircraft(2.0 - 5.0 / degree_nm(), 3_000.0 + ft);
    let mut why = |ft: f64| path.step(&flown, &here(ft), wanted).map(|_| ());
    let crossing = Crossing {
        leg: id(&flown, 2),
        ft: 3_000.0,
        angle_deg: 2.5,
    };
    assert_eq!(why(3_430.0), Ok(()));
    for ft in [3_450.0, 3_300.0] {
        assert_eq!(why(ft), Err(NoDescent::Unable(crossing)));
    }
    assert_eq!(why(3_190.0), Ok(()));
}

/// At 480 knots 4,000 ft in a minute are 500 ft for a mile, less than the steepest angle has.
#[test]
fn a_fast_aircraft_is_bound_by_the_rate() {
    let flown = to_two(&[(2, 3_000.0)]);
    let reaches = |ground_kt: f64, ft: f64| {
        let fast = Aircraft {
            ground_kt: Some(ground_kt),
            ..aircraft(2.0 - 5.0 / degree_nm(), 3_000.0 + ft)
        };
        path().step(&flown, &fast, wanted).is_ok()
    };
    assert!(reaches(480.0, 2_740.0) && !reaches(480.0, 2_760.0));
    assert!(reaches(300.0, 2_760.0));
}

/// Two that lie before the last one that was given up are given up with it.
#[test]
fn none_before_one_that_was_given_up_comes_back_by_itself() {
    let flown = north(&[(1, 5_000.0), (2, 4_900.0), (3, 1_000.0)]);
    let mut path = path();
    let mut goes = |lat_deg: f64, ft: f64| {
        let descent = path.step(&flown, &aircraft(lat_deg, ft), wanted).unwrap();
        descent.crossing.leg
    };
    let ids: Vec<_> = (0..4).map(|place| id(&flown, place)).collect();
    let nm = 1.0 / degree_nm();
    assert_eq!(goes(1.0 - nm, 45_000.0), ids[3]);
    // Within the 250 ft above the steepest path to the first.
    assert_eq!(goes(1.0 - nm, 5_000.0 + 800.0), ids[2]);
}
