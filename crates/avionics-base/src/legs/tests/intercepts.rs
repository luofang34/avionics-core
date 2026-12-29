// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Legs that end on the line of the next one, and legs that only the crew ends.

use std::vec;
use std::vec::Vec;

use crate::earth::{LatLon, wrap_180, wrap_360};
use crate::legs::pace::ROOM_KT;
use crate::legs::{Begin, Code, Fix, Given, Leg, Moving, Segment, Side, Steer, Wind};

use super::{PLACES, SPEEDS_KT, TURNING, Tour, Trial, WINDS, breaks, drawn, fix, pace, rows};

/// The course of the line that is met.
pub(super) const LINE_DEG: f64 = 70.0;
/// Bends onto it, degrees.
const BENDS_DEG: [f64; 10] = [
    -110.0, -90.0, -60.0, -30.0, -12.0, 12.0, 30.0, 60.0, 90.0, 110.0,
];
pub(super) const DT_S: f64 = 0.25;

pub(super) fn on(code: Code, course_deg: f64, fix: Option<Fix>) -> Leg {
    let given = Given {
        course_deg: Some(course_deg),
        fix,
        ..Given::default()
    };
    Leg::coded(code, &given).expect("a leg")
}

/// A leg on `course_deg` that ends on the line to a fix, that line, and where to begin so
/// that they meet about `before_nm` before the fix.
pub(super) fn meeting(
    code: Code,
    at: LatLon,
    course_deg: f64,
    before_nm: f64,
) -> (Vec<Leg>, LatLon) {
    let corner = at.moved(wrap_360(LINE_DEG + 180.0), before_nm);
    let legs = vec![
        on(code, course_deg, None),
        Leg::course(fix("TO", at), LINE_DEG),
    ];
    (legs, corner.moved(wrap_360(course_deg + 180.0), 6.0))
}

/// Flies `legs` until `is_over`, and what the navigator is told is changed by `told`.
pub(super) fn fly_until(
    legs: &[Leg],
    aircraft: &mut Trial,
    told: impl Fn(Moving) -> Moving,
    mut is_over: impl FnMut(&mut Tour, &mut Trial, f64) -> bool,
) {
    let start = told(aircraft.moving(TURNING));
    let mut flown = Tour::from_here(legs, 0, &start).expect("a leg");
    let mut time_s = 0.0;
    loop {
        flown.step(legs, &told(aircraft.moving(TURNING)));
        if is_over(&mut flown, aircraft, time_s) {
            return;
        }
        let steer = flown.steer(legs, aircraft.at).expect("something to follow");
        aircraft.steer(steer, DT_S);
        time_s += DT_S;
        assert!(time_s < 7_200.0, "leg {} has no end", flown.leg());
    }
}

#[test]
fn a_line_is_met_by_one_turn_that_touches_it() {
    for at in PLACES {
        for bend_deg in BENDS_DEG {
            for code in [Code::Ci, Code::Vi] {
                let course_deg = wrap_360(LINE_DEG - bend_deg);
                let (legs, from) = meeting(code, at, course_deg, 8.0);
                let begin = Begin::from(from, course_deg);
                let rows = rows(&legs, begin, &pace(140.0));
                assert!(!rows[0].1.open, "{code:?} {bend_deg}");
                let pieces: Vec<Segment> = rows
                    .iter()
                    .flat_map(|(_, row)| row.segments.clone())
                    .collect();
                let (gap, kink) = breaks(&begin, &pieces);
                assert!(
                    gap < 1e-6 && kink < 1.1,
                    "{code:?} {bend_deg}: {gap} {kink}"
                );
                // Straight, one turn, straight.
                assert_eq!(pieces.len(), 3, "{code:?} {bend_deg}");
                let turned = pieces[1].turned_deg();
                assert!((turned - bend_deg).abs() < 1.0, "{bend_deg}: {turned}");
                assert!(rows[1].1.next.at.distance_nm(at) < 1e-6);
            }
        }
    }
}

#[test]
fn a_line_is_met_in_wind_without_flying_through_it() {
    let at = PLACES[0];
    for airspeed_kt in SPEEDS_KT {
        for wind in WINDS {
            for bend_deg in BENDS_DEG {
                for code in [Code::Ci, Code::Vi] {
                    let course_deg = wrap_360(LINE_DEG - bend_deg);
                    let mut aircraft = Trial::new(at, course_deg, airspeed_kt, wind);
                    let deg = match code {
                        Code::Vi => aircraft.heading_deg,
                        _ => course_deg,
                    };
                    let (mut legs, from) = meeting(code, at, course_deg, 10.0);
                    legs[0] = on(code, deg, None);
                    aircraft.at = from;
                    let begun = Side::of(at_line(from, at));
                    let (mut through_nm, mut ended) = (0.0_f64, false);
                    fly_until(
                        &legs,
                        &mut aircraft,
                        |told| told,
                        |flown, aircraft, _| {
                            let across = at_line(aircraft.at, at);
                            through_nm = through_nm.max(-begun.sign() * across);
                            assert!(aircraft.bank_deg.abs() < 25.0);
                            ended = flown.leg() == 1 && flown.to_go_nm(aircraft.at) <= 0.0;
                            ended
                        },
                    );
                    assert!(ended);
                    assert!(aircraft.at.distance_nm(at) < 0.05);
                    // In a turn it goes no farther off the arc than in other turns.
                    assert!(
                        through_nm < 0.12,
                        "{code:?} {bend_deg} {wind:?}: {through_nm}"
                    );
                }
            }
        }
    }
}

/// How far `place` is to the right of the line to `at`, nautical miles.
pub(super) fn at_line(place: LatLon, at: LatLon) -> f64 {
    place.about(at, LINE_DEG).across_nm
}

#[test]
fn a_line_is_met_in_a_wind_the_navigator_does_not_know() {
    let at = PLACES[0];
    let calm = |told: Moving| {
        let mut told = told;
        told.pace.wind = WINDS[0];
        told
    };
    for from_deg in [0.0, 90.0, 180.0, 270.0] {
        for bend_deg in [-60.0, -30.0, 30.0, 60.0] {
            let wind = Wind { from_deg, kt: 25.0 };
            let course_deg = wrap_360(LINE_DEG - bend_deg);
            let (legs, from) = meeting(Code::Vi, at, course_deg, 25.0);
            let mut aircraft = Trial::new(from, course_deg, 90.0, wind);
            aircraft.heading_deg = course_deg;
            let begun = Side::of(at_line(from, at)).sign();
            let mut through_nm = 0.0_f64;
            fly_until(&legs, &mut aircraft, calm, |flown, aircraft, _| {
                through_nm = through_nm.max(-begun * at_line(aircraft.at, at));
                flown.leg() == 1 && flown.to_go_nm(aircraft.at) <= 0.0
            });
            // The turn is still begun before the line, though not planned for this wind.
            assert!(through_nm < 0.12, "{from_deg} {bend_deg}: {through_nm}");
            assert!(aircraft.at.distance_nm(at) < 0.2, "{from_deg} {bend_deg}");
        }
    }
}

#[test]
fn a_station_that_is_not_met_leaves_the_end_to_the_crew() {
    let at = PLACES[0];
    let given = Given {
        course_deg: Some(160.0),
        station: Some(at),
        bearing_deg: Some(LINE_DEG),
        ..Given::default()
    };
    let legs = [
        Leg::coded(Code::Vr, &given).expect("a leg"),
        Leg::course(fix("TO", at), LINE_DEG),
    ];
    let from = at.moved(LINE_DEG + 90.0, 3.0);
    let mut aircraft = Trial::new(from, 160.0, 90.0, WINDS[0]);
    let mut resumed = false;
    let told = |told| told;
    fly_until(&legs, &mut aircraft, told, |flown, aircraft, time_s| {
        assert_eq!(flown.waits_for_crew(&legs), !resumed);
        assert_eq!(flown.leg() == 1, resumed);
        if time_s > 600.0 && !resumed {
            resumed = flown.go_on(&legs, &aircraft.moving(TURNING));
            assert!(resumed);
        }
        resumed && time_s > 660.0
    });
}

#[test]
fn a_leg_without_an_end_goes_on_until_the_crew_ends_it() {
    let at = PLACES[0];
    let to = at.moved(200.0, 15.0);
    for code in [Code::Fm, Code::Vm] {
        for wind in WINDS {
            let given = Given {
                course_deg: Some(LINE_DEG),
                fix: Some(fix("AT", at)),
                ..Given::default()
            };
            let legs = [
                Leg::coded(code, &given).expect("a leg"),
                Leg::direct(fix("TO", to)),
            ];
            let mut aircraft = Trial::new(at, LINE_DEG, 90.0, wind);
            let mut time_on_s = None;
            fly_until(
                &legs,
                &mut aircraft,
                |told| told,
                |flown, aircraft, time_s| {
                    if time_s < 1_200.0 {
                        assert!(flown.leg() == 0 && flown.waits_for_crew(&legs));
                        let to_go = flown.to_go_nm(aircraft.at);
                        // The turn onto a heading comes before the five miles.
                        let most = if time_s < 60.0 { 6.0 } else { 5.05 };
                        assert!((4.95..most).contains(&to_go), "{code:?}: {to_go}");
                        let ahead = flown.row().next.at;
                        assert!((ahead.distance_nm(aircraft.at) - to_go).abs() < 0.05);
                    } else if time_on_s.is_none() {
                        // Along the course over the ground, or on the heading with the wind.
                        let off_nm = at_line(aircraft.at, at).abs();
                        assert!(code == Code::Vm || off_nm < 0.05, "{off_nm}");
                        let off_deg = wrap_180(aircraft.heading_deg - LINE_DEG).abs();
                        assert!(code == Code::Fm || off_deg < 0.1, "{off_deg}");
                        assert!(flown.go_on(&legs, &aircraft.moving(TURNING)));
                        assert_eq!(flown.leg(), 1);
                        time_on_s = Some(time_s);
                    }
                    flown.leg() == 1 && flown.to_go_nm(aircraft.at) <= 0.0
                },
            );
            assert!(aircraft.at.distance_nm(to) < 0.05);
        }
    }
}

#[test]
fn the_crew_cannot_go_on_behind_the_last_leg() {
    let legs = [on(Code::Vm, LINE_DEG, None)];
    let aircraft = Trial::new(PLACES[0], LINE_DEG, 90.0, WINDS[0]);
    let moving = aircraft.moving(TURNING);
    let mut flown = Tour::from_here(&legs, 0, &moving).expect("a leg");
    let before = flown.clone();
    assert!(!flown.go_on(&legs, &moving));
    assert_eq!(flown, before);
}

#[test]
fn a_line_crossed_in_the_first_turn_is_come_back_to() {
    let at = PLACES[0];
    // Half a mile beside the line and turning towards it by half a circle.
    let from = at.moved(LINE_DEG + 180.0, 12.0).moved(LINE_DEG + 90.0, 0.3);
    let mut leg = on(Code::Vi, wrap_360(LINE_DEG + 150.0), None);
    leg.turn = Some(Side::Left);
    let legs = [leg, Leg::course(fix("TO", at), LINE_DEG)];
    let row = drawn(
        &legs[0],
        Some(&legs[1]),
        &Begin::from(from, LINE_DEG),
        &pace(90.0),
    );
    let row = row.expect("a line");
    assert!(!row.open && at_line(row.next.at, at).abs() < 1e-5);
    let mut aircraft = Trial::new(from, LINE_DEG, 90.0, WINDS[0]);
    fly_until(
        &legs,
        &mut aircraft,
        |told| told,
        |flown, aircraft, _| {
            if let Some(Steer::Along(located)) = flown.steer(&legs, aircraft.at) {
                assert!(located.across_nm.abs() < 0.3, "{located:?}");
            }
            flown.leg() == 1 && flown.to_go_nm(aircraft.at) <= 0.0
        },
    );
    assert!(aircraft.at.distance_nm(at) < 0.05);
}

#[test]
fn an_arc_is_met_like_a_line() {
    let station = PLACES[0];
    for (turn, bearing_deg) in [(Side::Left, 60.0), (Side::Right, 200.0)] {
        let given = Given {
            fix: Some(fix("TO", station.moved(bearing_deg, 10.0))),
            station: Some(station),
            turn: Some(turn),
            ..Given::default()
        };
        // From within, straight out: a turn of a right angle onto the arc.
        let legs = [
            on(Code::Ci, 130.0, None),
            Leg::coded(Code::Af, &given).expect("a leg"),
        ];
        let begin = Begin::from(station, 130.0);
        let row = drawn(&legs[0], Some(&legs[1]), &begin, &pace(90.0)).expect("a line");
        assert!(!row.open);
        let turning = row.next.turning.expect("a turn");
        assert!((station.distance_nm(turning.end()) - 10.0).abs() < 1e-3);
        assert_eq!(Side::of(turning.turned_deg()), turn);
        assert!((90.0..100.0).contains(&turning.turned_deg().abs()));
    }
}

#[test]
fn a_line_too_close_for_the_turn_onto_it_is_flown_through() {
    let at = PLACES[0];
    for before_nm in [0.05, 0.2] {
        let begin = Begin::from(
            at.moved(LINE_DEG + 180.0, 12.0)
                .moved(LINE_DEG + 90.0, before_nm),
            wrap_360(LINE_DEG - 90.0),
        );
        let (legs, _) = meeting(Code::Ci, at, begin.course_deg, 12.0);
        let rows = rows(&legs, begin, &pace(140.0));
        assert!(!rows[0].1.open && rows[0].1.next.turning.is_none());
        assert!((rows[0].1.length_nm() - before_nm).abs() < 1e-3);
        let pieces: Vec<Segment> = rows
            .iter()
            .flat_map(|(_, row)| row.segments.clone())
            .collect();
        let (gap, kink) = breaks(&begin, &pieces);
        assert!(gap < 1e-6 && kink < 1.1, "{gap} {kink}");
        assert!(rows[1].1.next.at.distance_nm(at) < 1e-6);
    }
}

#[test]
fn a_line_is_not_met_behind_its_fix() {
    let at = PLACES[0];
    // The first turn goes through the line behind the fix and comes back over it before it.
    let from = at.moved(LINE_DEG, 1.0).moved(LINE_DEG + 90.0, 0.1);
    let mut leg = on(Code::Ci, wrap_360(LINE_DEG + 135.0), None);
    leg.turn = Some(Side::Left);
    let legs = [leg, Leg::course(fix("TO", at), LINE_DEG)];
    let begin = Begin::from(from, wrap_360(LINE_DEG - 90.0));
    let row = drawn(&legs[0], Some(&legs[1]), &begin, &pace(140.0)).expect("a line");
    assert!(!row.open);
    let before_nm = row.next.at.about(at, LINE_DEG).along_nm;
    assert!(before_nm < 0.0, "{before_nm}");
}

#[test]
fn an_aircraft_put_beyond_the_line_goes_on_to_it() {
    let at = PLACES[0];
    let course_deg = LINE_DEG - 60.0;
    for code in [Code::Ci, Code::Vi] {
        let (legs, from) = meeting(code, at, course_deg, 12.0);
        let mut aircraft = Trial::new(from, course_deg, 90.0, WINDS[0]);
        let start = aircraft.moving(TURNING);
        let mut flown = Tour::from_here(&legs, 0, &start).expect("a leg");
        aircraft.at = at.moved(LINE_DEG + 180.0, 14.0).moved(LINE_DEG - 90.0, 0.5);
        flown.step(&legs, &aircraft.moving(TURNING));
        assert_eq!(flown.leg(), 1, "{code:?}");
    }
}

#[test]
fn a_faster_aircraft_turns_onto_the_line_earlier() {
    let at = PLACES[0];
    let course_deg = wrap_360(LINE_DEG - 90.0);
    for code in [Code::Ci, Code::Vi] {
        for later_kt in SPEEDS_KT {
            let (legs, from) = meeting(code, at, course_deg, 12.0);
            let mut aircraft = Trial::new(from, course_deg, 115.0, WINDS[0]);
            let mut through_nm = 0.0_f64;
            let mut turned_at = None;
            fly_until(
                &legs,
                &mut aircraft,
                |told| told,
                |flown, aircraft, time_s| {
                    if time_s > 60.0 {
                        aircraft.airspeed_kt = later_kt;
                    }
                    if flown.leg() == 1 && turned_at.is_none() {
                        turned_at = Some(at_line(aircraft.at, at));
                    }
                    through_nm = through_nm.max(-at_line(aircraft.at, at));
                    flown.leg() == 1 && flown.to_go_nm(aircraft.at) <= 0.0
                },
            );
            let radius_nm = aircraft.moving(TURNING).pace.planned_nm();
            let turned_at = turned_at.expect("the line is met");
            assert!(
                (turned_at - radius_nm).abs() < 0.02,
                "{code:?} {later_kt}: {turned_at}"
            );
            assert!(through_nm < 0.12, "{code:?}: {through_nm}");
        }
    }
}

#[test]
fn a_line_the_crew_flies_to_by_hand_is_met() {
    let at = PLACES[0];
    for code in [Code::Ci, Code::Vi] {
        // The leg leads away from the line.
        let from = at.moved(LINE_DEG + 180.0, 13.0).moved(LINE_DEG + 90.0, 2.0);
        let (legs, _) = meeting(code, at, LINE_DEG + 20.0, 5.0);
        let mut aircraft = Trial::new(from, LINE_DEG + 20.0, 90.0, WINDS[0]);
        let mut flown = Tour::from_here(&legs, 0, &aircraft.moving(TURNING)).expect("a leg");
        assert!(flown.row().missed);
        let by_hand = Steer::Heading {
            deg: LINE_DEG - 50.0,
            turn: None,
        };
        while flown.leg() == 0 {
            assert!(at_line(aircraft.at, at) > -0.02, "{code:?}");
            aircraft.steer(by_hand, DT_S);
            flown.step(&legs, &aircraft.moving(TURNING));
        }
        // Close beside it, where the turn onto it is due.
        assert!(at_line(aircraft.at, at).abs() < 0.3);
    }
}

#[test]
fn a_line_with_little_room_is_turned_onto_more_steeply() {
    let at = PLACES[0];
    let pace = pace(140.0);
    let from = at.moved(LINE_DEG + 180.0, 12.0).moved(LINE_DEG + 90.0, 0.9);
    let (legs, _) = meeting(Code::Ci, at, wrap_360(LINE_DEG - 90.0), 12.0);
    let begin = Begin::from(from, wrap_360(LINE_DEG - 90.0));
    let row = drawn(&legs[0], Some(&legs[1]), &begin, &pace).expect("a line");
    let turning = row.next.turning.expect("a turn");
    assert!(at_line(turning.end(), at).abs() < 1e-3);
    let Segment::Arc { radius_nm, .. } = turning else {
        panic!("not an arc: {turning:?}");
    };
    // The steeper one has some room to spare.
    assert!((radius_nm - pace.radii_nm(ROOM_KT)[1]).abs() < 1e-9);
    assert!(radius_nm > pace.tight_nm() && radius_nm < 0.9);
}
