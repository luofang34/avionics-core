// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What is no number, and what is none that can be meant. None of it reaches a control.

use avionics_afcs::demand::{EnvelopePush, Push, TrimDemand};
use avionics_base::readings::TrimWay;

use super::push::pushes;
use super::{NO_HANDS, NOW, asked, by_hand, gains, level, steps};
use crate::{Controls, Protection, Servos};

const ODD: [f64; 3] = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];

#[test]
fn servos_that_are_asked_for_no_number_let_go() {
    for odd in ODD {
        for asked_for in [asked(odd, 5.0), asked(10.0, odd)] {
            let mut servos = Servos::new(gains());
            let stand = Controls::default();
            let flies = servos.drive(&asked(10.0, 5.0), &NO_HANDS, &level(NOW), stand);
            assert!(flies.is_some());
            let moved = servos.drive(&asked_for, &NO_HANDS, &level(NOW), stand);
            assert_eq!(moved, None, "{asked_for:?}");
            assert_eq!(servos, Servos::new(gains()), "nothing of it stays");
        }
    }
}

#[test]
fn controls_that_stand_nowhere_are_not_moved() {
    for odd in ODD {
        for stand in [[odd, 0.0, 0.0], [0.0, odd, 0.0], [0.0, 0.0, odd]] {
            let [roll, pitch, trim] = stand;
            let stand = Controls { roll, pitch, trim };
            for asked in [asked(10.0, 5.0), by_hand(TrimWay::NoseUp, 1.0)] {
                let mut servos = Servos::new(gains());
                let moved = servos.drive(&asked, &NO_HANDS, &level(NOW), stand);
                assert_eq!(moved, None, "{stand:?}");
            }
        }
    }
}

#[test]
fn the_motor_runs_at_no_speed_that_it_does_not_have() {
    let trimmed = |rate| {
        let asked = by_hand(TrimWay::NoseDown, rate);
        let mut servos = Servos::new(gains());
        let mut stand = Controls::default();
        for now in steps(1.0) {
            stand = servos.drive(&asked, &NO_HANDS, &level(now), stand)?;
        }
        Some(stand.trim)
    };
    for odd in [0.0, -1.0, f64::NAN, f64::NEG_INFINITY] {
        assert_eq!(trimmed(odd), None, "{odd}");
    }
    for fast in [1.0, 7.0, f64::INFINITY] {
        let trimmed = trimmed(fast).unwrap();
        assert!((trimmed + 0.06).abs() < 1e-9, "{fast}: {trimmed}");
    }
    // The servos are flown on all the same.
    let mut asked = asked(10.0, 5.0);
    asked.trim = TrimDemand::ByHand {
        way: TrimWay::NoseUp,
        rate: f64::NAN,
    };
    let stand = Controls::default();
    let moved = Servos::new(gains()).drive(&asked, &NO_HANDS, &level(NOW), stand);
    assert!(moved.is_some_and(|moved| moved.trim == 0.0 && moved.roll > 0.0));
}

/// The push about the other axis goes on.
#[test]
fn a_push_toward_no_number_is_none() {
    let push = |toward_deg| {
        Some(Push {
            toward_deg,
            strength: 1.0,
        })
    };
    for odd in ODD {
        let mut protection = Protection::new(gains());
        let one = EnvelopePush {
            roll: push(odd),
            pitch: None,
        };
        assert_eq!(
            protection.push(&pushes(one), &NO_HANDS, &level(NOW)),
            None,
            "{odd}"
        );
        let both = EnvelopePush {
            pitch: push(-10.0),
            ..one
        };
        let [aileron, elevator] = protection
            .push(&pushes(both), &NO_HANDS, &level(NOW))
            .unwrap();
        assert!(
            aileron == 0.0 && elevator < 0.0,
            "{odd}: {aileron} {elevator}"
        );
    }
}
