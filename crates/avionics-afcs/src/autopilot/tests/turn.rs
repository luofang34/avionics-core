// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The turn to the selected heading, which a deck keeps between two steps.

use avionics_base::command::carry_out;
use avionics_base::step::Clock;
use avionics_base::time::STEP;

use super::super::Autopilot;
use super::flight::Flight;
use super::given::{self, MAGNETIC_EAST_DEG, NOW, cruise};
use crate::inputs::{Given, Inputs};
use crate::installation::tests::decks::FIRST;
use crate::keys::Key;
use crate::modes::Lateral;

/// The turn that is given back in each of three steps with the wings level, where a deck writes
/// `spoil` into what is read in the second.
fn turns_deg(spoil: fn(&mut Inputs)) -> [Option<f64>; 3] {
    let mut autopilot = Autopilot::tested(FIRST.checked().unwrap());
    let mut inputs = cruise();
    let given = Given {
        now: NOW,
        inputs: &inputs,
    };
    let _answer = carry_out(&mut autopilot, &Key::Autopilot, &given).unwrap();
    inputs.selected.heading_deg += 40.0;
    let mut clock = Clock::new();
    let mut now = NOW;
    [false, true, false].map(|is_spoilt| {
        now = now.after(STEP);
        let mut read = given::read_anew(&inputs, now);
        if is_spoilt {
            spoil(&mut read);
        }
        let answer = autopilot.step(&clock.tick(now).unwrap(), &read);
        // As a deck does it: without an answer the turn stays as it is.
        let kept_deg = &mut inputs.selected.heading_turn_deg;
        *kept_deg = answer.heading_turn_deg.unwrap_or(*kept_deg);
        let shown = autopilot.shown();
        assert!(shown.is_engaged && !shown.servos.has_system_failed);
        assert_eq!(shown.director.unwrap().lateral, Lateral::Roll);
        answer.heading_turn_deg
    })
}

/// No command comes from a heading that no mode follows, so nothing else stops the turn: a deck
/// that kept one that is no number would give it back for ever.
#[test]
fn a_turn_that_is_no_number_is_not_given_back() {
    let spoilt: [fn(&mut Inputs); 3] = [
        |read| read.selected.heading_turn_deg = f64::NAN,
        |read| read.selected.heading_deg = f64::NAN,
        |read| read.selected.heading_deg = f64::INFINITY,
    ];
    for spoil in spoilt {
        assert_eq!(turns_deg(spoil), [Some(40.0), None, Some(40.0)]);
    }
}

/// What happens to the turn before its key is pressed, or after, in degrees to the right.
#[derive(Debug, Clone, Copy)]
enum Turned {
    /// The crew turns the bug.
    Bug(i32),
    /// The aircraft turns.
    Aircraft(i32),
}

/// An aircraft that turns, and a crew that turns the bug, a degree at a step.
struct Turning {
    flight: Flight,
    heading_deg: f64,
}

impl Turning {
    /// The autopilot flies to the east with the bug ahead.
    fn begun() -> Self {
        let mut flight = Flight::of(FIRST);
        flight.press(Key::Autopilot).unwrap();
        Self {
            flight,
            heading_deg: MAGNETIC_EAST_DEG,
        }
    }

    /// The aircraft flies on, turned by so much from its heading.
    fn swing(&mut self, by_deg: f64) {
        given::heads_to(&mut self.flight.inputs, self.heading_deg + by_deg);
        self.flight.step();
    }

    fn bug(&mut self, by_deg: f64) {
        let selected = &mut self.flight.inputs.selected;
        selected.heading_deg += by_deg;
        selected.heading_turn_deg += by_deg;
    }

    fn turn(&mut self, turned: Turned) {
        let (Turned::Bug(deg) | Turned::Aircraft(deg)) = turned;
        for _ in 0..deg.abs() {
            let by_deg = f64::from(deg.signum());
            match turned {
                Turned::Bug(_) => self.bug(by_deg),
                Turned::Aircraft(_) => self.heading_deg += by_deg,
            }
            self.swing(0.0);
        }
    }

    /// The turn that is left once the key is pressed, and the side to which the wings go down.
    fn follow(&mut self) -> (f64, f64) {
        self.flight.press(Key::Heading).unwrap();
        for _ in 0..200 {
            self.flight.step();
        }
        let director = self.flight.shown().director.unwrap();
        assert_eq!(director.lateral, Lateral::Heading);
        let bank_deg = director.commands.unwrap().roll_deg;
        let turn_deg = self.flight.inputs.selected.heading_turn_deg;
        (turn_deg, bank_deg.signum())
    }
}

/// The section "Changing the Selected Heading" of the guide 190-02472-00 Rev. G: the aircraft turns
/// the way the bug was moved, even by more than half a circle. That it turned away itself under
/// another mode is no movement of the bug.
#[test]
fn only_the_crew_makes_the_turn_longer_than_half_a_circle() {
    use Turned::{Aircraft, Bug};
    let turns: [(&[Turned], f64); 10] = [
        (&[Bug(200)], 200.0),
        (&[Bug(-300)], -300.0),
        (&[Bug(340)], -20.0),
        (&[Aircraft(-200)], -160.0),
        (&[Aircraft(181)], 179.0),
        (&[Bug(100), Aircraft(-100)], -160.0),
        (&[Aircraft(-100), Bug(100)], 200.0),
        // The way that the crew has chosen stays, with what the aircraft adds to it.
        (&[Bug(200), Aircraft(-60)], 260.0),
        (&[Bug(200), Aircraft(60)], 140.0),
        // A bug that is turned back is meant to be where it is.
        (&[Bug(200), Bug(-30), Aircraft(-60)], -130.0),
    ];
    for (turned, expected_deg) in turns {
        let mut turning = Turning::begun();
        for turned in turned {
            turning.turn(*turned);
        }
        let expected = (expected_deg, expected_deg.signum());
        assert_eq!(turning.follow(), expected, "{turned:?}");
    }
}

/// An aircraft in gusts heads a little to either side all the time. Where the bug is about half a
/// circle away that must not turn the way round that the crew is just choosing.
#[test]
fn a_gust_does_not_turn_the_way_round_that_the_crew_chooses() {
    for side in [1.0, -1.0] {
        for gust_deg in [0.3, 2.0, 4.0] {
            let mut turning = Turning::begun();
            for _ in 0..200 {
                turning.bug(side);
                for part in [0.5, 1.0, 0.0, -0.7, -1.0, -0.2] {
                    turning.swing(gust_deg * part);
                }
            }
            turning.swing(0.0);
            assert_eq!(turning.follow(), (200.0 * side, side), "{gust_deg}");
        }
    }
}

/// The aircraft banks the other way as the key is pressed, and swings on past half a circle before
/// it turns.
#[test]
fn an_aircraft_that_follows_the_bug_turns_on_to_its_side() {
    let mut turning = Turning::begun();
    turning.turn(Turned::Bug(175));
    assert_eq!(turning.follow(), (175.0, 1.0));
    for (swung_deg, left_deg) in [(-12, 187.0), (20, 167.0)] {
        turning.turn(Turned::Aircraft(swung_deg));
        assert_eq!(turning.flight.inputs.selected.heading_turn_deg, left_deg);
    }
}
