// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Steps and measurements that do not come one for one.

use core::time::Duration;

use avionics_afcs::demand::{EnvelopePush, Push};
use avionics_base::earth::wrap_180;
use avionics_base::time::STEP;

use super::push::pushes;
use super::{NO_HANDS, NOW, asked, gains, level, measured, steps};
use crate::{Controls, Protection, Seen, Servos};

/// How the ailerons are moved in the last two steps of a second in which the aircraft rolls to the
/// right, ten degrees a second, and is measured at every step that is a multiple of `every`.
fn rolling(from_deg: f64, every: u32, unit: impl Fn(u32) -> (u8, f64)) -> [f64; 2] {
    let mut servos = Servos::new(gains());
    let mut moved = [0.0; 2];
    for (nth, now) in (0_u32..).zip(steps(1.0)) {
        let told = nth.checked_div(every).unwrap().saturating_mul(every);
        let (number, off_deg) = unit(told);
        let bank_deg = wrap_180(from_deg + f64::from(told) * 0.2 + off_deg);
        let attitude = measured(NOW.after(STEP.saturating_mul(told)), number, bank_deg, 0.0);
        let seen = Seen {
            attitude: Some(attitude),
            ..level(now)
        };
        // It is asked for the turn that it does.
        let asked = asked(wrap_180(bank_deg + 10.0 / 1.2), 0.0);
        let put = servos.drive(&asked, &NO_HANDS, &seen, Controls::default());
        moved = [moved[1], put.unwrap().roll];
    }
    moved
}

/// A simulator draws fewer frames than there are steps, and each attitude is read twice or more. That
/// the bank is the same then does not mean that the aircraft has stopped rolling.
#[test]
fn what_is_told_again_is_no_standstill() {
    for every in 1..=5 {
        let moved = rolling(0.0, every, |_| (1, 0.0));
        for aileron in moved {
            assert!(aileron.abs() < 1e-6, "{every}: {moved:?}");
        }
    }
}

/// The bank goes from 180 degrees to the right to 180 to the left, which is one step and no whole turn.
/// Both come up in it: where the aircraft is, and where it is to go.
#[test]
fn an_aircraft_on_its_back_takes_the_shorter_way() {
    // It lies beyond 180 degrees from the first steps on, half a second in, and in the last step.
    for from_deg in [179.7, 175.0, 170.2, 165.0] {
        let moved = rolling(from_deg, 1, |_| (1, 0.0));
        for aileron in moved {
            assert!(aileron.abs() < 1e-6, "{from_deg}: {moved:?}");
        }
    }
}

/// Two units differ by a little, which is no turn.
#[test]
fn another_attitude_unit_is_no_turn() {
    // The last step but one is the first of the other unit.
    let [first, then] = rolling(0.0, 1, |nth| if nth < 49 { (1, 0.0) } else { (2, 3.0) });
    assert!(
        (first - 0.2).abs() < 1e-6,
        "only the turn that is asked for: {first}"
    );
    assert!(then.abs() < 1e-6, "and its turn is known again: {then}");
}

/// A frame of the simulator in which no time goes by has the avionics take no step.
#[test]
fn at_the_same_instant_everything_stays_where_it_was_put() {
    let mut servos = Servos::new(gains());
    let mut protection = Protection::new(gains());
    let push = pushes(EnvelopePush {
        roll: Some(Push {
            toward_deg: 30.0,
            strength: 1.0,
        }),
        pitch: None,
    });
    let asked = asked(10.0, 5.0);
    let elsewhere = Controls {
        roll: 0.3,
        pitch: -0.3,
        trim: 0.5,
    };
    for now in steps(1.0) {
        let seen = level(now);
        let moved = servos.drive(&asked, &NO_HANDS, &seen, Controls::default());
        let pushed = protection.push(&push, &NO_HANDS, &seen);
        assert!(moved.is_some() && pushed.is_some());
        for seen in [seen, level(NOW)] {
            assert_eq!(servos.drive(&asked, &NO_HANDS, &seen, elsewhere), moved);
            assert_eq!(protection.push(&push, &NO_HANDS, &seen), pushed);
        }
    }
}

/// While nobody steps them the servos stand, and so nothing of the time in between is made up for.
#[test]
fn nothing_adds_up_over_a_gap() {
    for (gap, is_gap) in [(STEP, false), (Duration::from_millis(260), true)] {
        let mut servos = Servos::new(gains());
        let asked = asked(10.0, 5.0);
        let mut last = NOW;
        let mut before = Controls::default();
        for now in steps(1.0) {
            let moved = servos.drive(&asked, &NO_HANDS, &level(now), before);
            (before, last) = (moved.unwrap(), now);
        }
        let seen = level(last.after(gap));
        let after = servos.drive(&asked, &NO_HANDS, &seen, before).unwrap();
        assert_eq!(after.trim == before.trim, is_gap, "{gap:?}");
        let grown = after.roll - before.roll;
        assert_eq!(grown.abs() < 1e-12, is_gap, "{gap:?}: {grown}");
    }
}
