// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The turn at the end of a leg stays where it is in the last seconds before it.

use crate::earth::wrap_180;
use crate::legs::trial::{Tour, Trial};
use crate::legs::{Leg, Moving, Segment, Steer, Turning, Wind, turn_bank_deg};

use super::{PLACES, fix};

const STEP_S: f64 = 0.25;
/// The turn is not moved farther away from so many seconds before it on.
const KEPT_S: f64 = 11.0;
/// Displays count so many seconds down to a turn.
const COUNTED_S: f64 = 10.0;
const TURNING: Turning = Turning {
    steep_deg: 22.0,
    ..super::TURNING
};
/// The wind from behind before the turn, knots.
const WIND_KT: f64 = 30.0;
/// The wind is known as its average over so long.
const WIND_KNOWN_S: f64 = 4.0;

/// The end of a leg of six miles to the east.
#[derive(Debug, Clone, Copy)]
struct Corner {
    /// So far to the right the next leg turns.
    turn_deg: f64,
    /// The length of the next leg.
    next_nm: f64,
    airspeed_kt: f64,
    /// The bank that the turn is planned with, which is a steep one where the next leg is short.
    bank_deg: f64,
}

const CORNERS: [Corner; 5] = [
    Corner {
        turn_deg: 90.0,
        next_nm: 8.0,
        airspeed_kt: 140.0,
        bank_deg: TURNING.bank_deg,
    },
    Corner {
        turn_deg: -115.0,
        next_nm: 8.0,
        airspeed_kt: 110.0,
        bank_deg: TURNING.bank_deg,
    },
    Corner {
        turn_deg: -90.0,
        next_nm: 5.0,
        airspeed_kt: 120.0,
        bank_deg: TURNING.bank_deg,
    },
    Corner {
        turn_deg: 90.0,
        next_nm: 1.2,
        airspeed_kt: 140.0,
        bank_deg: TURNING.steep_deg,
    },
    Corner {
        turn_deg: 80.0,
        next_nm: 0.95,
        airspeed_kt: 120.0,
        bank_deg: TURNING.steep_deg,
    },
];

/// What changes on the way to the turn.
#[derive(Debug, Clone, Copy)]
enum Change {
    /// Gusts along the wind that reach so many knots. The other number tells one flight from
    /// another.
    Gusts(f64, f64),
    /// The aircraft gains so many knots in every second from 25 seconds before the turn on, or
    /// loses them. That goes on for thirty seconds.
    Speed(f64),
}

const PHASES: [f64; 6] = [0.0, 1.0, 2.0, 5.0, 6.0, 7.0];

/// Gusts of three to seventeen seconds, which begin softly.
fn gust_kt(at_s: f64, peak_kt: f64, phase: f64) -> f64 {
    let waves = [(3.1, 1.0), (5.3, 2.0), (8.9, 3.0), (17.0, 5.0)];
    let wave = |(period_s, turn): (f64, f64)| {
        libm::sin(core::f64::consts::TAU * at_s / period_s + turn * phase)
    };
    waves.map(wave).iter().sum::<f64>() * peak_kt / 4.0 * (at_s / 10.0).min(1.0)
}

/// An aircraft on its way to the turn.
struct Approaching {
    legs: [Leg; 2],
    aircraft: Trial,
    /// The wind as far as it is known, knots.
    known_kt: f64,
    /// For so long it has got faster or slower, seconds.
    changed_s: f64,
    flown: Tour,
    time_s: f64,
}

impl Approaching {
    fn new(corner: Corner) -> Self {
        let from = PLACES[0];
        let at = from.moved(90.0, 6.0);
        let onto_deg = wrap_180(at.course_deg(from) + 180.0) + corner.turn_deg;
        let legs = [
            Leg::track(fix("CORNER", at)),
            Leg::track(fix("END", at.moved(onto_deg, corner.next_nm))),
        ];
        let wind = Wind {
            from_deg: 270.0,
            kt: WIND_KT,
        };
        let aircraft = Trial::new(from, from.course_deg(at), corner.airspeed_kt, wind);
        let flown = Tour::from_here(&legs, 0, &aircraft.moving(TURNING)).expect("a leg");
        Self {
            legs,
            aircraft,
            known_kt: WIND_KT,
            changed_s: 0.0,
            flown,
            time_s: 0.0,
        }
    }

    /// A step in time, in which the air changes and what is known of it follows.
    fn change(&mut self, change: Change) {
        self.time_s += STEP_S;
        match change {
            Change::Gusts(peak_kt, phase) => {
                let kt = WIND_KT + gust_kt(self.time_s, peak_kt, phase);
                // The aircraft keeps its way, and the air about it gets slower or faster.
                let along = libm::sin(self.aircraft.heading_deg.to_radians());
                self.aircraft.airspeed_kt -= (kt - self.aircraft.wind.kt) * along;
                self.aircraft.wind.kt = kt;
            }
            Change::Speed(gain_kt_s) => {
                let left_s = self.left_s(&self.known());
                if left_s.is_none_or(|left_s| left_s < 25.0) && self.changed_s < 30.0 {
                    self.changed_s += STEP_S;
                    self.aircraft.airspeed_kt += gain_kt_s * STEP_S;
                }
            }
        }
        let share = 1.0 - libm::exp(-STEP_S / WIND_KNOWN_S);
        self.known_kt += (self.aircraft.wind.kt - self.known_kt) * share;
    }

    /// What its navigator knows of it.
    fn known(&self) -> Moving {
        let mut moving = self.aircraft.moving(TURNING);
        moving.pace.wind.kt = self.known_kt;
        moving
    }

    fn step(&mut self, moving: &Moving) {
        self.flown.step(&self.legs, moving);
    }

    /// Flies on, and returns the bank that the line asks for where it is a bend, degrees.
    fn steer(&mut self) -> Option<f64> {
        let steer = self.flown.steer(&self.legs, self.aircraft.at);
        let steer = steer.expect("a line");
        let moving = self.aircraft.moving(TURNING);
        self.aircraft.steer(steer, STEP_S);
        let Steer::Along(located) = steer else {
            return None;
        };
        let ground_kt = moving.pace.ground_kt(moving.track_deg);
        let radius_nm = located.radius_nm?;
        Some(turn_bank_deg(ground_kt, radius_nm.abs()))
    }

    /// Seconds to the turn. None once it is flown.
    fn left_s(&self, moving: &Moving) -> Option<f64> {
        let piece = self.flown.piece().expect("a piece");
        let is_before = matches!(piece, Segment::Line { .. }) && self.flown.leg() == 0;
        let left_nm = piece.length_nm() - self.flown.located(moving.at)?.along_nm;
        let ground_kt = moving.pace.ground_kt(moving.track_deg);
        is_before.then_some(left_nm * 3_600.0 / ground_kt)
    }

    /// The radius that the turn is drawn with, nautical miles.
    fn radius_nm(&self) -> f64 {
        let turn = self.flown.row().segments.last().expect("a turn");
        turn.radius_nm().expect("a bend").abs()
    }
}

/// What a flight round a corner was like.
#[derive(Debug, Default)]
struct Seen {
    /// So often the turn was moved away from the aircraft before the last seconds.
    moved_before: u32,
    /// The fewest seconds left when it was. None: it never was.
    moved_at_s: Option<f64>,
    /// So often the count to the turn went back.
    counted_back: u32,
    /// So often it left out a second or more.
    left_out: u32,
    /// The greatest bank that the turn asked for, degrees.
    bank_deg: f64,
}

fn round(corner: Corner, change: Change) -> Seen {
    let mut flight = Approaching::new(corner);
    let mut seen = Seen::default();
    // One more than what is counted stands for a turn that is farther away.
    let mut count = COUNTED_S + 1.0;
    loop {
        assert!(flight.time_s < 600.0, "{corner:?} {change:?}: {seen:?}");
        flight.change(change);
        let moving = flight.known();
        let (left_s, before_nm) = (flight.left_s(&moving), flight.radius_nm());
        flight.step(&moving);
        if flight.flown.leg() > 0 {
            return seen;
        }
        if let Some(left_s) = left_s.filter(|_| flight.radius_nm() < before_nm) {
            seen.moved_before += u32::from(left_s > KEPT_S);
            seen.moved_at_s = Some(seen.moved_at_s.map_or(left_s, |least| least.min(left_s)));
        }
        // The speed over the ground is measured, and known at once.
        if let Some(left_s) = flight.left_s(&flight.aircraft.moving(TURNING)) {
            let now = libm::ceil(left_s).min(COUNTED_S + 1.0);
            seen.counted_back += u32::from(now > count);
            seen.left_out += u32::from(now + 1.0 < count);
            count = now;
        }
        seen.bank_deg = flight
            .steer()
            .map_or(seen.bank_deg, |bank_deg| seen.bank_deg.max(bank_deg));
    }
}

fn in_gusts(peak_kt: f64) -> impl Iterator<Item = (Corner, Change, Seen)> {
    CORNERS.into_iter().flat_map(move |corner| {
        PHASES.into_iter().map(move |phase| {
            let change = Change::Gusts(peak_kt, phase);
            (corner, change, round(corner, change))
        })
    })
}

/// An autopilot rolls in a little before the turn, and would roll back if it were farther away then.
#[test]
fn gusts_do_not_move_a_turn_away_shortly_before_it() {
    for (corner, change, seen) in in_gusts(10.0) {
        let is_kept = seen.moved_at_s.is_none_or(|left_s| left_s > KEPT_S);
        assert!(is_kept, "{corner:?} {change:?}: {seen:?}");
        assert!(seen.moved_before > 0, "{corner:?} {change:?}: {seen:?}");
    }
}

#[test]
fn the_count_to_a_turn_does_not_go_back_in_gusts_or_while_the_aircraft_slows_down() {
    let slower = Change::Speed(-1.0);
    let slower = CORNERS.map(|corner| (corner, slower, round(corner, slower)));
    let gusts = in_gusts(5.0).chain(in_gusts(10.0));
    for (corner, change, seen) in gusts.chain(slower) {
        assert_eq!(seen.counted_back, 0, "{corner:?} {change:?}: {seen:?}");
    }
}

/// Each of these is told ten seconds while it is still a little farther away by the wind that is
/// known, and slow enough for another turn.
#[test]
fn a_turn_that_is_counted_is_not_moved_for_what_is_known_of_a_gust() {
    for (airspeed_kt, peak_kt, phase) in
        [(93.0, 10.0, 12.0), (99.0, 5.0, 14.0), (102.0, 10.0, 13.0)]
    {
        let corner = Corner {
            airspeed_kt,
            ..CORNERS[4]
        };
        let seen = round(corner, Change::Gusts(peak_kt, phase));
        assert_eq!(seen.counted_back, 0, "{airspeed_kt}: {seen:?}");
    }
}

/// At this speed over the ground the leg behind the last corner has room for the usual turn in the
/// lulls, and else only for the steep one, which begins seven seconds later.
#[test]
fn the_count_goes_on_where_the_room_for_the_usual_turn_comes_and_goes() {
    let corner = Corner {
        airspeed_kt: 115.0,
        ..CORNERS[4]
    };
    for phase in [2.0, 5.0, 10.0, 11.0, 13.0, 23.0, 29.0] {
        let seen = round(corner, Change::Gusts(5.0, phase));
        let missed = (seen.counted_back, seen.left_out);
        assert_eq!(missed, (0, 0), "{phase}: {seen:?}");
    }
}

/// Fast enough for the steep turn when it is planned, and in a lull slow enough for the usual one,
/// which begins six to nine seconds earlier. The steep one is still farther away than what is
/// counted, and the usual one is not.
#[test]
fn the_count_does_not_begin_late_where_a_lull_makes_room_for_the_usual_turn() {
    let flights = [
        (CORNERS[3], 120.0, [3.0, 22.0, 47.0]),
        (CORNERS[4], 114.0, [10.0, 34.0, 54.0]),
    ];
    for (corner, airspeed_kt, phases) in flights {
        let corner = Corner {
            airspeed_kt,
            ..corner
        };
        for phase in phases {
            let seen = round(corner, Change::Gusts(5.0, phase));
            let missed = (seen.counted_back, seen.left_out);
            assert_eq!(missed, (0, 0), "{corner:?} {phase}: {seen:?}");
            assert!(seen.bank_deg <= corner.bank_deg, "{corner:?} {phase}");
        }
    }
}

/// A turn that is moved away is drawn for the lull, and asks for more bank after it.
#[test]
fn a_turn_asks_for_no_more_bank_in_gusts_than_it_is_planned_with() {
    for (corner, change, seen) in in_gusts(5.0).chain(in_gusts(10.0)) {
        let is_within = seen.bank_deg > 0.0 && seen.bank_deg <= corner.bank_deg;
        assert!(is_within, "{corner:?} {change:?}: {seen:?}");
    }
}

/// Coming to the turn with little time left.
fn shortly_before(corner: Corner) -> Approaching {
    coming_to(corner, KEPT_S - 4.0)
}

/// So many seconds before the turn, or before the corner where no turn is drawn.
fn coming_to(corner: Corner, end_s: f64) -> Approaching {
    let mut flight = Approaching::new(corner);
    let is_far = |left_s| left_s > end_s;
    while flight.left_s(&flight.known()).is_some_and(is_far) {
        flight.step(&flight.known());
        flight.steer();
    }
    flight
}

/// The last corner at 143 kt over the ground: the next leg has just enough room for the usual turn,
/// and at a little more speed only for the steep one, which begins seven seconds later.
const NO_ROOM: Corner = Corner {
    airspeed_kt: 113.0,
    bank_deg: TURNING.bank_deg,
    ..CORNERS[4]
};

/// At 173 kt the drawn turn takes 21.4 degrees, and at 176 kt more than the 22 of the steep one.
#[test]
fn a_turn_that_loses_its_room_stays_until_the_steep_one_takes_less_bank() {
    for (more_kt, stays) in [(1.7, true), (8.0, true), (30.0, true), (33.0, false)] {
        let mut flight = shortly_before(NO_ROOM);
        let mut moving = flight.known();
        let (drawn_nm, left_s) = (flight.radius_nm(), flight.left_s(&moving));
        let ground_kt = NO_ROOM.airspeed_kt + WIND_KT;
        let bank_deg = turn_bank_deg(ground_kt, drawn_nm);
        assert!((bank_deg - NO_ROOM.bank_deg).abs() < 0.01, "{bank_deg}");
        moving.pace.airspeed_kt += more_kt;
        flight.step(&moving);
        let now_nm = flight.radius_nm();
        let is_same = (now_nm - drawn_nm).abs() < 1e-9;
        assert_eq!(is_same, stays, "{more_kt}: {left_s:?} {now_nm}");
        assert!(is_same || now_nm > drawn_nm, "{more_kt}: {now_nm}");
        let bank_deg = turn_bank_deg(ground_kt + more_kt, now_nm);
        assert!(bank_deg < TURNING.steep_deg + 0.01, "{more_kt}: {bank_deg}");
    }
}

/// At 146 kt over the ground there is room for the steep turn alone, and at 140 kt for the usual
/// one, which begins seven seconds earlier.
#[test]
fn a_steep_turn_stays_where_the_usual_one_would_begin_at_once() {
    let corner = Corner {
        airspeed_kt: 116.0,
        ..CORNERS[4]
    };
    for (left_s, stays) in [(12.0, true), (16.0, true), (20.0, false)] {
        let mut flight = coming_to(corner, left_s);
        let mut moving = flight.known();
        let drawn_nm = flight.radius_nm();
        moving.pace.airspeed_kt -= 6.0;
        flight.step(&moving);
        let now_nm = flight.radius_nm();
        let is_same = (now_nm - drawn_nm).abs() < 1e-9;
        assert_eq!(is_same, stays, "{left_s}: {drawn_nm} {now_nm}");
        assert!(is_same || now_nm > drawn_nm + 0.2, "{left_s}: {now_nm}");
    }
}

/// At 178 kt over the ground there is no room for any turn, and at 172 kt for the steep one, which
/// begins nineteen seconds before the corner. Without it the aircraft would fly past the corner.
#[test]
fn a_turn_that_has_room_again_is_flown_however_late_it_comes() {
    let corner = Corner {
        airspeed_kt: 148.0,
        ..CORNERS[4]
    };
    for from_corner_s in [40.0, 28.0, 22.0] {
        let mut flight = coming_to(corner, from_corner_s);
        assert_eq!(flight.flown.row().next.turning, None, "{from_corner_s}");
        flight.aircraft.airspeed_kt -= 6.0;
        let mut bank_deg = 0.0_f64;
        while flight.flown.leg() == 0 {
            flight.step(&flight.known());
            bank_deg = flight.steer().map_or(bank_deg, |now| bank_deg.max(now));
        }
        let is_steep = (bank_deg - corner.bank_deg).abs() < 1.0;
        assert!(is_steep, "{from_corner_s}: {bank_deg}");
    }
}

/// At 176 kt over the ground the leg has just enough room for the steep turn, and at more speed for
/// none. At 181 kt the drawn one takes 1.1 degrees more than it is planned with, and at 184 kt 1.8.
#[test]
fn a_turn_stays_where_no_other_has_room_until_it_takes_too_much_bank() {
    let corner = Corner {
        airspeed_kt: 146.0,
        ..CORNERS[4]
    };
    for (more_kt, stays) in [(1.7, true), (5.0, true), (8.0, false)] {
        let mut flight = shortly_before(corner);
        let mut moving = flight.known();
        let drawn = flight.flown.row().next.turning;
        let bank_deg = turn_bank_deg(corner.airspeed_kt + WIND_KT, flight.radius_nm());
        assert!((bank_deg - corner.bank_deg).abs() < 0.01, "{bank_deg}");
        moving.pace.airspeed_kt += more_kt;
        flight.step(&moving);
        let kept = drawn.filter(|_| stays);
        assert_eq!(flight.flown.row().next.turning, kept, "{more_kt}");
    }
}

#[test]
fn the_count_does_not_go_back_where_a_turn_loses_its_room() {
    for less_kt in 0..20 {
        let corner = Corner {
            airspeed_kt: CORNERS[4].airspeed_kt - f64::from(less_kt),
            ..CORNERS[4]
        };
        for gain_kt_s in [0.4, 0.6, 1.0] {
            let seen = round(corner, Change::Speed(gain_kt_s));
            assert_eq!(seen.counted_back, 0, "{corner:?} {gain_kt_s}: {seen:?}");
            let is_kept = seen.moved_at_s.is_none_or(|left_s| left_s > KEPT_S);
            assert!(is_kept, "{corner:?} {gain_kt_s}: {seen:?}");
        }
    }
}

/// A faster aircraft, or one that may bank less, could not fly the turn as it is drawn, and another
/// leg behind it takes another turn.
#[test]
fn a_turn_is_drawn_anew_shortly_before_it_where_it_has_to_be() {
    let mut flight = shortly_before(CORNERS[0]);
    let drawn_nm = flight.radius_nm();
    let mut moving = flight.known();
    moving.pace.limit_deg = TURNING.bank_deg + TURNING.margin_deg - 1.5;
    flight.step(&moving);
    assert!(flight.radius_nm() > drawn_nm + 0.05);

    let mut flight = shortly_before(CORNERS[0]);
    let mut moving = flight.known();
    moving.pace.airspeed_kt += 10.0;
    flight.step(&moving);
    assert!(flight.radius_nm() > drawn_nm + 0.05);

    let mut flight = shortly_before(CORNERS[0]);
    let mut moving = flight.known();
    moving.pace.airspeed_kt -= 30.0;
    flight.step(&moving);
    assert!((flight.radius_nm() - drawn_nm).abs() < 1e-9);
    flight.flown.plan_again();
    flight.step(&moving);
    assert!(flight.radius_nm() < drawn_nm - 0.05);
}
