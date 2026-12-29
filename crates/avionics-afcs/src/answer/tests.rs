// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use std::collections::HashSet;
use std::vec::Vec;

use avionics_base::cause::{About, AutopilotCause, What};
use avionics_base::readings::{Axis, Unit, UnitKind};

use super::*;

const SERVOS: [Axis; 4] = [Axis::Roll, Axis::Pitch, Axis::Yaw, Axis::PitchTrim];

/// Which causes cannot hold together: those with the same name here. The compiler asks for one
/// for each new cause.
const fn alternatives(cause: AutopilotCause) -> &'static str {
    match cause {
        AutopilotCause::DisconnectedByHand | AutopilotCause::DisconnectedByItself => "autopilot",
        AutopilotCause::YawDamperOffByHand | AutopilotCause::YawDamperOffByItself => "yaw damper",
        AutopilotCause::LateralModeLost => "lateral mode",
        AutopilotCause::VerticalModeLost => "vertical mode",
        AutopilotCause::NearsSlowest | AutopilotCause::TooSlow | AutopilotCause::TooFast => "speed",
        AutopilotCause::LevelsByItself => "level",
        AutopilotCause::EffortRight | AutopilotCause::EffortLeft => "roll effort",
        AutopilotCause::EffortUp | AutopilotCause::EffortDown => "pitch effort",
        AutopilotCause::ServoFailed => "servo",
        AutopilotCause::TrimSwitchStuck => "trim switch",
        AutopilotCause::SystemFailed => "system",
        AutopilotCause::TestRuns | AutopilotCause::TestFailed => "test",
        AutopilotCause::WaitsForLowerAltitude => "descent",
    }
}

/// What a cause can be about, each of which holds beside the others.
fn subjects(cause: AutopilotCause) -> Vec<About> {
    let servo = |axis| {
        About::Unit(Unit {
            kind: UnitKind::Servo(axis),
            number: 1,
        })
    };
    match cause {
        AutopilotCause::ServoFailed => SERVOS.map(servo).to_vec(),
        AutopilotCause::EffortRight | AutopilotCause::EffortLeft => [servo(Axis::Roll)].to_vec(),
        AutopilotCause::EffortUp | AutopilotCause::EffortDown => [servo(Axis::Pitch)].to_vec(),
        _ => [About::Deck].to_vec(),
    }
}

#[test]
fn there_is_room_for_every_cause_that_can_hold_at_once_and_for_no_more() {
    let mut met = HashSet::new();
    let mut causes = Causes::default();
    for cause in AutopilotCause::ALL {
        for about in subjects(cause) {
            if met.insert((alternatives(cause), about)) {
                let held = causes.push(Cause::new(What::Autopilot(cause), about));
                assert_eq!(held, Ok(()), "{cause:?} {about:?}");
            }
        }
    }
    assert_eq!(causes.len(), CAUSES);
}
