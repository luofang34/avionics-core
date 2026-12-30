// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the avionics are told that a servo has to hold.

use core::time::Duration;

use super::{NO_HANDS, NOW, asked, gains, level, steps};
use crate::{Controls, Effort, Servos};

/// In an aircraft that does not follow, each servo comes to the most that it can, on its own side.
#[test]
fn each_servo_tells_its_own_effort_and_which_way() {
    for (roll_deg, pitch_deg, expected) in [
        (10.0, 0.0, [1.0, 0.0]),
        (-10.0, 0.0, [-1.0, 0.0]),
        (0.0, 5.0, [0.0, 1.0]),
        (0.0, -5.0, [0.0, -1.0]),
    ] {
        let asked = asked(roll_deg, pitch_deg);
        let mut servos = Servos::new(gains());
        assert_eq!(servos.efforts(), [0.0; 2]);
        for now in steps(60.0) {
            servos.drive(&asked, &NO_HANDS, &level(now), Controls::default());
        }
        for (effort, expected) in servos.efforts().into_iter().zip(expected) {
            assert!((effort - expected).abs() < 1e-9, "{asked:?}: {effort}");
        }
        assert!(servos.are_engaged());
        let mut without = asked;
        without.power = false;
        servos.drive(&without, &NO_HANDS, &level(NOW), Controls::default());
        assert!(!servos.are_engaged());
        assert_eq!(servos.efforts(), [0.0; 2], "one that lets go holds nothing");
    }
}

/// A gust is over before it counts, and a force that stays counts after a second or two.
#[test]
fn an_effort_is_what_is_held_for_long() {
    let mut effort = Effort::NONE;
    let mut after = |holds, millis| {
        effort.go_on(holds, Duration::from_millis(millis), &gains());
        effort.share(&gains())
    };
    assert_eq!(after(0.6, 0), 0.0);
    let gust = after(0.6, 20);
    assert!((gust - 0.02 / 1.5).abs() < 1e-9, "{gust}");
    assert_eq!(after(0.3, 1_500), 0.5);
    assert_eq!(after(-0.3, 60_000), -0.5, "never more than what is held");
    // An adapter may read a little more than the most, by the last digit of a number of 32 bits.
    assert_eq!(after(f64::from(0.6_f32), 1_500), 1.0);
}
