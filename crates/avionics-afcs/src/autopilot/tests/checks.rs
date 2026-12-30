// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot finds out about its servos and about the trim switch.

use core::time::Duration;

use avionics_base::cause::{AutopilotCause, What};
use avionics_base::readings::{TrimSwitch, TrimWay};
use avionics_base::time::STEP;

use super::flight::Flight;
use super::given;
use crate::demand::TrimDemand;
use crate::inputs::Controller;
use crate::installation::Installation;
use crate::installation::tests::decks::FIRST;
use crate::keys::{Key, Refusal};
use crate::shown::{ServoTest, TrimShown};

/// An aircraft whose servos have to pass their test within a minute, with nobody at the disconnect
/// button.
fn strict() -> Installation {
    let mut of = FIRST;
    of.alerts.test.fails_after = Some(Duration::from_secs(60));
    of.alerts.test.fails_by_button = true;
    of
}

/// Its servos have just been given new power.
fn powered_anew(of: Installation) -> Flight {
    let mut flight = Flight::of(of);
    give_new_power(&mut flight);
    flight
}

fn give_new_power(flight: &mut Flight) {
    for controller in [Controller::Unpowered, Controller::Works] {
        flight.inputs.units.autopilot = controller;
        flight.step();
    }
}

fn test(flight: &Flight) -> ServoTest {
    flight.shown().servos.test
}

/// How it ends, and after how many steps.
fn outcome(flight: &mut Flight) -> (ServoTest, u128) {
    let mut steps = 0;
    while test(flight) == ServoTest::Runs {
        assert!(steps < 6_000, "it does not end");
        steps += 1;
        flight.step();
    }
    (test(flight), steps)
}

const fn steps(time: Duration) -> u128 {
    time.as_millis() / STEP.as_millis()
}

/// The supplement, section 7, "Preflight Test": the servos test themselves whenever they get power,
/// and that includes the breaker that is pushed in again in flight.
#[test]
fn servos_that_have_lost_their_power_test_themselves_again() {
    let mut flight = Flight::of(FIRST);
    flight.press(Key::Autopilot).unwrap();
    flight.inputs.units.autopilot = Controller::Unpowered;
    flight.step();
    assert!(!flight.shown().is_engaged);
    assert_eq!(test(&flight), ServoTest::NotBegun);
    flight.inputs.units.autopilot = Controller::Works;
    flight.step();
    let runs = FIRST.alerts.test.runs;
    for _ in 0..runs.as_millis() / STEP.as_millis() {
        assert_eq!(test(&flight), ServoTest::Runs);
        assert_eq!(flight.press(Key::Autopilot), Err(Refusal::TestRuns));
        flight.step();
    }
    assert_eq!(test(&flight), ServoTest::Passed);
    flight.press(Key::Autopilot).unwrap();
    assert!(flight.shown().is_engaged);
}

#[test]
fn servos_that_are_late_fail_their_test_where_it_has_an_end() {
    let of = strict();
    let after = of.alerts.test.fails_after.unwrap();
    let mut flight = powered_anew(of);
    flight.find_servos(false);
    // One of the steps went by while they were looked for.
    assert_eq!(outcome(&mut flight), (ServoTest::Failed, steps(after) - 1));
    // They come too late.
    flight.find_servos(true);
    assert_eq!(test(&flight), ServoTest::Failed);
    assert_eq!(flight.press(Key::Autopilot), Err(Refusal::TestFailed));

    // Elsewhere they are waited for.
    let mut flight = powered_anew(FIRST);
    flight.find_servos(false);
    for _ in 0..steps(after) * 2 {
        flight.step();
    }
    assert_eq!(test(&flight), ServoTest::Runs);
    flight.find_servos(true);
    assert_eq!(test(&flight), ServoTest::Passed);
}

/// The time that a deck has missed counts for the test, whichever way it ends.
#[test]
fn the_test_of_the_servos_ends_over_a_gap_in_time() {
    let mut flight = powered_anew(FIRST);
    flight.step_after(FIRST.alerts.test.runs);
    assert_eq!(test(&flight), ServoTest::Passed);

    let of = strict();
    let mut flight = powered_anew(of);
    flight.inputs.servos = given::servos(false);
    flight.step_after(of.alerts.test.fails_after.unwrap());
    assert_eq!(test(&flight), ServoTest::Failed);
}

/// 190-02177-03_b, section 7.6: nobody presses the disconnect button during the test, and only new
/// power for the servos begins another one.
#[test]
fn the_disconnect_button_fails_the_test_where_the_rules_say_so() {
    let mut flight = powered_anew(strict());
    flight.inputs.yoke = given::yoke(true, false);
    flight.step();
    assert_eq!(test(&flight), ServoTest::Failed);
    flight.inputs.yoke = given::yoke(false, false);
    flight.step();
    assert_eq!(flight.press(Key::Autopilot), Err(Refusal::TestFailed));
    let failed = What::Autopilot(AutopilotCause::TestFailed);
    assert!(flight.causes().iter().any(|cause| cause.what() == failed));

    give_new_power(&mut flight);
    let runs = strict().alerts.test.runs;
    assert_eq!(outcome(&mut flight), (ServoTest::Passed, steps(runs)));
    // It has passed, and the button has its other use again.
    flight.inputs.yoke = given::yoke(true, false);
    flight.step();
    assert_eq!(test(&flight), ServoTest::Passed);

    let mut flight = powered_anew(FIRST);
    flight.inputs.yoke = given::yoke(true, false);
    assert_eq!(outcome(&mut flight), (ServoTest::Passed, steps(runs)));
}

const FREE: TrimSwitch = TrimSwitch {
    arm: false,
    up: false,
    down: false,
};
const ARM: TrimSwitch = TrimSwitch { arm: true, ..FREE };
const UP: TrimSwitch = TrimSwitch { up: true, ..FREE };
const BOTH: TrimSwitch = TrimSwitch { arm: true, ..UP };

const RUNS_UP: TrimDemand = TrimDemand::ByHand {
    way: TrimWay::NoseUp,
    rate: 1.0,
};

/// Flies on for `time` with the trim switch held like this. Whether the trim runs then, and how it
/// is shown.
fn hold(flight: &mut Flight, switch: TrimSwitch, time: Duration) -> (TrimDemand, TrimShown) {
    flight.inputs.yoke = given::switch(switch);
    for _ in 0..steps(time) {
        flight.step();
    }
    (flight.autopilot.demand().trim, flight.shown().servos.trim)
}

/// 190-02177-03_b, section 7.2: one half of the switch that is held alone for too long takes the
/// trim from both, until both are free.
#[test]
fn half_a_trim_switch_that_sticks_takes_the_trim_away_until_all_of_it_is_free() {
    let after = Duration::from_secs(3);
    let mut of = FIRST;
    of.alerts.switch_stuck_after = Some(after);
    let (stuck, off) = (TrimShown::SwitchStuck, TrimDemand::Off);
    for (half, rest) in [(ARM, UP), (UP, ARM)] {
        let mut flight = Flight::of(of);
        // A crew that moves both halves is never quite at once with them.
        assert_eq!(hold(&mut flight, half, after), (off, TrimShown::Works));
        assert_eq!(hold(&mut flight, BOTH, STEP), (RUNS_UP, TrimShown::Works));
        assert_eq!(hold(&mut flight, half, after), (off, TrimShown::Works));
        assert_eq!(hold(&mut flight, half, STEP), (off, stuck));
        let told = What::Autopilot(AutopilotCause::TrimSwitchStuck);
        assert!(flight.causes().iter().any(|cause| cause.what() == told));
        for switch in [BOTH, rest, half] {
            assert_eq!(hold(&mut flight, switch, STEP), (off, stuck), "{switch:?}");
        }
        assert_eq!(hold(&mut flight, FREE, STEP), (off, TrimShown::Works));
        assert_eq!(hold(&mut flight, BOTH, STEP), (RUNS_UP, TrimShown::Works));
    }
}

#[test]
fn a_trim_switch_that_nobody_watches_does_not_stick() {
    let mut flight = Flight::of(FIRST);
    let long = Duration::from_secs(60);
    let works = TrimShown::Works;
    assert_eq!(hold(&mut flight, UP, long), (TrimDemand::Off, works));
    assert_eq!(hold(&mut flight, BOTH, STEP), (RUNS_UP, works));
}

/// The trim that the autopilot runs by itself does not come through the switch.
#[test]
fn a_stuck_trim_switch_leaves_the_trim_to_the_autopilot() {
    let mut of = FIRST;
    of.alerts.switch_stuck_after = Some(Duration::from_secs(3));
    let mut flight = Flight::of(of);
    flight.press(Key::Autopilot).unwrap();
    let held = hold(&mut flight, UP, Duration::from_secs(4));
    assert_eq!(held, (TrimDemand::Automatic, TrimShown::SwitchStuck));
}

/// What the autopilot has watched is forgotten without power, like all that it knows.
#[test]
fn new_power_watches_the_trim_switch_anew() {
    let mut of = FIRST;
    of.alerts.switch_stuck_after = Some(Duration::from_secs(3));
    let mut flight = Flight::of(of);
    hold(&mut flight, UP, Duration::from_secs(4));
    give_new_power(&mut flight);
    assert_eq!(flight.shown().servos.trim, TrimShown::Works);
    hold(&mut flight, UP, Duration::from_secs(4));
    assert_eq!(flight.shown().servos.trim, TrimShown::SwitchStuck);
}
