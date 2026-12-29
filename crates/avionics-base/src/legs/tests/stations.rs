// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Legs that end at a distance or a bearing from a station, and legs of a given length.

use std::vec;
use std::vec::Vec;

use crate::earth::{LatLon, wrap_180, wrap_360};
use crate::legs::{Begin, Code, Given, Leg, Length, Segment, Side, Steer};

use super::{PLACES, SPEEDS_KT, TURNING, Tour, Trial, WINDS, breaks, drawn, fix, fly, pace, rows};

const COURSE_DEG: f64 = 40.0;

/// What ends a leg.
#[derive(Debug, Clone, Copy)]
enum Mark {
    Distance(f64),
    Bearing(f64),
}

/// A leg from `from` on `course_deg` that a mark from `station` ends, and one straight on.
fn legs(code: Code, course_deg: f64, from: LatLon, station: LatLon, mark: Mark) -> Vec<Leg> {
    let mut given = Given {
        fix: Some(fix("FROM", from)),
        course_deg: Some(course_deg),
        station: Some(station),
        ..Given::default()
    };
    match mark {
        Mark::Distance(nm) => given.length = Some(Length::Distance(nm)),
        Mark::Bearing(deg) => given.bearing_deg = Some(deg),
    }
    vec![
        Leg::coded(code, &given).expect("a leg"),
        Leg::direct(fix("TO", from.moved(COURSE_DEG, 30.0))),
    ]
}

/// How far `at` is from the mark, nautical miles.
fn miss_nm(at: LatLon, station: LatLon, mark: Mark) -> f64 {
    match mark {
        Mark::Distance(nm) => (station.distance_nm(at) - nm).abs(),
        Mark::Bearing(deg) => {
            let place = at.about(station, deg);
            assert!(place.along_nm > 0.0, "on the other side of the station");
            place.across_nm.abs()
        }
    }
}

/// Stations with what they are to end the leg at: away from one behind, towards one ahead,
/// past one, and over bearings from either side.
fn marks(from: LatLon) -> [(LatLon, Mark); 6] {
    let behind = from.moved(COURSE_DEG + 180.0, 3.0);
    let ahead = from.moved(COURSE_DEG, 15.0);
    let left = from.moved(COURSE_DEG, 6.0).moved(COURSE_DEG - 90.0, 4.0);
    let right = from.moved(COURSE_DEG, 6.0).moved(COURSE_DEG + 90.0, 4.0);
    [
        (behind, Mark::Distance(9.0)),
        (ahead, Mark::Distance(7.0)),
        (left, Mark::Distance(5.0)),
        (left, Mark::Bearing(COURSE_DEG + 90.0)),
        (right, Mark::Bearing(COURSE_DEG - 60.0)),
        (right, Mark::Bearing(COURSE_DEG - 120.0)),
    ]
}

const fn codes(mark: Mark) -> &'static [Code] {
    match mark {
        Mark::Distance(_) => &[Code::Cd, Code::Vd, Code::Fd],
        Mark::Bearing(_) => &[Code::Cr, Code::Vr],
    }
}

#[test]
fn a_leg_is_drawn_to_its_distance_or_its_bearing() {
    for from in PLACES {
        for (station, mark) in marks(from) {
            for code in codes(mark) {
                let legs = legs(*code, COURSE_DEG, from, station, mark);
                let begin = Begin::from(from, COURSE_DEG);
                let row = drawn(&legs[0], legs.get(1), &begin, &pace(90.0)).expect("a line");
                assert!(!row.open, "{code:?}");
                assert!(miss_nm(row.next.at, station, mark) < 2e-3, "{code:?}");
                // The first time it is met, and not the second.
                assert!(row.length_nm() < 11.0, "{code:?} {}", row.length_nm());
            }
        }
    }
}

#[test]
fn a_leg_is_flown_to_its_distance_or_its_bearing_in_wind() {
    let from = PLACES[0];
    for airspeed_kt in SPEEDS_KT {
        for wind in WINDS {
            for (station, mark) in marks(from) {
                for code in codes(mark) {
                    let aircraft = Trial::new(from, COURSE_DEG, airspeed_kt, wind);
                    // A heading that leads along the same course in this wind.
                    let deg = match code {
                        Code::Vd | Code::Vr => aircraft.heading_deg,
                        _ => COURSE_DEG,
                    };
                    let legs = legs(*code, deg, from, station, mark);
                    let flight = fly(&legs, aircraft, from);
                    let (leg, left_at, _) = flight.begun[1];
                    assert_eq!(leg, 1);
                    // No farther on than a step of the flight takes it.
                    let miss = miss_nm(left_at, station, mark);
                    assert!(miss < 0.015, "{code:?} {wind:?}: {miss}");
                }
            }
        }
    }
}

#[test]
fn a_distance_on_the_way_out_is_met_beyond_its_station() {
    let from = PLACES[0];
    // A runway with its localizer behind its far end, and a leg to 1.8 miles from that.
    let station = from.moved(COURSE_DEG, 2.1).moved(COURSE_DEG + 90.0, 0.05);
    for (outbound, along_nm) in [(true, 3.9), (false, 0.3)] {
        for airspeed_kt in SPEEDS_KT {
            for wind in WINDS {
                let given = Given {
                    course_deg: Some(COURSE_DEG),
                    length: Some(Length::Distance(1.8)),
                    station: Some(station),
                    outbound,
                    ..Given::default()
                };
                let legs = [
                    Leg::coded(Code::Cd, &given).expect("a leg"),
                    Leg::direct(fix("TO", from.moved(COURSE_DEG, 30.0))),
                ];
                let aircraft = Trial::new(from, COURSE_DEG, airspeed_kt, wind);
                let pace = aircraft.moving(TURNING).pace;
                let begin = Begin::from(from, COURSE_DEG);
                let row = drawn(&legs[0], legs.get(1), &begin, &pace).expect("a line");
                assert!(
                    (row.length_nm() - along_nm).abs() < 0.01,
                    "{}",
                    row.length_nm()
                );
                let (_, left_at, _) = fly(&legs, aircraft, from).begun[1];
                assert!((from.distance_nm(left_at) - along_nm).abs() < 0.02);
            }
        }
    }
}

#[test]
fn a_distance_on_the_way_out_is_met_by_hand_too() {
    let from = PLACES[0];
    let station = from.moved(COURSE_DEG, 2.1);
    let mut given = Given {
        course_deg: Some(COURSE_DEG),
        length: Some(Length::Distance(1.8)),
        station: Some(station),
        outbound: true,
        ..Given::default()
    };
    // Half a mile beside the leg the whole way, where its drawn end is never crossed.
    for outbound in [true, false] {
        given.outbound = outbound;
        let legs = [
            Leg::coded(Code::Cd, &given).expect("a leg"),
            Leg::direct(fix("TO", from.moved(COURSE_DEG, 30.0))),
        ];
        let begin = Trial::new(from, COURSE_DEG, 90.0, WINDS[0]);
        let mut flown = Tour::from_here(&legs, 0, &begin.moving(TURNING)).expect("a leg");
        let mut aircraft = begin;
        aircraft.at = from.moved(COURSE_DEG + 90.0, 0.5);
        while flown.leg() == 0 {
            let deg = aircraft.heading_deg;
            aircraft.steer(Steer::Heading { deg, turn: None }, 0.25);
            flown.step(&legs, &aircraft.moving(TURNING));
        }
        let along_nm = aircraft.at.about(station, COURSE_DEG).along_nm;
        assert_eq!(along_nm > 0.0, outbound, "{along_nm}");
        assert!((station.distance_nm(aircraft.at) - 1.8).abs() < 0.08);
    }
}

#[test]
fn a_mark_that_is_passed_ends_the_leg_at_once() {
    let from = PLACES[0];
    let behind = from.moved(COURSE_DEG + 180.0, 10.0);
    let abeam = from
        .moved(COURSE_DEG + 180.0, 2.0)
        .moved(COURSE_DEG + 90.0, 4.0);
    for (code, station, mark) in [
        (Code::Cd, behind, Mark::Distance(8.0)),
        (Code::Vd, behind, Mark::Distance(8.0)),
        (Code::Cr, abeam, Mark::Bearing(COURSE_DEG - 90.0)),
        (Code::Vr, abeam, Mark::Bearing(COURSE_DEG - 90.0)),
    ] {
        let legs = legs(code, COURSE_DEG, from, station, mark);
        let aircraft = Trial::new(from, COURSE_DEG, 90.0, WINDS[0]);
        let moving = aircraft.moving(TURNING);
        let mut flown = Tour::from_here(&legs, 0, &moving).expect("a leg");
        flown.step(&legs, &moving);
        assert_eq!(flown.leg(), 1, "{code:?}");
    }
}

#[test]
fn a_mark_that_is_never_met_leaves_the_end_to_the_crew() {
    let from = PLACES[0];
    // The leg passes seven miles from the station, and its bearing goes the other way.
    let station = from.moved(COURSE_DEG, 6.0).moved(COURSE_DEG + 90.0, 7.0);
    for (code, mark) in [
        (Code::Cd, Mark::Distance(5.0)),
        (Code::Vr, Mark::Bearing(COURSE_DEG + 90.0)),
    ] {
        let legs = legs(code, COURSE_DEG, from, station, mark);
        let moving = Trial::new(from, COURSE_DEG, 90.0, WINDS[0]).moving(TURNING);
        let mut flown = Tour::from_here(&legs, 0, &moving).expect("a leg");
        flown.step(&legs, &moving);
        assert!(flown.leg() == 0 && flown.waits_for_crew(&legs), "{code:?}");
        assert!(flown.go_on(&legs, &moving));
        assert_eq!(flown.leg(), 1);
    }
}

#[test]
fn a_leg_of_a_length_ends_that_far_from_its_fix() {
    for at in PLACES {
        for bend_deg in [-70.0, 0.0, 70.0] {
            let given = Given {
                fix: Some(fix("AT", at)),
                course_deg: Some(COURSE_DEG),
                length: Some(Length::Distance(4.0)),
                ..Given::default()
            };
            let end = at.moved(COURSE_DEG, 4.0);
            let out_deg = wrap_360(COURSE_DEG + bend_deg);
            let legs = [
                Leg::coded(Code::Fc, &given).expect("a leg"),
                Leg::course(fix("TO", end.moved(out_deg, 6.0)), out_deg),
            ];
            let mut begin = Begin::from(at, COURSE_DEG);
            begin.fix = Some(at);
            let rows = rows(&legs, begin, &pace(90.0));
            let pieces: Vec<Segment> = rows
                .iter()
                .flat_map(|(_, row)| row.segments.clone())
                .collect();
            let (gap, kink) = breaks(&begin, &pieces);
            assert!(gap < 1e-6 && kink < 1.1, "{gap} {kink}");
            // Its end is a corner like any other.
            assert_eq!(rows[0].1.next.fix, Some(end));
            assert_eq!(rows[0].1.next.turning.is_some(), bend_deg != 0.0);
            let turned: f64 = pieces.iter().map(Segment::turned_deg).sum();
            assert!(wrap_180(turned - bend_deg).abs() < 1.0, "{turned}");
        }
    }
}

#[test]
fn a_leg_of_a_length_is_flown_in_wind() {
    let at = PLACES[0];
    let given = Given {
        fix: Some(fix("AT", at)),
        course_deg: Some(COURSE_DEG),
        length: Some(Length::Distance(4.0)),
        ..Given::default()
    };
    let end = at.moved(COURSE_DEG, 4.0);
    for airspeed_kt in SPEEDS_KT {
        for wind in WINDS {
            let legs = [
                Leg::coded(Code::Fc, &given).expect("a leg"),
                Leg::course(fix("TO", end.moved(110.0, 6.0)), 110.0),
            ];
            let aircraft = Trial::new(at, COURSE_DEG, airspeed_kt, wind);
            let flight = fly(&legs, aircraft, end);
            assert_eq!(flight.begun.len(), 2);
            assert!(flight.off_nm < 0.12, "{wind:?}: {}", flight.off_nm);
            // It cuts the corner of 70 degrees at its end.
            let radius_nm = aircraft.moving(TURNING).pace.planned_nm();
            let cut_nm = radius_nm * (1.0 / libm::cos(35.0_f64.to_radians()) - 1.0);
            let miss_nm = (flight.closest_nm - cut_nm).abs();
            assert!(miss_nm < 0.05, "{miss_nm}");
        }
    }
}

#[test]
fn a_faster_aircraft_cuts_the_end_of_a_length_earlier() {
    let at = PLACES[0];
    let given = Given {
        fix: Some(fix("AT", at)),
        course_deg: Some(COURSE_DEG),
        length: Some(Length::Distance(8.0)),
        ..Given::default()
    };
    let end = at.moved(COURSE_DEG, 8.0);
    let legs = [
        Leg::coded(Code::Fc, &given).expect("a leg"),
        Leg::course(fix("TO", end.moved(130.0, 6.0)), 130.0),
    ];
    for later_kt in SPEEDS_KT {
        let mut aircraft = Trial::new(at, COURSE_DEG, 115.0, WINDS[0]);
        let mut flown = Tour::from_here(&legs, 0, &aircraft.moving(TURNING)).expect("a leg");
        while flown.leg() == 0 {
            let steer = flown.steer(&legs, aircraft.at).expect("a line");
            aircraft.steer(steer, 0.25);
            aircraft.airspeed_kt = later_kt;
            flown.step(&legs, &aircraft.moving(TURNING));
        }
        // Half of a right angle is turned where the leg is over.
        let radius_nm = aircraft.moving(TURNING).pace.planned_nm();
        let wanted_nm = radius_nm * (1.0 - core::f64::consts::FRAC_1_SQRT_2);
        let short_nm = -aircraft.at.about(end, COURSE_DEG).along_nm;
        assert!(
            (short_nm - wanted_nm).abs() < 0.05,
            "{short_nm} {wanted_nm}"
        );
    }
}

#[test]
fn a_leg_too_short_for_its_line_goes_straight_to_its_end() {
    let at = PLACES[0];
    for (nm, track_deg) in [(1.0, 130.0), (1.0, 220.0), (2.0, 310.0), (0.3, 60.0)] {
        let given = Given {
            fix: Some(fix("AT", at)),
            course_deg: Some(COURSE_DEG),
            length: Some(Length::Distance(nm)),
            ..Given::default()
        };
        let leg = Leg::coded(Code::Fc, &given).expect("a leg");
        let mut begin = Begin::from(at, track_deg);
        begin.fix = Some(at);
        let row = drawn(&leg, None, &begin, &pace(140.0)).expect("a line");
        let (gap, kink) = breaks(&begin, &row.segments);
        assert!(gap < 1e-6 && kink < 1.1, "{nm} {track_deg}: {gap} {kink}");
        assert!(row.next.at.distance_nm(at.moved(COURSE_DEG, nm)) < 1e-6);
    }
}

#[test]
fn a_corner_leaves_room_for_the_short_leg_behind_it() {
    let at = PLACES[0];
    // The planned turn at the right angle takes more than the leg has.
    let given = Given {
        fix: Some(fix("AT", at)),
        course_deg: Some(190.0),
        turn: Some(Side::Right),
        length: Some(Length::Distance(0.4)),
        ..Given::default()
    };
    let end = at.moved(190.0, 0.4);
    let legs = [
        Leg::track(fix("AT", at)),
        Leg::coded(Code::Fc, &given).expect("a leg"),
    ];
    let begin = Begin::from(at.moved(280.0, 5.0), 100.0);
    let rows = rows(&legs, begin, &pace(90.0));
    let pieces = rows.iter().flat_map(|(_, row)| &row.segments);
    // Once round the corner, and no circle back to a line that was overshot.
    let turned: f64 = pieces.map(|piece| piece.turned_deg().abs()).sum();
    assert!((turned - 90.0).abs() < 1.0, "{turned}");
    assert!(rows[1].1.next.at.distance_nm(end) < 1e-6);
}

#[test]
fn a_place_that_counts_as_reached_is_not_turned_to() {
    let at = PLACES[0];
    let leg = Leg::course(fix("AT", at), 20.0);
    for off_deg in [0.0, 60.0, 180.0, 270.0] {
        let begin = Begin::from(at.moved(off_deg, 0.03), 340.0);
        let row = drawn(&leg, None, &begin, &pace(90.0)).expect("a line");
        assert!(row.segments.is_empty(), "{:?}", row.segments);
        assert!(row.next.at == begin.at && row.next.fix == Some(at));
    }
}

#[test]
fn a_line_is_joined_again_where_its_end_is_close() {
    let at = PLACES[0];
    let leg = Leg::course(fix("AT", at), 20.0);
    for left_nm in [0.2, 0.5, 1.0, 2.0, 4.0, 10.0] {
        for (side_deg, off_deg) in [(110.0, 0.9), (110.0, -0.9), (290.0, 0.9), (290.0, -0.9)] {
            let from = at.moved(200.0, left_nm).moved(side_deg, 0.045);
            let begin = Begin::from(from, 20.0 + off_deg);
            let row = drawn(&leg, None, &begin, &pace(90.0)).expect("a line");
            let (gap, kink) = breaks(&begin, &row.segments);
            assert!(
                gap < 1e-6 && kink < 2.0,
                "{left_nm} {side_deg} {off_deg}: {kink}"
            );
            assert!(row.next.at.distance_nm(at) < 1e-6);
            assert!(
                row.length_nm() < left_nm * 1.05,
                "{left_nm}: {}",
                row.length_nm()
            );
        }
    }
}

#[test]
fn a_mark_the_crew_flies_to_by_hand_ends_the_leg() {
    let from = PLACES[0];
    let [behind, _, aside, _, across, _] = marks(from);
    // Those met on the way before the aircraft is abeam the end of the drawn line.
    for (station, mark) in [behind, aside, across] {
        for code in codes(mark) {
            let legs = legs(*code, COURSE_DEG, from, station, mark);
            // Thirty degrees off the line, to the side of the station.
            let side = Side::of(wrap_180(from.course_deg(station) - COURSE_DEG));
            let hand_deg = COURSE_DEG + 30.0 * side.sign();
            let mut aircraft = Trial::new(from, hand_deg, 90.0, WINDS[0]);
            let mut flown = Tour::from_here(&legs, 0, &aircraft.moving(TURNING)).expect("a leg");
            let by_hand = Steer::Heading {
                deg: hand_deg,
                turn: None,
            };
            let mut before_nm = f64::INFINITY;
            while flown.leg() == 0 {
                before_nm = aircraft.at.distance_nm(from);
                assert!(before_nm < 20.0, "{code:?} {mark:?}: flown past it");
                aircraft.steer(by_hand, 0.25);
                flown.step(&legs, &aircraft.moving(TURNING));
            }
            let miss = miss_nm(aircraft.at, station, mark);
            assert!(miss < 0.015, "{code:?} {mark:?}: {miss} at {before_nm}");
        }
    }
}
