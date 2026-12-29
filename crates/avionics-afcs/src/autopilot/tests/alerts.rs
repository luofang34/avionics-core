// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What lets go of the controls by itself, and what the crew can do then.
//!
//! The sections are those of the pilot's guide 190-02472-00 Rev. G, and of the supplement
//! 190-02291-02 Rev. 11.

use avionics_base::time::STEP;

use super::flight::Flight;
use crate::inputs::Controller;
use crate::installation::tests::decks::FIRST;
use crate::keys::{Key, Refusal};
use crate::shown::{Disconnected, ServoTest};

/// An alert as it is given for something that has let go by itself, `steps` after that.
const fn alert(steps: u32) -> Option<Disconnected> {
    Some(Disconnected {
        by_itself: true,
        since: STEP.saturating_mul(steps),
        flashes: true,
        sounds: true,
    })
}

/// Section 9.2, "Disengaging the Autopilot": the alert of an autopilot that has let go by itself is
/// acknowledged by a touch of it. The autopilot key does what it always does.
#[test]
fn after_it_has_let_go_by_itself_the_key_engages_it_again() {
    let mut flight = Flight::of(FIRST);
    flight.press(Key::Autopilot).unwrap();
    flight.find_servos(false);
    assert_eq!(flight.shown().disconnected, alert(0));
    assert_eq!(flight.press(Key::Autopilot), Err(Refusal::ServosNotReady));
    assert_eq!(flight.shown().disconnected, alert(0));
    flight.find_servos(true);
    flight.press(Key::Autopilot).unwrap();
    assert!(flight.shown().is_engaged);
    assert_eq!(flight.shown().disconnected, None);
}

/// Nothing in sections 9.1, 9.2 and 10.5 lets the autopilot key end the alert of the yaw damper, and
/// a key that is refused changes nothing.
#[test]
fn a_refused_key_leaves_the_alert_of_the_yaw_damper() {
    let mut of = FIRST;
    of.fitted.yaw_damper = true;
    let mut flight = Flight::of(of);
    flight.press(Key::YawDamper).unwrap();
    flight.find_servos(false);
    assert_eq!(flight.shown().yaw_undamped, alert(0));
    assert_eq!(flight.press(Key::Autopilot), Err(Refusal::ServosNotReady));
    assert_eq!(flight.shown().yaw_undamped, alert(0));
    flight.press(Key::Acknowledge).unwrap();
    assert_eq!(flight.shown().yaw_undamped, None);
}

/// The supplement, section 7, "Preflight Test": the servos test themselves whenever they get power,
/// and that includes the breaker that is pushed in again in flight.
#[test]
fn servos_that_have_lost_their_power_test_themselves_again() {
    let mut flight = Flight::of(FIRST);
    flight.press(Key::Autopilot).unwrap();
    flight.inputs.units.autopilot = Controller::Unpowered;
    flight.step();
    let test = |flight: &Flight| flight.shown().servos.test;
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
