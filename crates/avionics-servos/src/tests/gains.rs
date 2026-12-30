// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Which gains no servo is given.

use std::string::ToString;

use avionics_afcs::installation::Fault;

use super::GAINS;
use crate::Gains;

/// One gain, set to what is given.
type Set = fn(&mut Gains, f64);

/// Each gain by its name, and values of it that servos can work with.
const EACH: [(&str, Set, &[f64]); 19] = [
    ("at_kt", |of, to| of.at_kt = to, &[40.0, 250.0]),
    ("by_speed", |of, to| of.by_speed[0] = to, &[0.1, 1.0]),
    ("by_speed", |of, to| of.by_speed[1] = to, &[1.0, 9.0]),
    ("roll_rate", |of, to| of.roll_rate[0] = to, &[0.1, 5.0]),
    ("roll_rate", |of, to| of.roll_rate[1] = to, &[0.1, 90.0]),
    ("pitch_rate", |of, to| of.pitch_rate[0] = to, &[0.1, 5.0]),
    ("pitch_rate", |of, to| of.pitch_rate[1] = to, &[0.1, 90.0]),
    ("roll", |of, to| of.roll[0] = to, &[0.0, 1.0]),
    ("roll", |of, to| of.roll[1] = to, &[0.0, 1.0]),
    ("pitch", |of, to| of.pitch[0] = to, &[0.0, 1.0]),
    ("pitch", |of, to| of.pitch[1] = to, &[0.0, 1.0]),
    ("most", |of, to| of.most = to, &[0.01, 1.0]),
    ("greatest_push", |of, to| of.greatest_push = to, &[0.0, 1.0]),
    ("push_limit", |of, to| of.push_limit = to, &[0.0, 1.0]),
    ("steady_over_s", |of, to| of.steady_over_s = to, &[0.1, 9.0]),
    (
        "trim_between",
        |of, to| of.trim_between[0] = to,
        &[0.015, 1.0],
    ),
    (
        "trim_between",
        |of, to| of.trim_between[1] = to,
        &[0.0, 0.06],
    ),
    ("trim_per_s", |of, to| of.trim_per_s = to, &[0.0, 1.0]),
    ("switch_per_s", |of, to| of.switch_per_s = to, &[0.0, 1.0]),
];

fn with(set: Set, value: f64) -> Gains {
    let mut gains = GAINS;
    set(&mut gains, value);
    gains
}

#[test]
fn gains_that_servos_can_work_with_stay_as_they_are() {
    assert_eq!(*GAINS.checked().unwrap().get(), GAINS);
    for (name, set, sound) in EACH {
        for value in sound {
            let gains = with(set, *value);
            assert_eq!(
                gains.checked().map(|gains| *gains.get()),
                Ok(gains),
                "{name} {value}"
            );
        }
    }
}

#[test]
fn no_gain_is_taken_that_is_no_number() {
    for (name, set, _) in EACH {
        for odd in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let refused = with(set, odd).checked();
            assert_eq!(refused, Err(Fault::NotFinite(name)), "{name} {odd}");
        }
    }
}

/// With these a control would go the wrong way or beyond its travel, or no share would be the least.
#[test]
fn no_gain_is_taken_that_cannot_be_meant() {
    let is_refused = |name: &str, gains: Gains| match gains.checked() {
        Err(Fault::Contradicts { value, .. }) => assert_eq!(value, name),
        other => panic!("{name}: {other:?}"),
    };
    for (name, set, _) in EACH {
        is_refused(name, with(set, -0.5));
    }
    for (name, odd) in [
        ("at_kt", &[0.0][..]),
        ("by_speed", &[0.0]),
        ("roll_rate", &[0.0]),
        ("pitch_rate", &[0.0]),
        ("most", &[0.0, 1.1]),
        ("greatest_push", &[1.1]),
        ("push_limit", &[1.1]),
        ("steady_over_s", &[0.0]),
    ] {
        for (_, set, _) in EACH.iter().filter(|(of, ..)| *of == name) {
            for value in odd {
                is_refused(name, with(*set, *value));
            }
        }
    }
    let [slower, faster] = [[1.1, 2.5], [0.4, 0.9]].map(|by_speed| Gains { by_speed, ..GAINS });
    is_refused("by_speed", slower);
    is_refused("by_speed", faster);
    for trim_between in [[0.01, 0.02], [1.1, 0.02]] {
        let gains = Gains {
            trim_between,
            ..GAINS
        };
        is_refused("trim_between", gains);
    }
}

#[test]
fn a_deck_is_told_which_gain_is_wrong() {
    let refused = with(|of, to| of.most = to, 1.1).checked().unwrap_err();
    assert_eq!(refused.to_string(), "most does not fit a share");
}
