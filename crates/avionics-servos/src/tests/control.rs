// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How far the servos move the ailerons and the elevator.

use avionics_base::readings::{AirData, Knots, Message, Range, Reading, TrimWay, UnitKind};
use avionics_base::time::{STEP, Time};

use super::{NO_HANDS, NOW, asked, by_hand, gains, level, steps};
use crate::{Controls, Seen, Servos};

fn close(is: f64, expected: f64, what: &str) {
    assert!((is - expected).abs() < 1e-9, "{what}: {is}, not {expected}");
}

/// Level, at so many knots.
fn at(airspeed_kt: f64, now: Time) -> Seen {
    let airspeed: Reading<Knots> = Reading::measured(airspeed_kt, Range::new(0.0, 400.0).unwrap());
    let air = AirData {
        airspeed,
        ..AirData::default()
    };
    Seen {
        air: Some(Message::measured(now, UnitKind::AirData, 1, air)),
        ..level(now)
    }
}

/// The controls work with the square of the airspeed, and the gains are for 100 knots. So much of
/// what they ask for there is needed at another one, at once and with time.
#[test]
fn the_slower_the_air_the_more_the_controls_are_moved() {
    for (airspeed_kt, share) in [
        (100.0, 1.0),
        (80.0, 1.562_5),
        (125.0, 0.64),
        (60.0, 2.5),
        (0.0, 2.5),
        (200.0, 0.4),
    ] {
        let mut servos = Servos::new(gains());
        let mut aileron = |now| {
            let seen = at(airspeed_kt, now);
            let moved = servos.drive(&asked(5.0, 0.0), &NO_HANDS, &seen, Controls::default());
            moved.unwrap().roll
        };
        // Six degrees a second are asked for, and the aircraft does not roll.
        let first = aileron(NOW);
        close(first, share * 6.0 * 0.02, "at once");
        // Nothing adds up until it is known how fast it rolls.
        let mut before = first;
        for now in steps(0.2).skip(1) {
            before = aileron(now);
        }
        let after = aileron(NOW.after(STEP.saturating_mul(11)));
        close(after - before, share * 6.0 * 0.012 * 0.02, "with time");
    }
}

#[test]
fn far_from_what_is_asked_for_it_turns_no_faster_than_the_fastest() {
    for (sign, way) in [(1.0, "right and up"), (-1.0, "left and down")] {
        let asked = asked(sign * 90.0, sign * 45.0);
        let mut servos = Servos::new(gains());
        let moved = servos.drive(&asked, &NO_HANDS, &level(NOW), Controls::default());
        let moved = moved.unwrap();
        close(moved.roll, sign * 12.0 * 0.02, way);
        close(moved.pitch, sign * 4.0 * 0.03, way);
    }
}

/// Nothing jumps when the autopilot engages.
#[test]
fn the_servos_take_the_controls_over_where_they_stand() {
    let stand = Controls {
        roll: 0.2,
        pitch: -0.1,
        trim: 0.3,
    };
    let mut servos = Servos::new(gains());
    for now in steps(0.02) {
        let moved = servos.drive(&asked(0.0, 0.0), &NO_HANDS, &level(now), stand);
        assert_eq!(moved, Some(stand));
    }
}

/// What has added up is no more than the servos can hold, so they are back at once when they are to go
/// the other way.
#[test]
fn servos_at_the_most_that_they_can_come_back_at_once() {
    let mut servos = Servos::new(gains());
    let mut aileron = |roll_deg, now| {
        let asked = asked(roll_deg, 0.0);
        let moved = servos.drive(&asked, &NO_HANDS, &level(now), Controls::default());
        moved.unwrap().roll
    };
    let mut most = 0.0;
    for now in steps(60.0) {
        most = aileron(10.0, now);
    }
    assert_eq!(most, 0.6);
    let back = aileron(-10.0, NOW.after(STEP.saturating_mul(3_001)));
    close(back, 0.6 - 12.0 * (0.02 + 0.012 * 0.02), "back");
}

#[test]
fn the_crew_runs_the_trim_no_farther_than_it_goes() {
    for (way, end) in [(TrimWay::NoseUp, 1.0), (TrimWay::NoseDown, -1.0)] {
        let mut servos = Servos::new(gains());
        let mut stand = Controls {
            trim: end * 0.99,
            ..Controls::default()
        };
        for now in steps(1.0) {
            let moved = servos.drive(&by_hand(way, 1.0), &NO_HANDS, &level(now), stand);
            stand = moved.unwrap();
        }
        assert_eq!(stand.trim, end);
    }
}

/// The crew steers by hand and runs the trim. The servos of the ailerons and the elevator hold nothing
/// then, and begin with nothing.
#[test]
fn servos_that_let_go_while_the_motor_runs_forget_what_they_held() {
    let mut servos = Servos::new(gains());
    let mut now = NOW;
    for step in steps(5.0) {
        servos.drive(
            &asked(10.0, 5.0),
            &NO_HANDS,
            &level(step),
            Controls::default(),
        );
        now = step;
    }
    let [roll, pitch] = servos.efforts();
    assert!(roll > 0.5 && pitch > 0.5, "{roll} {pitch}");
    let runs = by_hand(TrimWay::NoseUp, 1.0);
    let moved = servos.drive(
        &runs,
        &NO_HANDS,
        &level(now.after(STEP)),
        Controls::default(),
    );
    assert_eq!(moved.map(|moved| [moved.roll, moved.pitch]), Some([0.0; 2]));
    assert_eq!(servos.efforts(), [0.0; 2]);
}
