// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Headings of real procedures flown to the line of the leg behind them, or past it.

use avionics_base::earth::LatLon;
use avionics_base::legs::trial::{Tour, Trial};
use avionics_base::legs::{Leg, Path, Turning, Wind};

use super::{Approach, from, legs};

const TURNING: Turning = Turning {
    bank_deg: 15.0,
    steep_deg: 30.0,
    margin_deg: 3.0,
    most_deg: 120.0,
    most_nm: f64::INFINITY,
    join_deg: 45.0,
};
const CALM: Wind = Wind {
    from_deg: 0.0,
    kt: 0.0,
};
const WEST_20: Wind = Wind {
    from_deg: 270.0,
    kt: 20.0,
};
const DT_S: f64 = 0.25;

/// What became of a heading and the line of the leg behind it.
#[derive(Debug)]
struct Met {
    /// The way was drawn past the line.
    missed: bool,
    /// Where the aircraft came to that line, nautical miles before its fix.
    before_nm: f64,
    /// How far it went off the line from there to the fix, nautical miles.
    off_nm: f64,
}

/// Flies the legs from the fix `ident` on, down to the end of the leg behind the heading.
fn fly(legs: &[Leg], ident: &str, airspeed_kt: f64, wind: Wind) -> Met {
    let start = legs
        .iter()
        .rposition(|leg| leg.fix().is_some_and(|fix| fix.ident == ident))
        .expect("it has the fix");
    let heading = legs[start..]
        .iter()
        .position(|leg| matches!(leg.path(), Path::Heading { .. }))
        .expect("it has a heading")
        + start;
    let behind = &legs[heading + 1];
    let Path::Heading { deg: heading_deg } = *legs[heading].path() else {
        panic!("not a heading: {:?}", legs[heading]);
    };
    let Path::Course { deg: line_deg, .. } = *behind.path() else {
        panic!("not a course: {behind:?}");
    };
    let at = behind.fix().expect("it ends at a fix").at;
    let across_nm = |place: LatLon| place.about(at, line_deg).across_nm;

    let to = legs[start].fix().expect("a fix").at;
    let mut fixes_before = legs[..start].iter().rev().filter_map(Leg::fix);
    let begun = fixes_before
        .next()
        .map_or_else(|| to.moved(heading_deg + 180.0, 3.0), |fix| fix.at);
    let mut aircraft = Trial::new(begun, begun.course_deg(to), airspeed_kt, wind);
    let mut tour = Tour::from_here(legs, start, &aircraft.moving(TURNING)).expect("a line");
    let mut met = Met {
        missed: false,
        before_nm: f64::NAN,
        off_nm: 0.0,
    };
    for _ in 0..20_000 {
        tour.step(legs, &aircraft.moving(TURNING));
        if tour.leg() == heading {
            met.missed = tour.row().missed;
        } else if tour.leg() > heading + 1 {
            return met;
        } else if tour.leg() > heading {
            let off_nm = across_nm(aircraft.at).abs();
            if met.before_nm.is_nan() && off_nm < 0.05 {
                met.before_nm = -aircraft.at.about(at, line_deg).along_nm;
            }
            if !met.before_nm.is_nan() {
                met.off_nm = met.off_nm.max(off_nm);
            }
        }
        assert!(!tour.waits_for_crew(legs), "{met:?}");
        let steer = tour.steer(legs, aircraft.at).expect("something to follow");
        aircraft.steer(steer, DT_S);
    }
    panic!("the leg behind the heading has no end: {met:?}");
}

#[test]
fn a_heading_that_leads_past_a_radial_gives_way_to_it_before_the_station() {
    // Right to 350 degrees, and to the station on its radial 160.
    let legs = legs("KMFR", Approach, "I14", from("SAMIE"));
    for wind in [CALM, WEST_20] {
        let met = fly(&legs, "JILOK", 90.0, wind);
        assert!(met.missed && met.before_nm > 1.0, "{wind:?}: {met:?}");
        assert!(met.off_nm < 0.06, "{wind:?}: {met:?}");
    }
    let legs = super::legs("KBWI", Approach, "I15L", from("KRENE"));
    let met = fly(&legs, "RW15L", 90.0, CALM);
    assert!(met.missed && met.before_nm > 1.0, "{met:?}");
}

#[test]
fn a_heading_that_leads_to_the_line_meets_it_as_published() {
    let legs = legs("KILG", Approach, "I01", from("BLARE"));
    for (airspeed_kt, wind) in [(90.0, CALM), (90.0, WEST_20), (140.0, CALM)] {
        let met = fly(&legs[..4], "BLARE", airspeed_kt, wind);
        assert!(!met.missed && met.off_nm < 0.06, "{wind:?}: {met:?}");
    }
}
