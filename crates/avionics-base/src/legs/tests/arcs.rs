// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Legs round a centre: about a station, and from fix to fix.

use std::vec;
use std::vec::Vec;

use crate::earth::{LatLon, wrap_180, wrap_360};
use crate::legs::corner::Shape;
use crate::legs::pen::Pen;
use crate::legs::{Begin, Code, Fix, Given, Leg, Length, Segment, Side};

use super::{PLACES, SPEEDS_KT, TURNING, Tour, Trial, WINDS, breaks, drawn, fix, fly, pace, rows};

const SIDES: [Side; 2] = [Side::Left, Side::Right];

fn arc(code: Code, centre: LatLon, to: Fix, turn: Side) -> Leg {
    let given = Given {
        fix: Some(to),
        station: Some(centre),
        centre: Some(centre),
        turn: Some(turn),
        ..Given::default()
    };
    Leg::coded(code, &given).expect("a leg")
}

/// The way in by an arc: straight out to it, round the station to a radial, and in.
fn way_in(station: LatLon, radius_nm: f64, turn: Side, from_deg: f64, round_deg: f64) -> Vec<Leg> {
    let end_deg = wrap_360(from_deg + turn.sign() * round_deg);
    vec![
        Leg::track(fix("OUT", station.moved(from_deg, radius_nm))),
        arc(
            Code::Af,
            station,
            fix("END", station.moved(end_deg, radius_nm)),
            turn,
        ),
        Leg::course(
            fix("IN", station.moved(end_deg, 1.0)),
            wrap_360(end_deg + 180.0),
        ),
    ]
}

/// Straight, a bend to one side, one to the other and straight again, as published with
/// radius legs. The course before is `course_deg`.
fn bends(at: LatLon, course_deg: f64, radii_nm: [f64; 2], round_deg: f64) -> Vec<Leg> {
    let mut place = at.moved(course_deg, 4.0);
    let mut course_deg = wrap_360(place.course_deg(at) + 180.0);
    let mut legs = vec![Leg::track(fix("IN", place))];
    for (radius_nm, turn) in radii_nm.into_iter().zip(SIDES) {
        let centre = place.moved(wrap_360(course_deg + turn.sign() * 90.0), radius_nm);
        let to_deg = centre.course_deg(place) + turn.sign() * round_deg;
        place = centre.moved(wrap_360(to_deg), radius_nm);
        course_deg = wrap_360(place.course_deg(centre) - turn.sign() * 90.0);
        legs.push(arc(Code::Rf, centre, fix("BEND", place), turn));
    }
    legs.push(Leg::track(fix("OUT", place.moved(course_deg, 6.0))));
    legs
}

/// The gap and the kink of a whole way, with every piece.
fn whole(legs: &[Leg], begin: Begin, airspeed_kt: f64) -> (Vec<Segment>, f64, f64) {
    let rows = rows(legs, begin, &pace(airspeed_kt));
    let pieces: Vec<Segment> = rows
        .iter()
        .flat_map(|(_, row)| row.segments.clone())
        .collect();
    let (gap, kink) = breaks(&begin, &pieces);
    (pieces, gap, kink)
}

#[test]
fn an_arc_about_a_station_keeps_its_distance() {
    for station in PLACES {
        for turn in SIDES {
            for from_deg in [20.0, 200.0, 350.0] {
                let legs = way_in(station, 10.0, turn, from_deg, 70.0);
                let begin = Begin::from(station, from_deg);
                let (pieces, gap, kink) = whole(&legs, begin, 140.0);
                assert!(gap < 1e-6 && kink < 1.1, "{gap} {kink}");
                let long = pieces.iter().max_by(|a, b| {
                    let round = |piece: &Segment| piece.turned_deg().abs();
                    let is_wide = |piece: &Segment| {
                        matches!(piece, Segment::Arc { radius_nm, .. } if *radius_nm > 9.0)
                    };
                    (is_wide(a), round(a)).partial_cmp(&(is_wide(b), round(b))).expect("numbers")
                });
                let Some(Segment::Arc {
                    radius_nm,
                    turn: way,
                    sweep_deg,
                    ..
                }) = long
                else {
                    panic!("no arc: {pieces:?}");
                };
                assert!((radius_nm - 10.0).abs() < 1e-3, "{radius_nm}");
                assert_eq!(*way, turn);
                // Both turns are cut, each by about its radius.
                assert!((55.0..66.0).contains(sweep_deg), "{sweep_deg}");
            }
        }
    }
}

#[test]
fn an_arc_is_flown_in_wind_to_its_end() {
    let station = PLACES[0];
    for airspeed_kt in SPEEDS_KT {
        for wind in WINDS {
            for turn in SIDES {
                let legs = way_in(station, 10.0, turn, 60.0, 100.0);
                let to = station.moved(wrap_360(60.0 + turn.sign() * 50.0), 10.0);
                let aircraft = Trial::new(station, 60.0, airspeed_kt, wind);
                let flight = fly(&legs, aircraft, to);
                assert_eq!(flight.begun.len(), 3);
                assert!(flight.off_nm < 0.12, "{turn:?} {wind:?}: {}", flight.off_nm);
                // Over the middle of the arc.
                assert!(flight.closest_nm < 0.05, "{}", flight.closest_nm);
                assert!(flight.bank_deg < 25.0);
            }
        }
    }
}

#[test]
fn radius_legs_follow_each_other_without_another_turn() {
    for at in PLACES {
        for course_deg in [0.0, 110.0, 250.0] {
            for radii_nm in [[1.5, 2.5], [3.0, 1.3]] {
                let legs = bends(at, course_deg, radii_nm, 75.0);
                let begin = Begin::from(at, course_deg);
                let (pieces, gap, kink) = whole(&legs, begin, 90.0);
                assert!(gap < 1e-6 && kink < 0.1, "{gap} {kink}");
                assert_eq!(pieces.len(), 4, "{pieces:?}");
                for (piece, (radius, turn)) in pieces[1..3].iter().zip(radii_nm.iter().zip(SIDES)) {
                    let Segment::Arc {
                        radius_nm,
                        turn: way,
                        sweep_deg,
                        ..
                    } = piece
                    else {
                        panic!("not an arc: {piece:?}");
                    };
                    assert!((radius_nm - radius).abs() < 1e-4);
                    assert!((sweep_deg - 75.0).abs() < 0.1);
                    assert_eq!(*way, turn);
                }
            }
        }
    }
}

#[test]
fn radius_legs_are_flown_in_wind_through_their_fixes() {
    let at = PLACES[0];
    for airspeed_kt in SPEEDS_KT {
        for wind in WINDS {
            let legs = bends(at, 110.0, [1.5, 2.5], 75.0);
            for leg in &legs {
                let near = leg.fix().expect("a fix").at;
                let flight = fly(&legs, Trial::new(at, 110.0, airspeed_kt, wind), near);
                assert_eq!(flight.begun.len(), 4);
                assert!(flight.off_nm < 0.12, "{wind:?}: {}", flight.off_nm);
                assert!(flight.closest_nm < 0.12, "{}", flight.closest_nm);
                assert!(flight.bank_deg < 25.0);
            }
        }
    }
}

#[test]
fn ends_published_at_unlike_radii_leave_no_gap() {
    // Places are published to a hundredth of a second and centres are not always as good.
    let at = PLACES[0];
    for off_nm in [-0.038, 0.038] {
        let mut legs = bends(at, 110.0, [2.0, 2.0], 75.0);
        let Some(end) = legs[1].fix().copied() else {
            panic!("no fix");
        };
        let centre = PLACES[0].moved(110.0, 4.0).moved(20.0, 2.0);
        let moved = end.at.moved(centre.course_deg(end.at), off_nm);
        legs[1] = arc(Code::Rf, centre, fix("BEND", moved), Side::Left);
        let begin = Begin::from(at, 110.0);
        let (pieces, gap, kink) = whole(&legs, begin, 90.0);
        assert!(gap < 1e-6 && kink < 1.1, "{gap} {kink}");
        assert_eq!(pieces.len(), 4, "{pieces:?}");
    }
}

#[test]
fn a_hold_behind_an_arc_that_ends_beside_its_fix_begins_at_once() {
    let at = PLACES[0];
    let centre = at.moved(0.0, 2.0);
    for (off_nm, side) in [
        (-0.045, Side::Left),
        (0.045, Side::Left),
        (0.045, Side::Right),
    ] {
        let end = centre.moved(90.0, 2.0 + off_nm);
        let hold = Leg::hold(fix("END", end), 0.0, side, Length::Distance(4.0));
        let legs = [arc(Code::Rf, centre, fix("END", end), Side::Left), hold];
        let rows = rows(&legs, Begin::from(at, 90.0), &pace(140.0));
        let hold = &rows[1].1;
        assert_eq!(hold.round.expect("a round").from, 0, "{hold:?}");
        let turned: f64 = hold
            .segments
            .iter()
            .map(|piece| piece.turned_deg().abs())
            .sum();
        assert!(
            (355.0..370.0).contains(&turned),
            "{off_nm} {side:?}: {turned}"
        );
        assert!(hold.next.at.distance_nm(end) < 1e-6);
    }
}

#[test]
fn an_arc_taken_up_on_the_way_is_come_to_from_either_side() {
    let station = PLACES[0];
    for turn in SIDES {
        for off_nm in [-1.0, -0.2, 0.0, 0.2, 1.0] {
            let legs = way_in(station, 10.0, turn, 60.0, 100.0);
            let bearing_deg = wrap_360(60.0 + turn.sign() * 20.0);
            let from = station.moved(bearing_deg, 10.0 + off_nm);
            let course_deg = wrap_360(bearing_deg + turn.sign() * 90.0);
            let begin = Begin::from(from, course_deg);
            let row = drawn(&legs[1], legs.get(2), &begin, &pace(90.0)).expect("a line");
            let (gap, kink) = breaks(&begin, &row.segments);
            assert!(gap < 1e-6 && kink < 1.1, "{off_nm}: {gap} {kink}");
            let wide = |piece: &&Segment| matches!(piece, Segment::Arc { radius_nm, .. } if (radius_nm - 10.0).abs() < 1e-3);
            let round: f64 = row
                .segments
                .iter()
                .filter(wide)
                .map(Segment::length_nm)
                .sum();
            // Eighty degrees are left of the arc, of which the way onto it takes some.
            assert!((9.0..14.1).contains(&round), "{off_nm}: {round}");
        }
    }
}

#[test]
fn a_faster_aircraft_leaves_the_arc_earlier() {
    let station = PLACES[0];
    for later_kt in SPEEDS_KT {
        let legs = way_in(station, 10.0, Side::Right, 60.0, 100.0);
        let from = station.moved(80.0, 10.0);
        let mut aircraft = Trial::new(from, 170.0, 115.0, WINDS[0]);
        let mut flown = Tour::from_here(&legs, 1, &aircraft.moving(TURNING)).expect("a leg");
        while flown.leg() == 1 {
            let steer = flown.steer(&legs, aircraft.at).expect("a line");
            aircraft.steer(steer, 0.25);
            aircraft.airspeed_kt = later_kt;
            flown.step(&legs, &aircraft.moving(TURNING));
        }
        // It turns by a right angle, half of it before the leg is over.
        let radius_nm = aircraft.moving(TURNING).pace.planned_nm();
        let short_nm = 10.0 - station.distance_nm(aircraft.at);
        let half = radius_nm * (1.0 - core::f64::consts::FRAC_1_SQRT_2);
        assert!(
            (short_nm - half).abs() < 0.05,
            "{later_kt}: {short_nm} {half}"
        );
        let bearing = wrap_180(station.course_deg(aircraft.at) - 160.0).abs();
        assert!(bearing < 5.0, "{bearing}");
    }
}

#[test]
fn an_arc_that_cannot_be_met_is_left_out() {
    // Well inside it and nearly abeam of its end.
    let station = PLACES[0];
    let legs = way_in(station, 10.0, Side::Right, 60.0, 100.0);
    let end = legs[1].fix().expect("a fix").at;
    let begin = Begin::from(station.moved(155.0, 7.0), 245.0);
    let row = drawn(&legs[1], None, &begin, &pace(90.0)).expect("a line");
    assert!(row.next.at.distance_nm(end) < 1e-6, "{row:?}");
    let last = row.segments.last();
    assert!(matches!(last, Some(Segment::Line { .. })), "{last:?}");
}

#[test]
fn a_change_of_speed_in_the_turn_onto_an_arc_keeps_the_arc() {
    let station = PLACES[0];
    for later_kt in SPEEDS_KT {
        let mut legs = way_in(station, 10.0, Side::Right, 60.0, 100.0);
        legs.truncate(2);
        let end = legs[1].fix().expect("a fix").at;
        let mut aircraft = Trial::new(station, 60.0, 115.0, WINDS[0]);
        let mut flown = Tour::from_here(&legs, 0, &aircraft.moving(TURNING)).expect("a leg");
        while flown.leg() == 0 || flown.to_go_nm(aircraft.at) > 0.0 {
            let steer = flown.steer(&legs, aircraft.at).expect("a line");
            aircraft.steer(steer, 0.25);
            if flown.leg() == 1 {
                aircraft.airspeed_kt = later_kt;
            }
            flown.step(&legs, &aircraft.moving(TURNING));
            let off_nm = flown.located(aircraft.at).map_or(0.0, |at| at.across_nm);
            assert!(off_nm.abs() < 0.12, "{later_kt}: {off_nm}");
        }
        assert!(aircraft.at.distance_nm(end) < 0.05);
    }
}

#[test]
fn a_place_behind_by_rounding_alone_is_not_flown_round_to() {
    let centre = PLACES[0];
    for turn in SIDES {
        let arc = Shape::Arc {
            centre,
            radius_nm: 5.0,
            turn,
        };
        let mut pen = Pen::new(centre.moved(40.0, 5.0), 130.0, pace(90.0).radii_nm(0.0));
        pen.follow(&arc, centre.moved(40.0 - turn.sign() * 1e-7, 5.0));
        assert!(pen.segments.is_empty(), "{:?}", pen.segments);
    }
}
