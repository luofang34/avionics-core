// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The turns of a line are planned for a little more speed than there is.

use std::vec::Vec;

use crate::earth::{LatLon, wrap_360};
use crate::legs::pace::ROOM_KT;
use crate::legs::trial::{Tour, Trial};
use crate::legs::{Code, Leg, Row, Segment, Wind, turn_bank_deg};

use super::intercepts::{LINE_DEG, meeting};
use super::{Begin, PLACES, SPEEDS_KT, TURNING, WINDS, fix, fly, pace, rows};

/// Limits of the bank: one that leaves the planned bank as it is, and one that does not.
const LIMITS_DEG: [f64; 2] = [25.0, 16.0];
/// Speeds from that of a slow approach on, knots.
const SLOW_AND_FAST_KT: [f64; 3] = [65.0, 90.0, 140.0];

/// Twelve miles east from `at`, and nine to the south behind a right angle.
fn right_angle(at: LatLon) -> [Leg; 2] {
    let corner = at.moved(90.0, 12.0);
    [
        Leg::track(fix("CORNER", corner)),
        Leg::track(fix("END", corner.moved(180.0, 9.0))),
    ]
}

/// The speed over the ground changes little by little, as while the navigator finds out the wind,
/// and the turn ahead is planned again now and then.
#[test]
fn a_turn_asks_for_no_more_bank_than_planned_while_the_speed_changes() {
    let at = PLACES[0];
    let legs = right_angle(at);
    let there_and_back = (0..300).chain((0..300).rev());
    for (airspeed_kt, limit_deg) in SPEEDS_KT
        .into_iter()
        .flat_map(|kt| LIMITS_DEG.map(|deg| (kt, deg)))
    {
        let aircraft = Trial::new(at, 90.0, airspeed_kt, WINDS[0]);
        let mut moving = aircraft.moving(TURNING);
        moving.pace.limit_deg = limit_deg;
        let mut flown = Tour::from_here(&legs, 0, &moving).expect("a leg");
        for tenths in there_and_back.clone() {
            moving.pace.wind.kt = f64::from(tenths) / 10.0;
            flown.step(&legs, &moving);
            let turn = flown.row().next.turning.expect("a turn");
            let radius_nm = turn.radius_nm().expect("a bend").abs();
            let kt = airspeed_kt + moving.pace.wind.kt;
            let bank_deg = turn_bank_deg(kt, radius_nm);
            let planned_deg = TURNING.bank_deg.min(limit_deg - TURNING.margin_deg);
            assert!(bank_deg < planned_deg + 1e-9, "{kt}: {bank_deg}");
            // Planned for five knots more, and kept until there are five less.
            moving.pace.airspeed_kt = airspeed_kt + 10.0;
            let most_nm = moving.pace.radius_nm();
            moving.pace.airspeed_kt = airspeed_kt;
            assert!(radius_nm < most_nm + 1e-9, "{kt}: {radius_nm} {most_nm}");
        }
    }
}

/// A turn that has no room for a greater speed is planned again for a smaller change of it.
#[test]
fn a_turn_without_room_goes_closely_by_the_speed() {
    let at = PLACES[0];
    for airspeed_kt in SPEEDS_KT {
        let corner = at.moved(90.0, 12.0);
        let mut pace = pace(airspeed_kt);
        pace.wind = Wind {
            from_deg: 270.0,
            kt: 30.0,
        };
        let legs = [
            Leg::track(fix("CORNER", corner)),
            Leg::track(fix("END", corner.moved(180.0, pace.tight_nm() * 1.02))),
        ];
        let mut moving = Trial::new(at, 90.0, airspeed_kt, pace.wind).moving(TURNING);
        moving.pace.wind.kt = 20.0;
        let mut flown = Tour::from_here(&legs, 0, &moving).expect("a leg");
        let steep_deg = TURNING
            .steep_deg
            .min(moving.pace.limit_deg - TURNING.margin_deg);
        for tenths in 200..300 {
            moving.pace.wind.kt = f64::from(tenths) / 10.0;
            flown.step(&legs, &moving);
            let radius_nm = corner_nm(flown.row()).expect("a turn");
            let bank_deg = turn_bank_deg(airspeed_kt + moving.pace.wind.kt - 1.0, radius_nm);
            assert!(bank_deg < steep_deg + 1e-9, "{tenths}: {bank_deg}");
        }
    }
}

/// The radius of the turn at the end of `row`, if it cuts the corner there.
fn corner_nm(row: &Row) -> Option<f64> {
    let turn = row.next.turning.as_ref();
    turn.and_then(Segment::radius_nm).map(f64::abs)
}

/// A short leg before the fix or behind it, with just the room for the steepest turn at the speed
/// there is.
#[test]
fn a_corner_beside_a_short_leg_is_not_given_up_for_a_greater_speed() {
    let at = PLACES[0];
    for airspeed_kt in SLOW_AND_FAST_KT {
        for limit_deg in LIMITS_DEG {
            for by_deg in [45.0_f64, 60.0, 90.0, 115.0] {
                let mut pace = pace(airspeed_kt);
                pace.limit_deg = limit_deg;
                let lead_nm = pace.tight_nm() * libm::tan(by_deg.to_radians() / 2.0);
                let short_nm = lead_nm * 1.001;
                for (before_nm, behind_nm) in [(short_nm, 9.0), (9.0, short_nm)] {
                    let corner = at.moved(0.0, before_nm);
                    let legs = [
                        Leg::track(fix("CORNER", corner)),
                        Leg::track(fix("END", corner.moved(by_deg, behind_nm))),
                    ];
                    let mut begin = Begin::from(at, 0.0);
                    begin.fix = Some(at);
                    let rows = rows(&legs, begin, &pace);
                    let radius_nm = corner_nm(&rows[0].1);
                    let is_tight = radius_nm.is_some_and(|nm| (nm - pace.tight_nm()).abs() < 1e-9);
                    let what = (airspeed_kt, limit_deg, by_deg, before_nm);
                    assert!(is_tight, "{what:?}: {radius_nm:?}");
                }
            }
        }
    }
}

/// Two corners with a leg between them that has just the room for both at the speed there is: the
/// first one leaves the second what it needs.
#[test]
fn a_short_leg_has_room_for_the_corners_at_both_its_ends() {
    let at = PLACES[0];
    for airspeed_kt in SLOW_AND_FAST_KT {
        for limit_deg in LIMITS_DEG {
            for (first_deg, then_deg) in [(60.0_f64, 90.0_f64), (90.0, -60.0), (110.0, 110.0)] {
                let mut pace = pace(airspeed_kt);
                pace.limit_deg = limit_deg;
                let lead_nm = |by_deg: f64, radius_nm: f64| {
                    radius_nm * libm::tan(by_deg.abs().to_radians() / 2.0)
                };
                for second_nm in [pace.radius_nm(), pace.tight_nm()] {
                    let both_nm =
                        lead_nm(first_deg, pace.radius_nm()) + lead_nm(then_deg, second_nm);
                    let (one, other) = (at.moved(0.0, 9.0), first_deg + then_deg);
                    let two = one.moved(first_deg, both_nm * 1.002);
                    let legs = [
                        Leg::track(fix("ONE", one)),
                        Leg::track(fix("TWO", two)),
                        Leg::track(fix("END", two.moved(other, 9.0))),
                    ];
                    let mut begin = Begin::from(at, 0.0);
                    begin.fix = Some(at);
                    let rows = rows(&legs, begin, &pace);
                    let what = (airspeed_kt, limit_deg, first_deg, second_nm);
                    let is = |row: &Row, nm: f64| {
                        corner_nm(row).is_some_and(|radius_nm| (radius_nm - nm).abs() < 1e-9)
                    };
                    assert!(is(&rows[0].1, pace.radius_nm()), "{what:?}");
                    assert!(is(&rows[1].1, second_nm), "{what:?}");
                }
            }
        }
    }
}

/// Whether the leg meets the line of the next one, whether it cuts the corner to it, and how far
/// both of them turn, degrees.
type Way = (bool, bool, f64);

/// That of two legs, each drawn by `draw`.
fn way(
    legs: &[Leg; 2],
    begin: &Begin,
    draw: impl Fn(&Leg, Option<&Leg>, &Begin) -> Option<Row>,
) -> Way {
    let [first, next] = legs;
    let one = draw(first, Some(next), begin).expect("a line");
    let two = draw(next, None, &one.next).expect("a line");
    let turns = one.segments.iter().chain(&two.segments);
    let turned_deg = turns.map(|turn| turn.turned_deg().abs()).sum();
    (!one.missed, one.next.turning.is_some(), turned_deg)
}

/// Legs from about `at` whose turns have more or less room, and how they are begun: along a
/// heading onto a line whose end is near, and straight to a place with a corner behind it.
fn legs_with_little_room(at: LatLon) -> Vec<([Leg; 2], Begin)> {
    let mut all = Vec::new();
    for bend_deg in [-110.0, -60.0, -30.0, 30.0, 60.0, 110.0] {
        for (before_nm, onto_deg) in [0.1, 0.4, 0.8, 1.6]
            .into_iter()
            .flat_map(|nm| [0.0, 60.0, 120.0, -120.0].map(|deg| (nm, deg)))
        {
            let course_deg = wrap_360(LINE_DEG - bend_deg);
            let (legs, _) = meeting(Code::Vi, at, course_deg, before_nm);
            let legs: [Leg; 2] = legs.try_into().expect("two legs");
            let corner = at.moved(wrap_360(LINE_DEG + 180.0), before_nm);
            for tenths in 0..40 {
                let away_nm = f64::from(tenths) / 10.0;
                let from = corner.moved(wrap_360(course_deg + 180.0), away_nm);
                let begin = Begin::from(from, wrap_360(course_deg + onto_deg));
                all.push((legs.clone(), begin));
            }
        }
    }
    for (bearing_deg, by_deg) in [30.0, 90.0, 150.0]
        .into_iter()
        .flat_map(|deg| [-90.0, -45.0, 45.0, 90.0].map(|by| (deg, by)))
    {
        for tenths in 5..60 {
            let corner = at.moved(bearing_deg, f64::from(tenths) / 10.0);
            let out_deg = wrap_360(at.course_deg(corner) + by_deg);
            let to = Leg::direct(fix("CORNER", corner));
            let next = Leg::track(fix("END", corner.moved(out_deg, 9.0)));
            all.push(([to, next], Begin::from(at, 0.0)));
        }
    }
    all
}

/// Whatever a way has with turns for the speed there is, it has with those that are flown: it
/// meets its line, cuts its corner and does not go round. Turns that always had room for a greater
/// speed would lose each of the three somewhere among these legs.
#[test]
fn the_room_costs_no_line_no_corner_and_no_circle() {
    let mut lost = [0_u32; 3];
    for (airspeed_kt, limit_deg) in SLOW_AND_FAST_KT
        .into_iter()
        .flat_map(|kt| LIMITS_DEG.map(|deg| (kt, deg)))
    {
        let mut pace = pace(airspeed_kt);
        pace.limit_deg = limit_deg;
        let with = |radii_nm: [f64; 2]| {
            move |leg: &Leg, next: Option<&Leg>, begin: &Begin| {
                let drawn = Row::drawn(leg, next, begin, &pace, radii_nm)?;
                Some(drawn.expect("room for its pieces"))
            }
        };
        for (legs, begin) in legs_with_little_room(PLACES[0]) {
            let (meets, cuts, turned_deg) = way(&legs, &begin, with(pace.radii_nm(0.0)));
            // One that goes round as it is can do so the other way, and farther.
            let goes_round = turned_deg > 360.0;
            let keeps = |way: Way| {
                let is_as_straight = goes_round || way.2 < turned_deg + 90.0;
                [way.0 || !meets, way.1 || !cuts, is_as_straight]
            };
            let flown = way(&legs, &begin, |leg, next, begin| {
                Row::of(leg, next, begin, &pace).expect("room for its pieces")
            });
            let what = (airspeed_kt, limit_deg, &legs, &begin);
            assert_eq!(keeps(flown), [true; 3], "{flown:?} {turned_deg} {what:?}");
            let always = keeps(way(&legs, &begin, with(pace.radii_nm(ROOM_KT))));
            for (lost, is_kept) in lost.iter_mut().zip(always) {
                *lost += u32::from(!is_kept);
            }
        }
    }
    assert!(lost.iter().all(|lost| *lost > 0), "{lost:?}");
}

/// It has no turn before it that could begin earlier with more room.
#[test]
fn a_fix_that_is_flown_over_has_no_turn_before_it_at_any_speed() {
    for at in PLACES {
        let [mut to, next] = right_angle(at);
        to.overfly = true;
        let corner = to.fix().expect("a fix").at;
        let legs = [to, next];
        for airspeed_kt in SPEEDS_KT {
            for wind in WINDS {
                let mut aircraft = Trial::new(at, at.course_deg(corner), airspeed_kt, wind);
                let mut flown = Tour::from_here(&legs, 0, &aircraft.moving(TURNING));
                let flown = flown.as_mut().expect("a leg");
                for step in 0_u32.. {
                    let mut moving = aircraft.moving(TURNING);
                    // Up and down by ten knots, so that the end of the leg is planned again.
                    moving.pace.airspeed_kt += f64::from(step / 40 % 3) * 5.0 + 0.5;
                    flown.step(&legs, &moving);
                    if flown.leg() == 1 {
                        break;
                    }
                    assert_eq!(flown.row().next.turning, None);
                    let steer = flown.steer(&legs, aircraft.at).expect("a line");
                    aircraft.steer(steer, 0.25);
                }
                let along_nm = aircraft.at.about(corner, 90.0).along_nm;
                assert!((-1e-3..0.02).contains(&along_nm), "{along_nm}");
                let flight = fly(&legs, Trial::new(at, 90.0, airspeed_kt, wind), corner);
                assert!(flight.closest_nm < 0.01, "{}", flight.closest_nm);
            }
        }
    }
}

/// A slow aircraft turns at the fastest rate and with less bank than planned, so it needs no wider
/// turn. A fast one turns with the planned bank.
#[test]
fn a_turn_is_no_wider_than_the_planned_bank_takes_at_the_greater_speed() {
    for (airspeed_kt, is_wider) in [(60.0, false), (80.0, false), (90.0, true), (140.0, true)] {
        let pace = pace(airspeed_kt);
        assert_eq!(pace.radii_nm(0.0), [pace.radius_nm(), pace.tight_nm()]);
        let [wide_nm, steep_nm] = pace.radii_nm(ROOM_KT);
        assert_eq!(wide_nm.to_bits(), pace.planned_nm().to_bits());
        assert_eq!(wide_nm > pace.radius_nm(), is_wider, "{airspeed_kt}");
        let bank_deg = turn_bank_deg(airspeed_kt + 5.0, wide_nm);
        assert!(
            bank_deg < TURNING.bank_deg + 1e-9,
            "{airspeed_kt}: {bank_deg}"
        );
        assert_eq!(bank_deg > TURNING.bank_deg - 1e-9, is_wider, "{bank_deg}");
        // The steeper one always is: only the limit binds it.
        let most_deg = pace.limit_deg - TURNING.margin_deg;
        assert!((turn_bank_deg(airspeed_kt + 5.0, steep_nm) - most_deg).abs() < 1e-9);
    }
}
