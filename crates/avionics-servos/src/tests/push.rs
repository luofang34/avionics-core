// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The push of the envelope protection.

use avionics_afcs::demand::{Commands, EnvelopePush, Push, ServoDemand};
use avionics_base::readings::{Airframe, Message, Reading, UnitKind, Yoke};
use avionics_base::time::{STEP, Time};

use super::{GAINS, NO_HANDS, NOW, blind, gains, level, lies, steps};
use crate::{Gains, Protection, Seen};

/// On its wheels, or not.
fn stands(now: Time, on_ground: bool) -> Option<Message<Airframe>> {
    let airframe = Airframe {
        on_ground: Reading::told(on_ground),
        ..Airframe::default()
    };
    Some(Message::measured(now, UnitKind::Airframe, 1, airframe))
}

fn bank(toward_deg: f64, strength: f64) -> ServoDemand {
    pushes(EnvelopePush {
        roll: Some(Push {
            toward_deg,
            strength,
        }),
        pitch: None,
    })
}

/// Nothing else is asked for.
pub(super) fn pushes(push: EnvelopePush) -> ServoDemand {
    ServoDemand {
        power: true,
        push,
        ..ServoDemand::default()
    }
}

#[test]
fn protection_takes_its_share_of_a_control_and_no_more() {
    let mut protection = Protection::new(gains());
    let mut now = NOW;
    let mut after = |strength, seconds: f64| {
        let adds = steps(seconds).map(|_| {
            now = now.after(STEP);
            let banked = lies(now, 60.0, 3.0);
            protection
                .push(&bank(30.0, strength), &NO_HANDS, &banked)
                .unwrap()
        });
        adds.last().unwrap()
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
    let none = protection.push(
        &pushes(EnvelopePush::default()),
        &NO_HANDS,
        &lies(now, 60.0, 3.0),
    );
    assert_eq!(none, None);
    let blind = protection.push(&bank(30.0, 1.0), &NO_HANDS, &blind(now));
    assert_eq!(blind, None, "without an attitude there is no way back");
}

/// Where the database has the ground too low, an aircraft that is parked is taken for one that
/// flies too slowly, and the nose is asked to go down.
#[test]
fn nothing_is_pushed_on_the_ground() {
    let asked = pushes(EnvelopePush {
        roll: None,
        pitch: Some(Push {
            toward_deg: -3.0,
            strength: 1.0,
        }),
    });
    let on = |airframe| Seen {
        airframe,
        ..level(NOW)
    };
    for flies in [stands(NOW, false), None] {
        let mut protection = Protection::new(gains());
        assert_eq!(
            protection.push(&asked, &NO_HANDS, &on(stands(NOW, true))),
            None
        );
        let [aileron, elevator] = protection.push(&asked, &NO_HANDS, &on(flies)).unwrap();
        assert!(aileron == 0.0 && elevator < 0.0, "{aileron} {elevator}");
        let landed = protection.push(&asked, &NO_HANDS, &on(stands(NOW, true)));
        assert_eq!(landed, None, "it lands");
    }
}

/// A bank that is pushed back comes ever nearer to where the push ends, with less and less of it.
#[test]
fn a_push_that_nobody_feels_is_none() {
    let mut protection = Protection::new(gains());
    let mut push = |strength| protection.push(&bank(-40.0, strength), &NO_HANDS, &level(NOW));
    // The least share is a thousandth of the control, and the strongest push has 0.45 of it.
    assert!(push(0.0023).is_some());
    assert_eq!(push(0.0022), None);
    assert!(push(0.01).is_some());
}

/// The strength of a push has one meaning, whichever servos push.
#[test]
fn a_push_of_no_strength_there_is_moves_nothing() {
    let mut protection = Protection::new(gains());
    let mut push = |now, strength| protection.push(&bank(-40.0, strength), &NO_HANDS, &level(now));
    for odd in [0.0, -1.0, f64::NAN, f64::NEG_INFINITY] {
        assert_eq!(push(NOW, odd), None, "{odd}");
    }
    let adds = steps(10.0).map(|now| push(now, 3.0).unwrap());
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
        let adds = steps(10.0).map(|now| protection.push(&push, &NO_HANDS, &level(now)).unwrap());
        assert_eq!(adds.last(), Some([-0.1, 0.0]));
        // It holds for the next push too.
        let none = protection.push(&pushes(EnvelopePush::default()), &NO_HANDS, &level(NOW));
        assert_eq!(none, None);
    }
}

/// Beside one simulator a push has to stay small, and a weak one is to be felt all the same.
#[test]
fn no_push_takes_more_than_the_limit_and_a_weaker_one_stays_as_it_is() {
    let gains = Gains {
        push_limit: 0.1,
        ..GAINS
    };
    for (strength, share) in [(0.2, 0.2 * 0.45), (0.23, 0.1), (1.0, 0.1), (3.0, 0.1)] {
        let mut protection = Protection::new(gains.checked().unwrap());
        let push = Some(Push {
            toward_deg: -40.0,
            strength,
        });
        let push = pushes(EnvelopePush {
            roll: push,
            pitch: push,
        });
        let adds = steps(10.0).map(|now| protection.push(&push, &NO_HANDS, &level(now)).unwrap());
        assert_eq!(adds.last(), Some([-share; 2]), "{strength}");
    }
}

/// What has added up is no more than the limit either. Otherwise the aircraft would be pushed on for
/// seconds the way it is to come back from.
#[test]
fn a_long_hard_push_has_nothing_to_run_back_from_beyond_the_limit() {
    let gains = Gains {
        push_limit: 0.1,
        ..GAINS
    };
    let mut protection = Protection::new(gains.checked().unwrap());
    let mut last = NOW;
    for now in steps(20.0) {
        protection.push(&bank(-40.0, 1.0), &NO_HANDS, &level(now));
        last = now;
    }
    let turned = level(last.after(STEP));
    let back = protection.push(&bank(40.0, 1.0), &NO_HANDS, &turned);
    assert_eq!(back, Some([0.1, 0.0]), "in one step");
}

/// The demand is as old as the last step of the autopilot, and the button is held now.
#[test]
fn nothing_is_pushed_without_power_nor_while_the_autopilot_flies() {
    let pushes = bank(-40.0, 1.0);
    let held = Yoke {
        disconnect: Reading::told(true),
        ..NO_HANDS
    };
    let without = ServoDemand {
        power: false,
        ..pushes
    };
    let flies = ServoDemand {
        follow: Some(Commands::default()),
        ..pushes
    };
    for (asked, yoke) in [(pushes, held), (without, NO_HANDS), (flies, NO_HANDS)] {
        let mut protection = Protection::new(gains());
        let pushed = protection.push(&pushes, &NO_HANDS, &level(NOW));
        assert!(pushed.is_some());
        assert_eq!(protection.push(&asked, &yoke, &level(NOW)), None);
        assert_eq!(protection, Protection::new(gains()), "nothing stays of it");
    }
}
