// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use core::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::*;
use crate::demand::{Commands, Push};
use crate::modes::{Lateral, Vertical};

/// Whatever is shown can go over a link, and be read by the other display.
fn goes_over_a_link<T: Serialize + DeserializeOwned>(value: &T) -> T {
    let written = serde_json::to_string(value).unwrap();
    serde_json::from_str(&written).unwrap()
}

#[test]
fn another_display_reads_what_is_shown_as_it_was() {
    let since = Duration::from_millis(1_500);
    let director = Director {
        lateral: Lateral::VorApproach,
        vertical: Vertical::DescentCapture,
        lateral_armed: Some(Lateral::BackCourse),
        vertical_armed: Armed {
            altitude: Some(Vertical::Altitude),
            descent: true,
            path: Some(Vertical::Glideslope),
        },
        set_back: Some(SetBack::Both),
        kept_bank_deg: Some(-12.5),
        reference: Some(Reference::Altitude(3_000.0)),
        commands: Some(Commands {
            roll_deg: 0.1,
            pitch_deg: -2.3,
        }),
        flashing: Flashing {
            lateral: Some(since),
            vertical: None,
            reference: Some(Duration::ZERO),
            lost_lateral: None,
            lost_vertical: Some(Lost {
                mode: Vertical::Glidepath,
                since,
            }),
        },
    };
    let push = Push {
        toward_deg: 30.0,
        strength: 0.7,
    };
    let shown = Shown {
        director: Some(director),
        has_attitude: true,
        is_steered_by_hand: true,
        disconnected: Some(Disconnected {
            by_itself: true,
            since,
            flashes: true,
            sounds: false,
        }),
        servos: ServosShown {
            test: ServoTest::Failed,
            failed: FailedServos {
                roll: false,
                pitch: true,
                yaw: false,
            },
            trim: TrimShown::SwitchStuck,
            roll_effort: Some(Side::Left),
            pitch_effort: Some(Nose::Down),
            ..ServosShown::default()
        },
        speed: SpeedShown {
            nears_slowest: true,
            beyond: Some(SpeedLimit::Slowest),
            acts: true,
        },
        protection: Protection {
            is_on: true,
            watches: true,
            push: EnvelopePush {
                roll: Some(push),
                pitch: None,
            },
        },
        waits_for_lower_altitude: true,
        ..Shown::default()
    };
    assert_eq!(goes_over_a_link(&shown), shown);
    assert_eq!(goes_over_a_link(&Shown::default()), Shown::default());
}

#[test]
fn a_servo_that_has_failed_is_named_by_its_axis() {
    let axes = [Axis::Roll, Axis::Pitch, Axis::Yaw, Axis::PitchTrim];
    let failed = |servos: ServosShown| axes.map(|axis| servos.has_failed(axis));
    let works = ServosShown::default();
    assert_eq!(failed(works), [false; 4]);
    let with = |failed| ServosShown { failed, ..works };
    let none = FailedServos::default();
    let trimmed = |trim| ServosShown { trim, ..works };
    for (servos, expected) in [
        (
            with(FailedServos { roll: true, ..none }),
            [true, false, false, false],
        ),
        (
            with(FailedServos {
                pitch: true,
                ..none
            }),
            [false, true, false, false],
        ),
        (
            with(FailedServos { yaw: true, ..none }),
            [false, false, true, false],
        ),
        (trimmed(TrimShown::Failed), [false, false, false, true]),
        (trimmed(TrimShown::SwitchStuck), [false; 4]),
    ] {
        assert_eq!(failed(servos), expected, "{servos:?}");
    }
}

#[test]
fn the_armed_modes_come_in_the_order_in_which_they_are_shown() {
    let armed = Armed {
        altitude: Some(Vertical::SelectedCapture),
        descent: true,
        path: Some(Vertical::Glidepath),
    };
    let modes = [
        Vertical::SelectedCapture,
        Vertical::Descent,
        Vertical::Glidepath,
    ];
    assert!(armed.modes().eq(modes));
    assert_eq!(Armed::default().modes().count(), 0);
}
