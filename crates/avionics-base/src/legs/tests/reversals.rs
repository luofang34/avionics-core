// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Procedure turns.

use std::vec;
use std::vec::Vec;

use crate::earth::{LatLon, wrap_180, wrap_360};
use crate::legs::{Begin, Code, Given, Leg, Length, Pieces, Row, Segment, Side, Wind};

use super::{PLACES, SPEEDS_KT, TURNING, Tour, Trial, WINDS, breaks, drawn, fix, pace, rows};

const SIDES: [Side; 2] = [Side::Left, Side::Right];
/// The course of the line that leads back in.
const IN_DEG: f64 = 150.0;
const OUT_DEG: f64 = 330.0;
const WITHIN_NM: f64 = 10.0;
/// An aircraft is never farther off the line than this, which leaves as much room.
const OFF_NM: f64 = 0.12;

/// A procedure turn at `at` within `within_nm`, and the line back in over its fix.
fn turn_at(at: LatLon, turn: Side, within_nm: f64) -> Vec<Leg> {
    let given = Given {
        fix: Some(fix("AT", at)),
        // To the side its turn does not go to.
        course_deg: Some(wrap_360(OUT_DEG - turn.sign() * 45.0)),
        turn: Some(turn),
        length: Some(Length::Distance(within_nm)),
        ..Given::default()
    };
    vec![
        Leg::coded(Code::Pi, &given).expect("a leg"),
        Leg::course(fix("AT", at), IN_DEG),
    ]
}

/// The winds of the other tests, and one behind on the way out.
fn winds() -> impl Iterator<Item = Wind> {
    let behind = Wind {
        from_deg: IN_DEG,
        kt: 30.0,
    };
    WINDS.into_iter().chain([behind])
}

fn over(at: LatLon, track_deg: f64) -> Begin {
    let mut begin = Begin::from(at, track_deg);
    begin.fix = Some(at);
    begin
}

/// How far a place on a row is from `at` at most, nautical miles.
fn farthest_nm(row: &Row, at: LatLon) -> f64 {
    let places = row.segments.iter().flat_map(|piece| {
        (0..=40).map(move |step| piece.place(piece.length_nm() * f64::from(step) / 40.0))
    });
    places
        .map(|place| place.distance_nm(at))
        .fold(0.0, f64::max)
}

#[test]
fn a_procedure_turn_is_drawn_as_it_is_published() {
    for at in PLACES {
        for turn in SIDES {
            for airspeed_kt in SPEEDS_KT {
                let legs = turn_at(at, turn, WITHIN_NM);
                let begin = over(at, OUT_DEG);
                let pace = pace(airspeed_kt);
                let rows = rows(&legs, begin, &pace);
                let pieces: Vec<Segment> = rows
                    .iter()
                    .flat_map(|(_, row)| row.segments.clone())
                    .collect();
                let (gap, kink) = breaks(&begin, &pieces);
                assert!(gap < 1e-6 && kink < 1.1, "{gap} {kink}");
                // Out, aside, half a circle, back at 45 degrees, onto the line and in.
                let turned: Vec<f64> = pieces.iter().map(Segment::turned_deg).collect();
                let sign = turn.sign();
                let wanted = [0.0, -45.0 * sign, 0.0, 180.0 * sign, 0.0, 45.0 * sign, 0.0];
                assert_eq!(turned.len(), wanted.len(), "{turned:?}");
                for (turned, wanted) in turned.iter().zip(wanted) {
                    assert!((turned - wanted).abs() < 1.0, "{turned} {wanted}");
                }
                // The leg aside takes a minute or more, and all of it stays inside, but uses
                // the room there is.
                assert!(pieces[2].length_nm() > airspeed_kt / 60.0 - 1e-6);
                let far_nm = farthest_nm(&rows[0].1, at);
                assert!((9.6..WITHIN_NM - OFF_NM).contains(&far_nm), "{far_nm}");
                assert!(rows[1].1.next.at.distance_nm(at) < 1e-6);
            }
        }
    }
}

#[test]
fn with_little_room_it_is_begun_earlier_but_not_before_a_minute() {
    let at = PLACES[0];
    for turn in SIDES {
        for (within_nm, airspeed_kt) in [(5.0, 90.0), (8.0, 140.0), (1.0, 90.0)] {
            let legs = turn_at(at, turn, within_nm);
            let begin = over(at, OUT_DEG);
            let row = drawn(&legs[0], legs.get(1), &begin, &pace(airspeed_kt)).expect("a line");
            let out_nm = row.segments[0].length_nm();
            assert!(out_nm > airspeed_kt / 60.0 - 1e-6, "{out_nm}");
            let far_nm = farthest_nm(&row, at);
            assert!(far_nm < within_nm || within_nm < 2.0, "{far_nm}");
        }
    }
}

#[test]
fn it_is_flown_in_wind_from_every_direction() {
    let at = PLACES[0];
    for airspeed_kt in SPEEDS_KT {
        for wind in winds() {
            for turn in SIDES {
                for track_deg in [330.0, 20.0, 100.0, 150.0, 200.0, 280.0] {
                    let legs = turn_at(at, turn, WITHIN_NM);
                    let mut aircraft = Trial::new(at, track_deg, airspeed_kt, wind);
                    let start = over(at, track_deg);
                    let told = aircraft.moving(TURNING);
                    let mut flown = Tour::take_up(&legs, 0, &start, &told.pace).expect("a leg");
                    let (mut far_nm, mut off_nm) = (0.0_f64, 0.0_f64);
                    while flown.leg() == 0 || flown.to_go_nm(aircraft.at) > 0.0 {
                        let steer = flown.steer(&legs, aircraft.at).expect("a line");
                        aircraft.steer(steer, 0.25);
                        flown.step(&legs, &aircraft.moving(TURNING));
                        far_nm = far_nm.max(aircraft.at.distance_nm(at));
                        let located = flown.located(aircraft.at).expect("a line");
                        off_nm = off_nm.max(located.across_nm.abs());
                        assert!(far_nm < 20.0, "it does not come back");
                    }
                    let what = (airspeed_kt, turn, track_deg);
                    assert!(far_nm < WITHIN_NM, "{what:?} {wind:?}: {far_nm}");
                    assert!(off_nm < OFF_NM, "{what:?} {wind:?}: {off_nm}");
                    assert!(aircraft.at.distance_nm(at) < 0.05);
                    let off_deg = wrap_180(aircraft.moving(TURNING).track_deg - IN_DEG);
                    assert!(off_deg.abs() < 2.0, "{off_deg}");
                }
            }
        }
    }
}

#[test]
fn a_change_of_speed_leaves_the_way_back_in_whole() {
    let at = PLACES[0];
    for later_kt in SPEEDS_KT {
        for after_s in [30.0, 200.0, 300.0, 360.0] {
            let legs = turn_at(at, Side::Right, WITHIN_NM);
            let mut aircraft = Trial::new(at, OUT_DEG, 115.0, WINDS[0]);
            let mut flown = Tour::from_here(&legs, 0, &aircraft.moving(TURNING)).expect("a leg");
            let mut time_s = 0.0;
            while flown.leg() == 0 || flown.to_go_nm(aircraft.at) > 0.0 {
                let steer = flown.steer(&legs, aircraft.at).expect("a line");
                aircraft.steer(steer, 0.25);
                time_s += 0.25;
                if time_s > after_s {
                    aircraft.airspeed_kt = later_kt;
                }
                flown.step(&legs, &aircraft.moving(TURNING));
                let off_nm = flown.located(aircraft.at).expect("a line").across_nm;
                assert!(off_nm.abs() < 0.2, "{later_kt} {after_s}: {off_nm}");
                assert!(time_s < 1_800.0, "it does not come back");
            }
            assert!(aircraft.at.distance_nm(at) < 0.05);
        }
    }
}

#[test]
fn it_ends_short_of_the_line_in_any_wind() {
    let at = PLACES[0];
    for airspeed_kt in SPEEDS_KT {
        for wind in winds() {
            for turn in SIDES {
                let legs = turn_at(at, turn, WITHIN_NM);
                let mut pace = pace(airspeed_kt);
                pace.wind = wind;
                let rows = rows(&legs, over(at, OUT_DEG), &pace);
                let last = rows[0].1.segments.last().expect("a piece");
                assert!(matches!(last, Segment::Line { .. }), "{wind:?}: {last:?}");
                assert!(rows[0].1.next.turning.is_some(), "{wind:?}");
            }
        }
    }
}

#[test]
fn it_begins_at_its_fix_wherever_it_is_come_to_from() {
    let at = PLACES[0];
    for airspeed_kt in SPEEDS_KT {
        for from_deg in [IN_DEG, OUT_DEG, 20.0, 240.0] {
            for turn in SIDES {
                let legs = turn_at(at, turn, WITHIN_NM);
                let begin = Begin::from(at.moved(from_deg, 15.0), from_deg);
                let rows = rows(&legs, begin, &pace(airspeed_kt));
                let row = &rows[0].1;
                let (gap, kink) = breaks(&begin, &row.segments);
                assert!(gap < 1e-6 && kink < 1.1, "{gap} {kink}");
                let mut ends = row.segments.iter().map(Segment::end);
                let over = ends.position(|end| end.distance_nm(at) < 1e-6);
                let mut behind = row.clone();
                let over = over.expect("the fix is flown over");
                behind.segments = Pieces::try_from(&row.segments[over + 1..]).expect("fewer");
                let far_nm = farthest_nm(&behind, at);
                assert!((9.6..WITHIN_NM).contains(&far_nm), "{far_nm}");
            }
        }
    }
}

#[test]
fn a_faster_aircraft_turns_onto_the_line_inbound_earlier() {
    let at = PLACES[0];
    for later_kt in SPEEDS_KT {
        let legs = turn_at(at, Side::Right, WITHIN_NM);
        let mut aircraft = Trial::new(at, OUT_DEG, 115.0, WINDS[0]);
        let mut flown = Tour::from_here(&legs, 0, &aircraft.moving(TURNING)).expect("a leg");
        let mut left_at = None;
        while flown.leg() == 0 {
            let steer = flown.steer(&legs, aircraft.at).expect("a line");
            aircraft.steer(steer, 0.25);
            // The speed changes on the straight way back, once the half circle is behind.
            let track_deg = aircraft.moving(TURNING).track_deg;
            let is_back = wrap_180(track_deg - (IN_DEG - 45.0)).abs() < 1.0;
            if is_back && matches!(flown.piece(), Some(Segment::Line { .. })) {
                aircraft.airspeed_kt = later_kt;
            }
            flown.step(&legs, &aircraft.moving(TURNING));
            left_at = Some(aircraft.at);
        }
        // The next leg begins with the turn of 45 degrees onto its line.
        let radius_nm = aircraft.moving(TURNING).pace.planned_nm();
        let wanted_nm = radius_nm * (1.0 - libm::cos(45.0_f64.to_radians()));
        let off_nm = left_at.expect("a place").about(at, IN_DEG).across_nm.abs();
        assert!(
            (off_nm - wanted_nm).abs() < 0.02,
            "{later_kt}: {off_nm} {wanted_nm}"
        );
    }
}
