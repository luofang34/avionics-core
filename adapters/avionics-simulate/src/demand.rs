// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! From what the autopilot asks of its servos to what the simulator's aircraft is to do.

use avionics_afcs::demand::{Push, ServoDemand, TrimDemand};
use avionics_base::readings::{TrimWay, Yoke};
use sim_avionics_bay::{AxisDemand, TrimSwitch, YokeButtons};

/// What the servos of the simulator are to do until the next step, for what `asked` is and with the
/// buttons that the crew holds on the `yoke`.
///
/// The autopilot has the whole of the servos while it flies. The strongest push of the envelope protection
/// has `greatest_push` of them, which belongs to the aircraft, and a weaker one less. Between nothing and
/// one the pilot can overcome it; at one the servo is clutched in as for the autopilot. A number that is
/// none asks for nothing. The motor of the simulator's trim has one speed, so that a slower one that is
/// asked for runs as fast as any.
#[must_use]
pub fn servo_demand(
    asked: &ServoDemand,
    yoke: &Yoke,
    greatest_push: f64,
) -> sim_avionics_bay::ServoDemand {
    let yoke = YokeButtons {
        disconnect: yoke.disconnect.known() == Some(true),
        // What the autopilot makes of the switch, and not the switch: one that is stuck moves nothing.
        trim: match asked.trim {
            TrimDemand::ByHand { way, .. } if asked.power => match way {
                TrimWay::NoseUp => TrimSwitch::NoseUp,
                TrimWay::NoseDown => TrimSwitch::NoseDown,
            },
            _ => TrimSwitch::Released,
        },
    };
    if !asked.power {
        return sim_avionics_bay::ServoDemand {
            yoke,
            ..Default::default()
        };
    }
    let axis = |attitude_deg: Option<f64>, push: Option<Push>| {
        let flown = attitude_deg.map(|attitude_deg| (attitude_deg, 1.0));
        let pushed = push.and_then(|push| {
            let share = part(push.strength)? * part(greatest_push)?;
            Some((push.toward_deg, share))
        });
        let (attitude_deg, share) = flown.or(pushed)?;
        attitude_deg.is_finite().then_some(AxisDemand {
            attitude_deg,
            share,
        })
    };
    sim_avionics_bay::ServoDemand {
        roll: axis(asked.follow.map(|of| of.roll_deg), asked.push.roll),
        pitch: axis(asked.follow.map(|of| of.pitch_deg), asked.push.pitch),
        auto_trim: asked.trim == TrimDemand::Automatic,
        yaw_damper: asked.yaw,
        yoke,
    }
}

/// A part of a whole. None where it is nothing or no number.
fn part(value: f64) -> Option<f64> {
    (value > 0.0).then(|| value.min(1.0))
}
