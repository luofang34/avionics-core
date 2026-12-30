// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Tests of the legs, their lines and an aircraft that flies them.

mod arcs;
mod beside;
mod climbs;
mod codes;
mod flights;
mod geometry;
mod holds;
mod intercepts;
mod kept;
mod limits;
mod missed;
mod reversals;
mod room;
mod rows;
mod second_opinion;
mod sound;
mod stations;

use crate::earth::{LatLon, wrap_180};
use crate::memory::Ident;

use super::trial::{MOST_BANK_DEG, Tour, Trial};
use super::{Begin, Fix, Leg, Pace, Row, Segment, Steer, Turning, Wind};

/// How turns are planned in these tests.
const TURNING: Turning = Turning {
    bank_deg: 15.0,
    steep_deg: 30.0,
    margin_deg: 3.0,
    most_deg: 120.0,
    most_nm: 5.0,
    join_deg: 45.0,
};
/// Calm air, a wind across and one along: from the west and from the north.
const WINDS: [Wind; 3] = [
    Wind {
        from_deg: 0.0,
        kt: 0.0,
    },
    Wind {
        from_deg: 270.0,
        kt: 30.0,
    },
    Wind {
        from_deg: 350.0,
        kt: 30.0,
    },
];
/// The speeds legs are flown at, knots.
const SPEEDS_KT: [f64; 2] = [90.0, 140.0];
/// Places where courses are awkward: far north, across the date line, across the equator.
const PLACES: [LatLon; 4] = [
    LatLon::new(39.0, -76.0),
    LatLon::new(70.0, -150.0),
    LatLon::new(52.0, 179.95),
    LatLon::new(-0.05, 20.0),
];

fn fix(ident: &str, at: LatLon) -> Fix {
    Fix {
        ident: Ident::new(ident).expect("a short identifier"),
        at,
    }
}

const fn pace(airspeed_kt: f64) -> Pace {
    Pace {
        airspeed_kt,
        wind: WINDS[0],
        climb_ft_nm: 300.0,
        limit_deg: MOST_BANK_DEG,
        turning: TURNING,
    }
}

/// The greatest gap between two pieces, nautical miles, and the greatest change of course
/// from one to the next, degrees.
fn breaks(begin: &Begin, segments: &[Segment]) -> (f64, f64) {
    let (mut at, mut course_deg) = (begin.at, begin.course_deg);
    let (mut gap, mut kink) = (0.0_f64, 0.0_f64);
    for segment in segments {
        gap = gap.max(at.distance_nm(segment.start()));
        kink = kink.max(wrap_180(segment.course_at(0.0) - course_deg).abs());
        (at, course_deg) = (segment.end(), segment.end_course_deg());
    }
    (gap, kink)
}

/// The pieces of the longest leg, as [`MOST_PIECES`](super::MOST_PIECES) counts them.
const LONGEST: usize = 12;

/// The row of `leg`, which has room for all of its pieces.
fn drawn(leg: &Leg, next: Option<&Leg>, begin: &Begin, pace: &Pace) -> Option<Row> {
    let row = Row::of(leg, next, begin, pace).expect("room for its pieces")?;
    assert!(row.segments.len() <= LONGEST, "{:?}", row.segments);
    Some(row)
}

/// The rows of `legs`, one after the other.
fn rows(legs: &[Leg], begin: Begin, pace: &Pace) -> std::vec::Vec<(Begin, Row)> {
    let mut begin = begin;
    let mut rows = std::vec::Vec::new();
    for (index, leg) in legs.iter().enumerate() {
        let row = drawn(leg, legs.get(index + 1), &begin, pace).expect("a line");
        let next = row.next;
        rows.push((begin, row));
        begin = next;
    }
    rows
}

/// What a flight along some legs was like.
#[derive(Debug, Default)]
struct Flight {
    /// The farthest off the line, nautical miles, once it had first been met.
    off_nm: f64,
    /// The steepest bank, degrees.
    bank_deg: f64,
    /// Where each leg was begun, and the seconds after the start.
    begun: std::vec::Vec<(usize, LatLon, f64)>,
    /// Where the aircraft came closest to `near`, nautical miles.
    closest_nm: f64,
}

/// Flies `legs` to the end of the last one.
fn fly(legs: &[Leg], mut aircraft: Trial, near: LatLon) -> Flight {
    const DT_S: f64 = 0.25;
    let start = aircraft.moving(TURNING);
    let mut flown = Tour::from_here(legs, 0, &start).expect("a leg");
    let mut flight = Flight {
        closest_nm: f64::INFINITY,
        ..Flight::default()
    };
    let mut time_s = 0.0;
    loop {
        flown.step(legs, &aircraft.moving(TURNING));
        if flight
            .begun
            .last()
            .is_none_or(|(leg, ..)| *leg != flown.leg())
        {
            flight.begun.push((flown.leg(), aircraft.at, time_s));
        }
        let last = flown.leg() + 1 == legs.len();
        if last && !flown.row().open && flown.to_go_nm(aircraft.at) <= 0.0 {
            return flight;
        }
        let steer = flown.steer(legs, aircraft.at).expect("something to follow");
        if let Steer::Along(located) = steer {
            flight.off_nm = flight.off_nm.max(located.across_nm.abs());
        }
        flight.closest_nm = flight.closest_nm.min(aircraft.at.distance_nm(near));
        aircraft.steer(steer, DT_S);
        flight.bank_deg = flight.bank_deg.max(aircraft.bank_deg.abs());
        time_s += DT_S;
        assert!(time_s < 7_200.0, "leg {} has no end", flown.leg());
    }
}
