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

fn asked(of: &ServoDemand) -> Asked {
    servo_demand(of, &Yoke::default())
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
        assert_eq!(servo_demand(&of, &held), expected);
    }
    // One that is let go, and one of which nobody knows, takes no power away.
    for let_go in [Reading::told(false), Reading::no_data()] {
        let yoke = Yoke {
            disconnect: let_go,
            ..Yoke::default()
        };
        assert!(!servo_demand(&FLIES, &yoke).yoke.disconnect);
    }
}

#[test]
fn a_push_has_its_own_strength_against_the_pilot_and_all_of_it_while_the_autopilot_flies() {
    let push = EnvelopePush {
        roll: Some(Push {
            toward_deg: 31.0,
            strength: 0.25,
        }),
        pitch: None,
    };
    let by_hand = ServoDemand {
        power: true,
        push,
        ..ServoDemand::default()
    };
    let pushed = asked(&by_hand);
    assert_eq!((pushed.roll, pushed.pitch), (share(31.0, 0.25), None));
    let flown = asked(&ServoDemand { push, ..FLIES });
    assert_eq!(
        (flown.roll, flown.pitch),
        (share(31.0, 1.0), share(3.5, 1.0))
    );
}

#[test]
fn what_is_no_number_or_no_strength_asks_for_nothing() {
    for (toward_deg, strength, expected) in [
        (f64::NAN, 0.5, None),
        (10.0, f64::NAN, None),
        (10.0, 0.0, None),
        (10.0, -1.0, None),
        (10.0, 3.0, share(10.0, 1.0)),
    ] {
        let of = ServoDemand {
            power: true,
            push: EnvelopePush {
                roll: None,
                pitch: Some(Push {
                    toward_deg,
                    strength,
                }),
            },
            ..ServoDemand::default()
        };
        assert_eq!(asked(&of).pitch, expected, "{toward_deg} {strength}");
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
    assert_eq!(servo_demand(&of, &stuck).yoke.trim, TrimSwitch::Released);
}
