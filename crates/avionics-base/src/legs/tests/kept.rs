// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The turn at the end of a leg stays where it is in the last seconds before it.

use crate::earth::wrap_180;
use crate::legs::trial::{Tour, Trial};
use crate::legs::{Leg, Moving, Segment, Steer, Turning, Wind, turn_bank_deg};

use super::{PLACES, fix};

const STEP_S: f64 = 0.25;
/// The turn is not planned again for a slower aircraft from so many seconds before it on.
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
    /// The aircraft loses a knot in every second from 25 seconds before the turn on, thirty in all.
    Slower,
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
    /// The airspeed that it has lost, knots.
    lost_kt: f64,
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
            lost_kt: 0.0,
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
            Change::Slower => {
                let left_s = self.left_s(&self.known());
                if left_s.is_none_or(|left_s| left_s < 25.0) && self.lost_kt < 30.0 {
                    self.lost_kt += STEP_S;
                    self.aircraft.airspeed_kt -= STEP_S;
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
    /// So often the turn was moved away for a slower aircraft before the last seconds.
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
    // The speed that the turn is drawn for.
    let mut drawn_kt = corner.airspeed_kt + WIND_KT;
    loop {
        assert!(flight.time_s < 600.0, "{corner:?} {change:?}: {seen:?}");
        flight.change(change);
        let moving = flight.known();
        let (left_s, before_nm) = (flight.left_s(&moving), flight.radius_nm());
        flight.step(&moving);
        if flight.flown.leg() > 0 {
            return seen;
        }
        let radius_nm = flight.radius_nm();
        let kt = moving.pace.airspeed_kt + moving.pace.wind.kt;
        let is_moved_away = radius_nm < before_nm && kt < drawn_kt;
        if (radius_nm - before_nm).abs() > 1e-9 {
            drawn_kt = kt;
        }
        if let Some(left_s) = left_s.filter(|_| is_moved_away) {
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
    let slower = CORNERS.map(|corner| (corner, Change::Slower, round(corner, Change::Slower)));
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
    for phase in [2.0, 5.0, 10.0, 11.0] {
        let seen = round(corner, Change::Gusts(5.0, phase));
        let missed = (seen.counted_back, seen.left_out);
        assert_eq!(missed, (0, 0), "{phase}: {seen:?}");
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

/// A faster aircraft, or one that may bank less, could not fly the turn as it is drawn, and another
/// leg behind it takes another turn.
#[test]
fn a_turn_is_drawn_anew_shortly_before_it_where_it_has_to_be() {
    let shortly_before = || {
        let mut flight = Approaching::new(CORNERS[0]);
        let is_far = |left_s| left_s > KEPT_S - 4.0;
        while flight.left_s(&flight.known()).is_some_and(is_far) {
            flight.step(&flight.known());
            flight.steer();
        }
        flight
    };
    let mut flight = shortly_before();
    let drawn_nm = flight.radius_nm();
    let mut moving = flight.known();
    moving.pace.limit_deg = TURNING.bank_deg + TURNING.margin_deg - 1.5;
    flight.step(&moving);
    assert!(flight.radius_nm() > drawn_nm + 0.05);

    let mut flight = shortly_before();
    let mut moving = flight.known();
    moving.pace.airspeed_kt += 10.0;
    flight.step(&moving);
    assert!(flight.radius_nm() > drawn_nm + 0.05);

    let mut flight = shortly_before();
    let mut moving = flight.known();
    moving.pace.airspeed_kt -= 30.0;
    flight.step(&moving);
    assert!((flight.radius_nm() - drawn_nm).abs() < 1e-9);
    flight.flown.plan_again();
    flight.step(&moving);
    assert!(flight.radius_nm() < drawn_nm - 0.05);
}
