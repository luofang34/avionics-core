// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the servos do whichever simulator they are in. How they fly an aircraft is tested where
//! there is one.

mod gains;

use avionics_afcs::demand::{Commands, EnvelopePush, Push, ServoDemand, TrimDemand};
use avionics_base::readings::{
    Airframe, Attitude, Degrees, Message, Range, Reading, TrimWay, UnitKind, Yoke,
};
use avionics_base::time::Time;

use crate::{CheckedGains, Controls, Gains, Protection, Seen, Servos};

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

fn lies(bank_deg: f64, pitch_deg: f64) -> Seen {
    let attitude = Attitude {
        bank: degrees(bank_deg),
        pitch: degrees(pitch_deg),
        ..Attitude::default()
    };
    Seen {
        now: NOW,
        attitude: Some(Message::measured(NOW, UnitKind::Attitude, 1, attitude)),
        air: None,
        airframe: None,
    }
}

fn level() -> Seen {
    lies(0.0, 0.0)
}

fn blind() -> Seen {
    Seen {
        attitude: None,
        ..level()
    }
}

/// On its wheels, or not.
fn stands(on_ground: bool) -> Option<Message<Airframe>> {
    let airframe = Airframe {
        on_ground: Reading::told(on_ground),
        ..Airframe::default()
    };
    Some(Message::measured(NOW, UnitKind::Airframe, 1, airframe))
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

fn bank(toward_deg: f64, strength: f64) -> EnvelopePush {
    EnvelopePush {
        roll: Some(Push {
            toward_deg,
            strength,
        }),
        pitch: None,
    }
}

#[test]
fn right_and_nose_up_are_positive() {
    let mut servos = Servos::new(gains());
    let at = (&level(), Controls::default());
    let moved = servos
        .drive(&asked(10.0, 5.0), &NO_HANDS, at, 0.02)
        .unwrap();
    assert!(moved.roll > 0.0 && moved.pitch > 0.0, "{moved:?}");
    for (way, rate, expected) in [
        (TrimWay::NoseUp, 1.0, 0.03),
        (TrimWay::NoseDown, 1.0, -0.03),
        (TrimWay::NoseUp, 0.5, 0.015),
    ] {
        let asked = by_hand(way, rate);
        let trimmed = Servos::new(gains()).drive(&asked, &NO_HANDS, at, 0.5);
        let trimmed = trimmed.unwrap();
        assert!((trimmed.trim - expected).abs() < 1e-12, "{trimmed:?}");
        assert_eq!([trimmed.roll, trimmed.pitch], [0.0; 2]);
    }
}

#[test]
fn the_gains_given_are_those_it_works_with() {
    let weak = Gains {
        roll: [0.01, 0.0],
        most: 0.05,
        ..GAINS
    };
    let at = (&level(), Controls::default());
    let put = |roll_deg| {
        let moved =
            Servos::new(weak.checked().unwrap()).drive(&asked(roll_deg, 0.0), &NO_HANDS, at, 0.02);
        moved.unwrap().roll
    };
    assert!((put(2.0) - 0.024).abs() < 1e-12);
    assert_eq!(put(40.0), 0.05, "no more than the most");
}

#[test]
fn without_an_attitude_the_pilot_has_the_controls() {
    let mut servos = Servos::new(gains());
    let blind = (&blind(), Controls::default());
    let moved = servos.drive(&asked(10.0, 5.0), &NO_HANDS, blind, 0.02);
    assert_eq!(moved, None);
}

#[test]
fn nobody_is_moved_without_power_or_while_the_button_is_held() {
    let held = Yoke {
        disconnect: Reading::told(true),
        ..NO_HANDS
    };
    let at = (&level(), Controls::default());
    for asked in [asked(10.0, 5.0), by_hand(TrimWay::NoseUp, 1.0)] {
        let mut servos = Servos::new(gains());
        assert!(servos.drive(&asked, &NO_HANDS, at, 0.02).is_some());
        assert_eq!(servos.drive(&asked, &held, at, 0.02), None);
        assert_eq!(servos, Servos::new(gains()), "they hold nothing any more");
        assert!(servos.drive(&asked, &NO_HANDS, at, 0.02).is_some());
        let without = ServoDemand {
            power: false,
            ..asked
        };
        assert_eq!(servos.drive(&without, &NO_HANDS, at, 0.02), None);
        assert_eq!(servos, Servos::new(gains()));
    }
}

#[test]
fn protection_takes_its_share_of_a_control_and_no_more() {
    let banked = lies(60.0, 3.0);
    let mut protection = Protection::new(gains());
    let mut after = |strength, seconds: f64| {
        let mut adds = [0.0; 2];
        for _ in 0..(seconds / 0.02) as usize {
            let push = bank(30.0, strength);
            adds = protection.push(&push, &banked, 0.02).unwrap();
        }
        adds
    };
    assert_eq!(
        after(1.0, 20.0),
        [-0.45, 0.0],
        "to the left, and no elevator"
    );
    assert_eq!(
        after(0.2, 1.0),
        [-0.2 * 0.45, 0.0],
        "a weaker push lets go of the rest"
    );
    let none = protection.push(&EnvelopePush::default(), &banked, 0.02);
    assert_eq!(none, None);
    let blind = protection.push(&bank(30.0, 1.0), &blind(), 0.02);
    assert_eq!(blind, None, "without an attitude there is no way back");
}

/// Where the database has the ground too low, an aircraft that is parked is taken for one that
/// flies too slowly, and the nose is asked to go down.
#[test]
fn nothing_is_pushed_on_the_ground() {
    let asked = EnvelopePush {
        roll: None,
        pitch: Some(Push {
            toward_deg: -3.0,
            strength: 1.0,
        }),
    };
    let on = |airframe| Seen {
        airframe,
        ..level()
    };
    let mut protection = Protection::new(gains());
    assert_eq!(protection.push(&asked, &on(stands(true)), 0.02), None);
    for flies in [stands(false), None] {
        let [aileron, elevator] = protection.push(&asked, &on(flies), 0.02).unwrap();
        assert!(aileron == 0.0 && elevator < 0.0, "{aileron} {elevator}");
    }
    let landed = protection.push(&asked, &on(stands(true)), 0.02);
    assert_eq!(landed, None, "it lands");
}

/// A bank that is pushed back comes ever nearer to where the push ends, with less and less of it.
#[test]
fn a_push_that_nobody_feels_is_none() {
    let mut protection = Protection::new(gains());
    let mut push = |strength| protection.push(&bank(-40.0, strength), &level(), 0.02);
    assert!(push(0.01).is_some());
    assert_eq!(push(0.001), None);
    assert!(push(0.01).is_some());
}

/// The strength of a push has one meaning, whichever servos push.
#[test]
fn a_push_of_no_strength_there_is_moves_nothing() {
    let mut protection = Protection::new(gains());
    let mut push = |strength| protection.push(&bank(-40.0, strength), &level(), 0.02);
    for odd in [0.0, -1.0, f64::NAN, f64::NEG_INFINITY] {
        assert_eq!(push(odd), None, "{odd}");
    }
    let adds = (0..500).map(|_| push(3.0).unwrap());
    assert_eq!(adds.last(), Some([-0.45, 0.0]), "none is harder than one");
}

#[test]
fn the_aircraft_says_how_much_the_strongest_push_takes() {
    let gains = Gains {
        greatest_push: 0.1,
        ..GAINS
    };
    let mut protection = Protection::new(gains.checked().unwrap());
    for _ in 0..2 {
        let push = bank(-40.0, 1.0);
        let adds = (0..500).map(|_| protection.push(&push, &level(), 0.02).unwrap());
        assert_eq!(adds.last(), Some([-0.1, 0.0]));
        // It holds for the next push too.
        let none = protection.push(&EnvelopePush::default(), &level(), 0.02);
        assert_eq!(none, None);
    }
}

/// Flies for `seconds` as `asked` from where the `controls` stand, in an aircraft whose nose
/// does not follow, so that the elevator servo has to hold it.
fn flown(servos: &mut Servos, asked: &ServoDemand, controls: &mut Controls, seconds: f64) {
    for _ in 0..(seconds / 0.02) as usize {
        let moved = servos.drive(asked, &NO_HANDS, (&level(), *controls), 0.02);
        *controls = moved.unwrap_or(*controls);
    }
}

#[test]
fn the_motor_stands_still_while_it_must_not_run_by_itself() {
    let runs = asked(0.0, 5.0);
    let stands = ServoDemand {
        trim: TrimDemand::Off,
        ..runs
    };
    let mut servos = Servos::new(gains());
    let mut controls = Controls::default();
    flown(&mut servos, &stands, &mut controls, 10.0);
    assert_eq!(controls.trim, 0.0);
    assert!(controls.pitch > 0.0, "the elevator is still flown");
    let held = servos.pitch_effort();
    assert!(held > 0.5, "what it holds is told: {held}");

    flown(&mut servos, &runs, &mut controls, 1.0);
    let trimmed = controls.trim;
    assert!(trimmed > 0.0, "it trims as soon as it may");
    flown(&mut servos, &stands, &mut controls, 1.0);
    assert_eq!(controls.trim, trimmed, "and stops where it is");
}

/// Whoever flies: the crew runs the motor with the switch, and it stands still when it is let go.
#[test]
fn the_switch_runs_the_motor_with_the_autopilot_and_without() {
    let switch = by_hand(TrimWay::NoseUp, 1.0).trim;
    for follow in [None, asked(0.0, 5.0).follow] {
        for (trim, wanted) in [(switch, 0.06), (TrimDemand::Off, 0.0)] {
            let asked = ServoDemand {
                power: true,
                follow,
                trim,
                ..ServoDemand::default()
            };
            let mut controls = Controls::default();
            flown(&mut Servos::new(gains()), &asked, &mut controls, 1.0);
            let off = controls.trim - wanted;
            assert!(off.abs() < 1e-9, "{follow:?} {trim:?}: {controls:?}");
        }
    }
}
