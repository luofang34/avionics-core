// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the servos do whichever simulator they are in. How they fly an aircraft is tested where
//! there is one.

mod control;
mod effort;
mod gains;
mod motor;
mod numbers;
mod push;
mod time;

use core::time::Duration;

use avionics_afcs::demand::{Commands, ServoDemand, TrimDemand};
use avionics_base::readings::{
    Attitude, Degrees, Message, Range, Reading, TrimWay, UnitKind, Yoke,
};
use avionics_base::time::{STEP, Time};

use crate::{CheckedGains, Controls, Gains, Seen, Servos};

const NOW: Time = Time::from_micros(5_000_000);
const NO_HANDS: Yoke = Yoke {
    disconnect: Reading::no_data(),
    steering: Reading::no_data(),
    go_around: Reading::no_data(),
    trim: Reading::no_data(),
};

/// Those of no aircraft there is. Its full aileron would roll it some 60 degrees a second.
const GAINS: Gains = Gains {
    at_kt: 100.0,
    by_speed: [0.4, 2.5],
    roll_rate: [1.2, 12.0],
    pitch_rate: [0.8, 4.0],
    roll: [0.02, 0.012],
    pitch: [0.03, 0.04],
    most: 0.6,
    greatest_push: 0.45,
    push_limit: 1.0,
    steady_over_s: 1.5,
    trim_between: [0.06, 0.015],
    trim_per_s: 0.03,
    switch_per_s: 0.06,
};

fn gains() -> CheckedGains {
    GAINS.checked().unwrap()
}

fn degrees(value: f64) -> Reading<Degrees> {
    Reading::measured(value, Range::new(-180.0, 180.0).unwrap())
}

/// Measured `at` by attitude unit `number`.
fn measured(at: Time, number: u8, bank_deg: f64, pitch_deg: f64) -> Message<Attitude> {
    let attitude = Attitude {
        bank: degrees(bank_deg),
        pitch: degrees(pitch_deg),
        ..Attitude::default()
    };
    Message::measured(at, UnitKind::Attitude, number, attitude)
}

fn lies(now: Time, bank_deg: f64, pitch_deg: f64) -> Seen {
    Seen {
        now,
        attitude: Some(measured(now, 1, bank_deg, pitch_deg)),
        air: None,
        airframe: None,
    }
}

fn level(now: Time) -> Seen {
    lies(now, 0.0, 0.0)
}

fn blind(now: Time) -> Seen {
    Seen {
        attitude: None,
        ..level(now)
    }
}

/// The instants of the steps, from the first on and for so many `seconds` after it.
fn steps(seconds: f64) -> impl Iterator<Item = Time> {
    let last = NOW.after(Duration::from_secs_f64(seconds));
    let all = core::iter::successors(Some(NOW), |now| Some(now.after(STEP)));
    all.take_while(move |now| *now <= last)
}

fn asked(roll_deg: f64, pitch_deg: f64) -> ServoDemand {
    ServoDemand {
        power: true,
        follow: Some(Commands {
            roll_deg,
            pitch_deg,
        }),
        trim: TrimDemand::Automatic,
        ..ServoDemand::default()
    }
}

/// The switch is held, and nothing else is asked for.
fn by_hand(way: TrimWay, rate: f64) -> ServoDemand {
    ServoDemand {
        power: true,
        trim: TrimDemand::ByHand { way, rate },
        ..ServoDemand::default()
    }
}

#[test]
fn right_and_nose_up_are_positive() {
    for sign in [1.0, -1.0] {
        let asked = asked(sign * 10.0, sign * 5.0);
        let mut servos = Servos::new(gains());
        let moved = servos.drive(&asked, &NO_HANDS, &level(NOW), Controls::default());
        let moved = moved.unwrap();
        assert!(
            moved.roll * sign > 0.0 && moved.pitch * sign > 0.0,
            "{moved:?}"
        );
    }
}

#[test]
fn the_gains_given_are_those_it_works_with() {
    let weak = Gains {
        roll: [0.01, 0.0],
        most: 0.05,
        ..GAINS
    };
    let weak = weak.checked().unwrap();
    let put = |roll_deg| {
        let asked = asked(roll_deg, 0.0);
        let mut servos = Servos::new(weak);
        let moved = servos.drive(&asked, &NO_HANDS, &level(NOW), Controls::default());
        moved.unwrap().roll
    };
    assert!((put(2.0) - 0.024).abs() < 1e-12);
    assert_eq!(put(40.0), 0.05, "no more than the most");
}

#[test]
fn without_an_attitude_the_pilot_has_the_controls() {
    let mut servos = Servos::new(gains());
    let stand = Controls::default();
    let moved = servos.drive(&asked(10.0, 5.0), &NO_HANDS, &blind(NOW), stand);
    assert_eq!(moved, None);
}

#[test]
fn nobody_is_moved_without_power_or_while_the_button_is_held() {
    let held = Yoke {
        disconnect: Reading::told(true),
        ..NO_HANDS
    };
    let (seen, stand) = (level(NOW), Controls::default());
    for asked in [asked(10.0, 5.0), by_hand(TrimWay::NoseUp, 1.0)] {
        let mut servos = Servos::new(gains());
        assert!(servos.drive(&asked, &NO_HANDS, &seen, stand).is_some());
        assert_eq!(servos.drive(&asked, &held, &seen, stand), None);
        assert_eq!(servos, Servos::new(gains()), "they hold nothing any more");
        assert!(servos.drive(&asked, &NO_HANDS, &seen, stand).is_some());
        let without = ServoDemand {
            power: false,
            ..asked
        };
        assert_eq!(servos.drive(&without, &NO_HANDS, &seen, stand), None);
        assert_eq!(servos, Servos::new(gains()));
    }
}
