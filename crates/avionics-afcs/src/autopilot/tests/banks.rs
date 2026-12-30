// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How steeply an aircraft is flown whose turns are not those of the standard rate.

use avionics_base::earth::{wrap_180, wrap_360};
use avionics_base::time::STEP;

use super::super::turns::standard_rate_deg;
use super::flight::Flight;
use super::given::{self, TRUE_AIRSPEED_KT, magnetic_deg};
use crate::inputs::{Guide, Inputs, Steering};
use crate::installation::tests::decks::FIRST;
use crate::installation::{Installation, TurnBank};
use crate::keys::Key;
use crate::modes::Lateral;

/// Bank of the steep turns and of the shallow ones, degrees.
const STEEP_DEG: f64 = 22.0;
const SHALLOW_DEG: f64 = 10.0;
/// It banks no faster, degrees a second.
const ROLL_DPS: f64 = 20.0;

/// An aircraft that turns steeply toward a heading and onto a course, and banks little along one.
fn steep() -> Installation {
    let mut of = FIRST;
    of.fitted.vor_approach = true;
    of.banks.to_heading = TurnBank::Most(STEEP_DEG);
    of.banks.onto_course = TurnBank::Most(STEEP_DEG);
    of.banks.along_course = TurnBank::Most(SHALLOW_DEG);
    of
}

/// A line over the ground, and what shows it.
#[derive(Clone, Copy)]
struct Line {
    lateral: Lateral,
    true_deg: f64,
    /// One of its points, nautical miles to the east and to the north.
    through: [f64; 2],
    /// Full scale of the needle, nautical miles.
    full_nm: f64,
}

/// The key for the course of a line.
const fn key_of(lateral: Lateral) -> Key {
    match lateral {
        Lateral::VorApproach => Key::Approach,
        _ => Key::Navigation,
    }
}

/// An aircraft in still air that banks as the director asks.
struct Flown {
    flight: Flight,
    line: Line,
    bank_deg: f64,
    true_deg: f64,
    speed_kt: f64,
    /// Where it is, nautical miles to the east and to the north.
    at: [f64; 2],
}

impl Line {
    /// How far `at` is to the right of it, nautical miles.
    fn beside_nm(&self, at: [f64; 2]) -> f64 {
        let (sin, cos) = self.true_deg.to_radians().sin_cos();
        (at[0] - self.through[0]) * cos - (at[1] - self.through[1]) * sin
    }

    /// What is read `beside_nm` to the right of it.
    fn read(&self, beside_nm: f64) -> Inputs {
        let mut inputs = match self.lateral {
            Lateral::Vor | Lateral::VorApproach => given::on_radial(),
            Lateral::Localizer | Lateral::BackCourse => given::by_localizer(0.0, 0.6),
            _ => given::along_plan(0.0),
        };
        let shown = inputs.course.as_mut().unwrap();
        // The needle and the course are those of the front course.
        let way = if self.lateral == Lateral::BackCourse {
            -1.0
        } else {
            1.0
        };
        let front_deg = self.true_deg + 90.0 * (1.0 - way);
        shown.course_deg = wrap_360(magnetic_deg(front_deg));
        shown.beside_nm = Some(way * beside_nm);
        shown.needle = Some((-way * beside_nm / self.full_nm).clamp(-1.0, 1.0));
        if shown.guide == Guide::Gps {
            inputs.plan.as_mut().unwrap().steering = Some(Steering::Line {
                course_deg: self.true_deg,
                beside_nm,
                bend_nm: None,
            });
        }
        inputs
    }
}

impl Flown {
    /// To the north, on the way to `line`, with the autopilot engaged.
    fn toward(line: Line, of: Installation) -> Self {
        let mut flown = Self {
            flight: Flight::of(of),
            line,
            bank_deg: 0.0,
            true_deg: 0.0,
            speed_kt: TRUE_AIRSPEED_KT,
            at: [0.0, 0.0],
        };
        flown.go_on();
        flown.flight.press(Key::Autopilot).unwrap();
        flown
    }

    fn beside_nm(&self) -> f64 {
        self.line.beside_nm(self.at)
    }

    /// Flies on by a step, and returns the bank that is asked for.
    fn go_on(&mut self) -> f64 {
        let dt_s = STEP.as_secs_f64();
        let mut inputs = self.line.read(self.beside_nm());
        given::turns(&mut inputs, [self.bank_deg, self.true_deg], self.speed_kt);
        inputs.selected = self.flight.inputs.selected;
        self.flight.inputs = inputs;
        self.flight.step();
        let director = self.flight.shown().director;
        let asked_deg = director.map_or(0.0, |on| on.commands.unwrap().roll_deg);
        let most_deg = ROLL_DPS * dt_s;
        self.bank_deg += (asked_deg - self.bank_deg).clamp(-most_deg, most_deg);
        let speed_nm = self.speed_kt / 3_600.0 * dt_s;
        let turn_dps = 1_091.0 * self.bank_deg.to_radians().tan() / self.speed_kt;
        self.true_deg = wrap_360(self.true_deg + turn_dps * dt_s);
        let (sin, cos) = self.true_deg.to_radians().sin_cos();
        self.at = [self.at[0] + speed_nm * sin, self.at[1] + speed_nm * cos];
        asked_deg
    }

    /// Flies on for `seconds`, and returns the steepest bank that is asked for.
    fn steepest_deg(&mut self, seconds: u32) -> f64 {
        let steps = seconds * 1_000 / u32::try_from(STEP.as_millis()).unwrap();
        (0..steps).fold(0.0, |most: f64, _| most.max(self.go_on().abs()))
    }

    fn is_on(&self) -> bool {
        let off_deg = wrap_180(self.true_deg - self.line.true_deg).abs();
        let lateral = self.flight.shown().director.unwrap().lateral;
        lateral == self.line.lateral && self.beside_nm().abs() < 0.02 && off_deg < 1.0
    }
}

fn is_near(is_deg: f64, wanted_deg: f64) -> bool {
    (is_deg - wanted_deg).abs() < 1.0e-6
}

/// Lines to the east, two and a half miles ahead of the aircraft, for each mode that follows one.
fn lines() -> [Line; 5] {
    let modes = [
        Lateral::Gps,
        Lateral::Vor,
        Lateral::VorApproach,
        Lateral::Localizer,
        Lateral::BackCourse,
    ];
    modes.map(|lateral| Line {
        lateral,
        // A localizer is flown back by who is headed more than 105 degrees off its front course.
        true_deg: if lateral == Lateral::BackCourse {
            74.0
        } else {
            90.0
        },
        through: [0.0, 2.5],
        full_nm: 2.0,
    })
}

/// The turn onto a course is a steep one. Then little bank is enough, however far a gust carries
/// the aircraft, until another course is flown.
#[test]
fn a_course_is_turned_onto_steeply_and_followed_with_little_bank() {
    for line in lines() {
        let told = line.lateral;
        let mut flown = Flown::toward(line, steep());
        flown.flight.press(key_of(told)).unwrap();
        assert!(is_near(flown.steepest_deg(240), STEEP_DEG), "{told:?}");
        assert!(flown.is_on(), "{told:?}: {} nm", flown.beside_nm());
        flown.at[1] -= 0.8;
        assert!(is_near(flown.steepest_deg(240), SHALLOW_DEG), "{told:?}");
        assert!(flown.is_on(), "{told:?}: {} nm", flown.beside_nm());
        flown.line.true_deg -= 60.0;
        flown.line.through = flown.at;
        assert!(is_near(flown.steepest_deg(240), STEEP_DEG), "{told:?}");
        assert!(flown.is_on(), "{told:?}: {} nm", flown.beside_nm());
    }
}

/// An aircraft that comes at 45 degrees flies on for a while after the needle has come within a
/// dot, and asks for no bank. It has not come onto the course by that: a fast one would be carried
/// across with the little bank that is enough along it.
#[test]
fn the_turn_is_not_over_before_it_has_begun() {
    for line in lines() {
        let mut flown = Flown::toward(line, steep());
        flown.speed_kt = 200.0;
        flown.true_deg = line.true_deg - 45.0;
        flown.at = [0.0, 0.5];
        flown.go_on();
        flown.flight.press(key_of(line.lateral)).unwrap();
        let steepest_deg = flown.steepest_deg(240);
        assert!(steepest_deg > SHALLOW_DEG, "{steepest_deg}");
        assert!(flown.is_on(), "{:?}", line.lateral);
    }
}

/// A turn with less bank is a wider one, and begins sooner.
#[test]
fn the_turn_onto_a_course_begins_where_its_bank_needs_it() {
    for bank_deg in [SHALLOW_DEG, 14.0, STEEP_DEG] {
        let mut of = steep();
        of.banks.onto_course = TurnBank::Most(bank_deg);
        let line = Line {
            full_nm: 0.3,
            ..lines()[0]
        };
        let mut flown = Flown::toward(line, of);
        flown.flight.press(Key::Navigation).unwrap();
        let mut across_nm: f64 = 0.0;
        for _ in 0..240 * 50 {
            flown.go_on();
            // It comes from the right, and is to the left where it has gone too far.
            across_nm = across_nm.max(-flown.beside_nm());
        }
        assert!(flown.is_on(), "{bank_deg}: {} nm", flown.beside_nm());
        assert!(across_nm < 0.05, "{bank_deg}: {across_nm} nm");
    }
}

/// 190-02177-03_b, section 7.4: a radial is followed with more sensitivity on an approach. So an
/// aircraft beside it comes back sooner, and does not swing across.
#[test]
fn a_radial_is_followed_more_closely_on_an_approach() {
    let [slow, quick] = [Lateral::Vor, Lateral::VorApproach].map(|lateral| {
        let line = Line {
            lateral,
            ..lines()[1]
        };
        let mut flown = Flown::toward(line, steep());
        flown.flight.press(key_of(lateral)).unwrap();
        flown.steepest_deg(240);
        assert!(flown.is_on(), "{lateral:?}: {} nm", flown.beside_nm());
        flown.at[1] -= 0.2;
        let (mut steps_back, mut across_nm) = (None, 0.0_f64);
        for step in 0..120 * 50 {
            flown.go_on();
            if flown.beside_nm() < 0.02 {
                steps_back = steps_back.or(Some(step));
            }
            across_nm = across_nm.max(-flown.beside_nm());
        }
        assert!(across_nm < 0.01, "{lateral:?}: {across_nm} nm");
        steps_back.unwrap()
    });
    assert!(quick * 5 < slow * 4, "{quick} of {slow} steps");
}

#[test]
fn a_heading_is_turned_to_with_its_own_bank() {
    for (of, wanted_deg) in [
        (steep(), STEEP_DEG),
        (FIRST, standard_rate_deg(TRUE_AIRSPEED_KT)),
    ] {
        for key in [Key::Heading, Key::Track] {
            let mut flown = Flown::toward(lines()[0], of);
            flown.flight.inputs.selected.heading_deg = magnetic_deg(100.0);
            flown.flight.press(key).unwrap();
            assert!(is_near(flown.steepest_deg(60), wanted_deg), "{key:?}");
        }
    }
}
