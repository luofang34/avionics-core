// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When the envelope protection levels the aircraft.

use core::time::Duration;

use avionics_base::time::STEP;

use super::flight::Flight;
use super::given;
use crate::installation::tests::decks::FIRST;
use crate::installation::{InFlight, Installation, PushLimit, SlowPush, Stability};
use crate::modes::Lateral;

/// The first deck with other rules for the protection.
fn with(change: impl FnOnce(&mut Stability)) -> Installation {
    let mut of = FIRST;
    change(of.stability.as_mut().unwrap());
    of
}

/// The pilot holds a bank too steep for longer than the servos push for. Whether the aircraft is
/// levelled then.
fn is_levelled(of: Installation, knows_height: bool) -> bool {
    let mut flight = Flight::of(of);
    given::banks(&mut flight.inputs, 50.0);
    if !knows_height {
        flight.inputs.above_ground = None;
    }
    let pushes_for = of.stability.unwrap().level.after;
    let mut held_for = STEP;
    while held_for < pushes_for {
        flight.step();
        assert!(flight.autopilot.demand().push.roll.is_some());
        assert!(!flight.shown().is_engaged);
        held_for += STEP;
    }
    for _ in 0..3 {
        flight.step();
    }
    let shown = flight.shown();
    let levels = |director: crate::shown::Director| director.lateral == Lateral::Level;
    shown.is_engaged && shown.director.is_some_and(levels)
}

#[test]
fn without_a_height_only_a_deck_whom_none_limits_is_levelled() {
    let mut anywhere = FIRST;
    anywhere.stability.as_mut().unwrap().level.heights = None;
    for (of, knows_height, levels) in [
        (FIRST, true, true),
        (FIRST, false, false),
        (anywhere, true, true),
        (anywhere, false, true),
    ] {
        let heights = of.stability.unwrap().level.heights;
        assert_eq!(
            is_levelled(of, knows_height),
            levels,
            "{heights:?} {knows_height}"
        );
    }
}

/// 190-02177-03_b, section 8.11: it works in flight only, which the speed over the ground or that
/// through the air shows.
#[test]
fn a_deck_that_names_speeds_is_protected_above_one_of_them() {
    let by_speed = with(|rules| {
        rules.in_flight = Some(InFlight {
            ground_speed_kt: 30.0,
            true_airspeed_kt: 50.0,
        });
    });
    for (of, over_ground_kt, through_air_kt, pushes) in [
        (by_speed, Some(31.0), 50.0, true),
        (by_speed, Some(30.0), 51.0, true),
        (by_speed, None, 51.0, true),
        (by_speed, Some(30.0), 50.0, false),
        (by_speed, None, 50.0, false),
        (FIRST, Some(30.0), 50.0, true),
        (FIRST, None, 50.0, true),
    ] {
        let mut flight = Flight::of(of);
        given::banks(&mut flight.inputs, 50.0);
        given::speeds(&mut flight.inputs, over_ground_kt, through_air_kt);
        flight.step();
        let case = (of == FIRST, over_ground_kt, through_air_kt);
        assert_eq!(flight.shown().protection.watches, pushes, "{case:?}");
        assert_eq!(
            flight.autopilot.demand().push.roll.is_some(),
            pushes,
            "{case:?}"
        );
    }
}

/// 190-02177-03_b, section 8.11, tables 8-5 and 8-6: the push begins inside of the middle between
/// where it ends and where it is greatest.
#[test]
fn a_push_grows_from_where_it_ends_to_where_it_is_greatest() {
    let up = PushLimit {
        from: 16.0,
        full: 20.0,
        until: 14.0,
    };
    let of = with(|rules| {
        rules.nose_up_deg = up;
        rules.nose_down_deg = up.mirrored();
    });
    for side in [1.0, -1.0] {
        let mut flight = Flight::of(of);
        for (nose_deg, strength) in [
            (16.0, None),
            (17.0, Some(0.5)),
            (14.6, Some(0.1)),
            (18.5, Some(0.75)),
            (21.0, Some(1.0)),
            (17.0, Some(1.0)),
            (15.5, Some(0.25)),
            (14.0, None),
            (15.5, None),
        ] {
            given::noses(&mut flight.inputs, side * nose_deg);
            flight.step();
            let push = flight.autopilot.demand().push.pitch;
            let case = (side * nose_deg, push);
            assert_eq!(push.is_some(), strength.is_some(), "{case:?}");
            let (Some(push), Some(strength)) = (push, strength) else {
                continue;
            };
            assert!((push.strength - strength).abs() < 1e-9, "{case:?}");
            // Back to where it ends, or by as much from where the nose is.
            let toward_deg = side * (nose_deg.min(16.0) - 2.0);
            assert!((push.toward_deg - toward_deg).abs() < 1e-9, "{case:?}");
        }
    }
}

/// The nose at `nose_deg` and the airspeed at `airspeed_kt`. How hard the nose is pushed then.
fn pushes_nose(flight: &mut Flight, nose_deg: f64, airspeed_kt: f64) -> Option<f64> {
    given::airs(&mut flight.inputs, [3_000.0, 0.0], [airspeed_kt, 0.0]);
    given::noses(&mut flight.inputs, nose_deg);
    flight.step();
    let push = flight.autopilot.demand().push.pitch;
    push.map(|push| push.strength)
}

/// The aircraft banked by `bank_deg`. How hard it is pushed back then.
fn pushes_bank(flight: &mut Flight, bank_deg: f64) -> Option<f64> {
    given::banks(&mut flight.inputs, bank_deg);
    flight.step();
    let push = flight.autopilot.demand().push.roll;
    push.map(|push| push.strength)
}

/// 190-02472-00 Rev. G, section 8.10, has a push at its greatest stay so until the bank or the
/// pitch is back within its limit; in 190-02177-03_b, section 8.11, figures 8-75 and 8-77, it falls
/// with them. That it does the same at an airspeed is assumed.
#[test]
fn a_push_at_its_greatest_stays_so_or_falls_with_what_it_pushes_back() {
    type Flown = fn(&mut Flight, f64) -> Option<f64>;
    let rules = FIRST.stability.unwrap();
    let SlowPush::Airspeed { limit_kt: slow, .. } = rules.slow else {
        panic!("the first deck goes by the airspeed");
    };
    let limits: [(&str, PushLimit, Flown); 6] = [
        ("right", rules.bank_deg, pushes_bank),
        ("left", rules.bank_deg.mirrored(), pushes_bank),
        ("up", rules.nose_up_deg, |flight, nose_deg| {
            pushes_nose(flight, nose_deg, 90.0)
        }),
        ("down", rules.nose_down_deg, |flight, nose_deg| {
            pushes_nose(flight, nose_deg, 90.0)
        }),
        ("fast", rules.fast_kt, |flight, airspeed_kt| {
            pushes_nose(flight, 2.0, airspeed_kt)
        }),
        ("slow", slow, |flight, airspeed_kt| {
            pushes_nose(flight, 2.0, airspeed_kt)
        }),
    ];
    for (name, limit, fly) in limits {
        for keeps_greatest in [true, false] {
            let mut flight = Flight::of(with(|rules| rules.keeps_greatest = keeps_greatest));
            // Where it is on the way from where the push ends to where it is greatest. It begins in
            // the middle.
            for (way, share) in [
                (0.4, None),
                (1.1, Some(1.0)),
                (0.8, Some(if keeps_greatest { 1.0 } else { 0.8 })),
                (0.6, Some(if keeps_greatest { 1.0 } else { 0.6 })),
                (0.4, Some(0.4)),
                (0.8, Some(0.8)),
                (0.0, None),
                (0.4, None),
            ] {
                let value = limit.until + way * (limit.full - limit.until);
                let strength = fly(&mut flight, value);
                let case = (name, keeps_greatest, way, strength);
                assert_eq!(strength.is_some(), share.is_some(), "{case:?}");
                let off = strength
                    .zip(share)
                    .map(|(strength, share)| strength - share);
                assert!(off.is_none_or(|off| off.abs() < 1e-9), "{case:?}");
            }
        }
    }
}

/// Near its own limit, but not over it, the airspeed keeps no push that the pitch has begun, nor
/// the pitch one of the airspeed.
#[test]
fn a_push_ends_with_the_limit_at_which_it_has_begun() {
    for [over, near] in [
        // The nose is high, and the airspeed low.
        [(22.0, 53.0), (14.0, 53.0)],
        [(17.0, 48.0), (17.0, 56.0)],
        // The nose is low, and the airspeed high.
        [(-17.0, 161.0), (-9.0, 161.0)],
        [(-12.0, 166.0), (-12.0, 158.0)],
    ] {
        let mut flight = Flight::of(FIRST);
        assert_eq!(pushes_nose(&mut flight, near.0, near.1), None, "{near:?}");
        assert!(
            pushes_nose(&mut flight, over.0, over.1).is_some(),
            "{over:?}"
        );
        assert_eq!(pushes_nose(&mut flight, near.0, near.1), None, "{over:?}");
    }
}

/// 190-02177-03_b, section 8.11: the nose is pushed down once the airspeed has been too low, or the
/// stall warning has lasted, for a time. The push ends with either.
#[test]
fn a_push_for_a_low_airspeed_begins_after_its_time() {
    let by_airspeed = with(|rules| {
        rules.slow = SlowPush::Airspeed {
            limit_kt: PushLimit {
                from: 55.0,
                full: 45.0,
                until: 55.0,
            },
            after: Duration::from_secs(1),
        };
    });
    let by_warning = with(|rules| {
        rules.slow = SlowPush::StallWarning {
            strength: 0.8,
            after: Duration::from_millis(500),
        };
    });
    for (of, after, strength) in [
        (by_airspeed, Duration::from_secs(1), 0.5),
        (by_warning, Duration::from_millis(500), 0.8),
    ] {
        let mut flight = Flight::of(of);
        let mut fly = |is_slow: bool, knows_height: bool| {
            flight.inputs.stall = given::stall(is_slow);
            flight.inputs.is_place_trusted = knows_height;
            pushes_nose(&mut flight, 2.0, if is_slow { 50.0 } else { 55.0 })
        };
        let steps = after.as_micros().div_euclid(STEP.as_micros());
        for _ in 0..2 {
            for _ in 0..steps {
                assert_eq!(fly(true, true), None, "{after:?}");
            }
            // A moment without it, and the time begins anew.
            assert_eq!(fly(false, true), None, "{after:?}");
        }
        for _ in 0..steps {
            assert_eq!(fly(true, true), None, "{after:?}");
        }
        assert_eq!(fly(true, true), Some(strength), "{after:?}");
        assert_eq!(fly(true, true), Some(strength), "{after:?}");
        assert_eq!(fly(false, true), None, "{after:?}");
        // It may be a landing.
        for _ in 0..=steps {
            assert_eq!(fly(true, false), None, "{after:?}");
        }
    }
}

/// 190-02177-03_b, section 8.11: a low airspeed does not bring the levelling, and any other push
/// does, also beside a low airspeed.
#[test]
fn a_push_for_a_low_airspeed_levels_only_where_the_installation_says_so() {
    let not_when_slow = with(|rules| rules.level.counts_slow = false);
    for (of, nose_deg, airspeed_kt, levels) in [
        (FIRST, 2.0, 48.0, true),
        (not_when_slow, 2.0, 48.0, false),
        (not_when_slow, 22.0, 48.0, true),
        (not_when_slow, 22.0, 90.0, true),
        (not_when_slow, -17.0, 90.0, true),
    ] {
        let mut flight = Flight::of(of);
        for _ in 0..600 {
            if flight.shown().is_engaged {
                break;
            }
            assert!(pushes_nose(&mut flight, nose_deg, airspeed_kt).is_some() || levels);
        }
        let case = (nose_deg, airspeed_kt);
        assert_eq!(flight.shown().is_engaged, levels, "{case:?}");
    }
}
