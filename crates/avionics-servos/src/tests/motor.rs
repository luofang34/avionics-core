// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The motor of the pitch trim.

use avionics_afcs::demand::{ServoDemand, TrimDemand};
use avionics_base::readings::TrimWay;
use avionics_base::time::{STEP, Time};

use super::{GAINS, NO_HANDS, NOW, asked, by_hand, gains, level, steps};
use crate::{CheckedGains, Controls, Gains, Servos};

/// An aircraft whose nose does not follow, so that the elevator servo has to hold it.
struct Stubborn {
    servos: Servos,
    controls: Controls,
    now: Time,
}

impl Stubborn {
    fn with(gains: CheckedGains) -> Self {
        Self {
            servos: Servos::new(gains),
            controls: Controls::default(),
            now: NOW,
        }
    }

    /// Flies on for `seconds` as `asked` from where the controls stand.
    fn fly(&mut self, asked: &ServoDemand, seconds: f64) {
        let begun = self.now.since(NOW).unwrap();
        for now in steps(seconds).map(|now| now.after(begun)) {
            self.now = now;
            let moved = (self.servos).drive(asked, &NO_HANDS, &level(now), self.controls);
            self.controls = moved.unwrap_or(self.controls);
        }
    }
}

#[test]
fn the_motor_stands_still_while_it_must_not_run_by_itself() {
    let runs = asked(0.0, 5.0);
    let stands = ServoDemand {
        trim: TrimDemand::Off,
        ..runs
    };
    let mut flight = Stubborn::with(gains());
    flight.fly(&stands, 10.0);
    assert_eq!(flight.controls.trim, 0.0);
    assert!(flight.controls.pitch > 0.0, "the elevator is still flown");
    let [_, held] = flight.servos.efforts();
    assert!(held > 0.5, "what it holds is told: {held}");

    flight.fly(&runs, 1.0);
    let trimmed = flight.controls.trim;
    assert!((trimmed - 0.03).abs() < 1e-9, "it trims as soon as it may");
    flight.fly(&stands, 1.0);
    assert_eq!(flight.controls.trim, trimmed, "and stops where it is");
}

/// Whoever flies: the crew runs the motor with the switch, and it stands still when it is let go.
#[test]
fn the_switch_runs_the_motor_with_the_autopilot_and_without() {
    let switch = |way, rate| by_hand(way, rate).trim;
    for follow in [None, asked(0.0, 5.0).follow] {
        for (trim, wanted) in [
            (switch(TrimWay::NoseUp, 1.0), 0.06),
            (switch(TrimWay::NoseUp, 0.5), 0.03),
            (switch(TrimWay::NoseDown, 1.0), -0.06),
            (TrimDemand::Off, 0.0),
        ] {
            let asked = ServoDemand {
                power: true,
                follow,
                trim,
                ..ServoDemand::default()
            };
            let mut flight = Stubborn::with(gains());
            flight.fly(&asked, 1.0);
            let Controls { roll, pitch, trim } = flight.controls;
            assert!((trim - wanted).abs() < 1e-9, "{asked:?}: {trim}");
            assert_eq!(pitch > 0.0, follow.is_some());
            assert_eq!(flight.servos.are_engaged(), follow.is_some());
            assert_eq!(roll, 0.0);
        }
    }
}

/// What the elevator holds for a moment is no reason to trim, and once the motor runs it goes on until
/// there is little left to hold.
#[test]
fn the_motor_goes_by_what_the_elevator_holds_for_long() {
    // It holds a fiftieth or so for each degree, and no more with time.
    let gains = Gains {
        pitch: [0.03, 0.0],
        ..GAINS
    };
    let mut flight = Stubborn::with(gains.checked().unwrap());
    let mut trims = |pitch_deg: f64, seconds: f64| {
        let before = flight.controls.trim;
        flight.fly(&asked(0.0, pitch_deg), seconds);
        flight.controls.trim - before
    };
    assert_eq!(trims(2.0, 20.0), 0.0, "0.048 is below what starts it");
    assert_eq!(trims(5.0, 0.1), 0.0, "0.12, but not for long yet");
    assert!(trims(5.0, 5.0) > 0.03, "it runs");
    trims(1.0, 10.0);
    let runs = trims(1.0, 1.0);
    assert!(
        (runs - 0.03).abs() < 1e-9,
        "0.024 is above what stops it: {runs}"
    );
    trims(0.5, 10.0);
    assert_eq!(trims(0.5, 1.0), 0.0, "and 0.012 is below");
}

#[test]
fn the_trim_stops_at_the_end_of_its_way() {
    for sign in [1.0, -1.0] {
        let mut flight = Stubborn::with(gains());
        flight.fly(&asked(0.0, sign * 5.0), 60.0);
        assert_eq!(flight.controls.trim, sign);
    }
}

/// Whoever sends the trim has to know it, for at the end of its way the trim stands and the motor does
/// not.
#[test]
fn it_is_told_whether_the_motor_runs() {
    let off = |trim| ServoDemand {
        trim,
        ..asked(0.0, 5.0)
    };
    let switch = by_hand(TrimWay::NoseUp, 1.0);
    let with_switch = off(switch.trim);
    let mut flight = Stubborn::with(gains());
    assert!(!flight.servos.is_trimming());
    for (asked, seconds, runs, why) in [
        (asked(0.0, 5.0), 0.1, false, "the elevator holds little yet"),
        (asked(0.0, 5.0), 5.0, true, "it runs by itself"),
        (off(TrimDemand::Off), 0.0, false, "it must not"),
        (with_switch, 0.0, true, "the crew has it run"),
        (switch, 60.0, true, "against the end of its way"),
        (by_hand(TrimWay::NoseUp, 0.0), 0.0, false, "at no speed"),
        (asked(0.0, 5.0), 60.0, true, "by itself against the end"),
        (ServoDemand::default(), 0.0, false, "nothing is asked for"),
    ] {
        flight.now = flight.now.after(STEP);
        flight.fly(&asked, seconds);
        assert_eq!(flight.servos.is_trimming(), runs, "{why}");
    }
    assert_eq!(flight.controls.trim, 1.0);
}
