// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How fast the switch on the yoke runs the pitch trim, and what the servos have to hold.

use core::time::Duration;

use avionics_base::cause::{AutopilotCause, What};
use avionics_base::legs::Side;
use avionics_base::readings::{TrimSwitch, TrimWay};
use avionics_base::time::STEP;

use super::flight::Flight;
use super::given;
use crate::demand::TrimDemand;
use crate::installation::tests::decks::FIRST;
use crate::installation::{Effort, Installation, TrimPoint, TrimRate};
use crate::keys::Key;
use crate::shown::Nose;

const fn point(airspeed_kt: f64, rate: f64) -> TrimPoint {
    TrimPoint { airspeed_kt, rate }
}

/// 190-02177-03_b, section 7.5, "Pitch Axis and Trim": the speed of the trim goes by the airspeed.
#[test]
fn the_switch_runs_the_trim_as_fast_as_the_airspeed_allows() {
    let up = TrimSwitch {
        arm: true,
        up: true,
        down: false,
    };
    let points = [point(70.0, 1.0), point(110.0, 0.5), point(160.0, 0.25)];
    let mut slower = FIRST;
    slower.trim_rate = TrimRate::ByAirspeed(points);
    for (of, airspeed_kt, rate) in [
        (FIRST, Some(160.0), 1.0),
        (FIRST, None, 1.0),
        (slower, Some(40.0), 1.0),
        (slower, Some(70.0), 1.0),
        (slower, Some(90.0), 0.75),
        (slower, Some(110.0), 0.5),
        (slower, Some(130.0), 0.4),
        (slower, Some(160.0), 0.25),
        (slower, Some(200.0), 0.25),
        (slower, None, 0.25),
    ] {
        let mut flight = Flight::of(of);
        flight.inputs.yoke = given::switch(up);
        match airspeed_kt {
            Some(kt) => given::airs(&mut flight.inputs, [3_000.0, 0.0], [kt, 0.0]),
            None => flight.inputs.air = None,
        }
        flight.step();
        let demand = flight.autopilot.demand().trim;
        let TrimDemand::ByHand {
            way: TrimWay::NoseUp,
            rate: asked,
        } = demand
        else {
            panic!("{demand:?}");
        };
        assert!((asked - rate).abs() < 1e-9, "{airspeed_kt:?}: {asked}");
    }
}

/// The first deck, told of what a servo has to hold.
fn telling() -> Installation {
    let mut of = FIRST;
    of.effort = Some(Effort {
        share: 0.5,
        after: Duration::from_secs(5),
    });
    of
}

fn holds(flight: &mut Flight, [roll, pitch]: [f64; 2], time: Duration) {
    let steps = time.as_micros().div_euclid(STEP.as_micros());
    for _ in 0..steps {
        flight.inputs.servos = given::efforts(roll, pitch);
        flight.step();
    }
}

/// What the deck is shown of the two servos, which is the same as what is among the causes.
fn told(flight: &Flight) -> (Option<Side>, Option<Nose>) {
    let servos = flight.shown().servos;
    let causes = flight.causes();
    for (cause, holds) in [
        (
            AutopilotCause::EffortRight,
            servos.roll_effort == Some(Side::Right),
        ),
        (
            AutopilotCause::EffortLeft,
            servos.roll_effort == Some(Side::Left),
        ),
        (
            AutopilotCause::EffortUp,
            servos.pitch_effort == Some(Nose::Up),
        ),
        (
            AutopilotCause::EffortDown,
            servos.pitch_effort == Some(Nose::Down),
        ),
    ] {
        let mut causes = causes.iter();
        let is_told = causes.any(|held| held.what() == What::Autopilot(cause));
        assert_eq!(is_told, holds, "{cause:?}");
    }
    (servos.roll_effort, servos.pitch_effort)
}

/// 190-02177-03_b, section 7.6, "AFCS Status Alerts": a sustained effort of a servo is told with its
/// way.
#[test]
fn the_crew_is_told_what_a_servo_has_to_hold_for_long() {
    let nearly = Duration::from_secs(5);
    let mut flight = Flight::of(telling());
    flight.press(Key::Autopilot).unwrap();
    holds(&mut flight, [0.6, -0.6], nearly);
    assert_eq!(told(&flight), (None, None));
    holds(&mut flight, [0.6, -0.6], STEP);
    assert_eq!(told(&flight), (Some(Side::Right), Some(Nose::Down)));
    // The other way it has only begun.
    holds(&mut flight, [-0.6, 0.6], nearly);
    assert_eq!(told(&flight), (None, None));
    holds(&mut flight, [-0.6, 0.6], STEP);
    assert_eq!(told(&flight), (Some(Side::Left), Some(Nose::Up)));
    holds(&mut flight, [-0.4, 0.6], STEP);
    assert_eq!(told(&flight), (None, Some(Nose::Up)));
    flight.press(Key::Disconnect).unwrap();
    holds(&mut flight, [-0.4, 0.6], STEP);
    assert_eq!(told(&flight), (None, None));
}

#[test]
fn a_deck_that_looks_at_the_servos_itself_is_told_nothing_of_their_effort() {
    let mut flight = Flight::of(FIRST);
    flight.press(Key::Autopilot).unwrap();
    holds(&mut flight, [1.0, 1.0], Duration::from_secs(10));
    assert_eq!(told(&flight), (None, None));
}
