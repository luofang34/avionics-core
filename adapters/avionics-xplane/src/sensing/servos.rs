// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the servos of the autopilot say.

use avionics_base::readings::{Axis, Failure, Message, Range, Reading, Servo, UnitKind};
use avionics_base::time::Time;
use avionics_servos::{CheckedGains, Effort};

use super::{message, reading};
use crate::datarefs::servos::{ALL_FAIL, OVERRIDE, PITCH_FAILS, PLACES, ROLL_FAILS, TRIM_FAILS};
use crate::power::ServoPower;
use crate::record::Record;

/// What the servos of the ailerons and of the elevator hold, from one record to the next.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Holding {
    /// None while they hold nothing.
    efforts: [Option<Effort>; 2],
    at: Option<Time>,
}

impl Holding {
    /// What the servos say in `record`, which is of the instant `at`, in an aircraft with these
    /// `gains` and with this `power`. There is none of the rudder, for which X-Plane has another one that
    /// nobody here moves.
    pub(super) fn servos(
        &mut self,
        record: &Record,
        at: Time,
        gains: &CheckedGains,
        power: ServoPower,
    ) -> Vec<Message<Servo>> {
        self.go_on(record, at, gains);
        let [roll, pitch] = self.efforts;
        let servos = [
            (Axis::Roll, ROLL_FAILS, roll),
            (Axis::Pitch, PITCH_FAILS, pitch),
            // What its motor has to hold X-Plane does not tell.
            (Axis::PitchTrim, TRIM_FAILS, None),
        ];
        let tell = |(axis, fails, effort): (Axis, &str, Option<Effort>)| {
            let effort = effort.map(|effort| effort.share(gains));
            let says = servo(record, power, (fails, effort));
            message((at, UnitKind::Servo(axis), 1), says)
        };
        servos.into_iter().map(tell).collect()
    }

    /// A servo holds something only while somebody has them, and not what it stood at before.
    fn go_on(&mut self, record: &Record, at: Time, gains: &CheckedGains) {
        let since = self.at.replace(at).and_then(|before| at.since(before));
        let passed = since.unwrap_or_default();
        let is_held = record.flag(OVERRIDE);
        for (effort, place) in self.efforts.iter_mut().zip(PLACES) {
            let holds = record.number(place).filter(|_| is_held);
            *effort = holds.map(|holds| {
                let mut effort = effort.unwrap_or_default();
                effort.go_on(holds, passed, gains);
                effort
            });
        }
    }
}

/// What the servo says whose own failure is `fails`. One without power says nothing.
fn servo(record: &Record, power: ServoPower, (fails, effort): (&str, Option<f64>)) -> Servo {
    let has_failed = match power {
        ServoPower::Off => return Servo::default(),
        ServoPower::On => record.has_failed(ALL_FAIL) || record.has_failed(fails),
        ServoPower::Failed => true,
    };
    Servo {
        is_ready: if has_failed {
            Reading::failed(Failure::Told)
        } else {
            Reading::told(true)
        },
        effort: Range::new(-1.0, 1.0)
            .map_or_else(Reading::no_data, |range| reading(has_failed, effort, range)),
    }
}
