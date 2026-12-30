// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_afcs::demand::{Commands, EnvelopePush, Push, ServoDemand, TrimDemand};
use avionics_base::readings::{Reading, TrimWay, Yoke};
use sim_avionics_bay::{AxisDemand, ServoDemand as Asked, TrimSwitch, YokeButtons};

use crate::servo_demand;

const LEVEL: Commands = Commands {
    roll_deg: -12.0,
    pitch_deg: 3.5,
};
const FLIES: ServoDemand = ServoDemand {
    power: true,
    follow: Some(LEVEL),
    push: EnvelopePush {
        roll: None,
        pitch: None,
    },
    yaw: false,
    trim: TrimDemand::Automatic,
};

/// The part of a servo that the strongest push has here.
const PUSH: f64 = 0.4;

fn asked(of: &ServoDemand) -> Asked {
    servo_demand(of, &Yoke::default(), PUSH)
}

fn share(attitude_deg: f64, share: f64) -> Option<AxisDemand> {
    Some(AxisDemand {
        attitude_deg,
        share,
    })
}

#[test]
fn an_autopilot_that_flies_has_both_servos_and_the_trim() {
    let flown = asked(&FLIES);
    let expected = Asked {
        roll: share(-12.0, 1.0),
        pitch: share(3.5, 1.0),
        auto_trim: true,
        ..Asked::default()
    };
    assert_eq!(flown, expected);
    // The damper works by itself too.
    let damped = ServoDemand {
        power: true,
        yaw: true,
        ..ServoDemand::default()
    };
    let expected = Asked {
        yaw_damper: true,
        ..Asked::default()
    };
    assert_eq!(asked(&damped), expected);
}

#[test]
fn one_that_asks_for_nothing_leaves_the_controls_to_the_pilot() {
    assert_eq!(asked(&ServoDemand::default()), Asked::default());
}

/// While the crew holds the button the servos have no power, whatever else is asked of them.
#[test]
fn without_power_only_the_button_is_told() {
    let held = Yoke {
        disconnect: Reading::told(true),
        ..Yoke::default()
    };
    let push = Some(Push {
        toward_deg: 30.0,
        strength: 1.0,
    });
    for trim in [
        TrimDemand::Automatic,
        TrimDemand::ByHand {
            way: TrimWay::NoseUp,
            rate: 1.0,
        },
    ] {
        let of = ServoDemand {
            power: false,
            push: EnvelopePush {
                roll: push,
                pitch: push,
            },
            yaw: true,
            trim,
            ..FLIES
        };
        let expected = Asked {
            yoke: YokeButtons {
                disconnect: true,
                trim: TrimSwitch::Released,
            },
            ..Asked::default()
        };
        assert_eq!(servo_demand(&of, &held, PUSH), expected);
    }
    // One that is let go, and one of which nobody knows, takes no power away.
    for let_go in [Reading::told(false), Reading::no_data()] {
        let yoke = Yoke {
            disconnect: let_go,
            ..Yoke::default()
        };
        assert!(!servo_demand(&FLIES, &yoke, PUSH).yoke.disconnect);
    }
}

/// A push against the pilot's hand, about the bank.
fn push(toward_deg: f64, strength: f64) -> ServoDemand {
    ServoDemand {
        power: true,
        push: EnvelopePush {
            roll: Some(Push {
                toward_deg,
                strength,
            }),
            pitch: None,
        },
        ..ServoDemand::default()
    }
}

/// A servo that has the whole share is clutched in, and the hand on the yoke does not overcome it.
#[test]
fn the_strongest_push_leaves_the_pilot_what_the_aircraft_says() {
    for (strength, part) in [(0.25, 0.1), (1.0, 0.4), (3.0, 0.4)] {
        let pushed = asked(&push(31.0, strength));
        assert_eq!((pushed.roll, pushed.pitch), (share(31.0, part), None));
    }
    for (greatest, expected) in [
        (1.0, share(31.0, 1.0)),
        (7.0, share(31.0, 1.0)),
        (0.0, None),
        (-0.4, None),
        (f64::NAN, None),
    ] {
        let pushed = servo_demand(&push(31.0, 1.0), &Yoke::default(), greatest);
        assert_eq!(pushed.roll, expected, "{greatest}");
    }
}

#[test]
fn the_autopilot_has_the_whole_servos_whatever_a_push_has() {
    let flown = ServoDemand {
        push: push(31.0, 0.25).push,
        ..FLIES
    };
    for greatest in [PUSH, 0.0] {
        let flown = servo_demand(&flown, &Yoke::default(), greatest);
        assert_eq!(
            (flown.roll, flown.pitch),
            (share(-12.0, 1.0), share(3.5, 1.0))
        );
    }
}

#[test]
fn what_is_no_number_or_no_strength_asks_for_nothing() {
    for (toward_deg, strength) in [(f64::NAN, 0.5), (10.0, f64::NAN), (10.0, 0.0), (10.0, -1.0)] {
        let pushed = asked(&push(toward_deg, strength));
        assert_eq!(pushed.roll, None, "{toward_deg} {strength}");
    }
    let nowhere = Commands {
        roll_deg: f64::INFINITY,
        ..LEVEL
    };
    let flown = asked(&ServoDemand {
        follow: Some(nowhere),
        ..FLIES
    });
    assert_eq!((flown.roll, flown.pitch), (None, share(3.5, 1.0)));
}

#[test]
fn the_trim_runs_as_the_autopilot_lets_the_switch_run_it() {
    for (way, held) in [
        (TrimWay::NoseUp, TrimSwitch::NoseUp),
        (TrimWay::NoseDown, TrimSwitch::NoseDown),
    ] {
        let of = ServoDemand {
            power: true,
            trim: TrimDemand::ByHand { way, rate: 0.5 },
            ..ServoDemand::default()
        };
        let runs = asked(&of);
        assert_eq!((runs.yoke.trim, runs.auto_trim), (held, false));
    }
    // The switch is held, and the autopilot does not follow it.
    let stuck = Yoke {
        trim: Reading::told(avionics_base::readings::TrimSwitch {
            arm: true,
            up: true,
            down: false,
        }),
        ..Yoke::default()
    };
    let of = ServoDemand {
        trim: TrimDemand::Off,
        ..FLIES
    };
    let runs = servo_demand(&of, &stuck, PUSH);
    assert_eq!(runs.yoke.trim, TrimSwitch::Released);
}
