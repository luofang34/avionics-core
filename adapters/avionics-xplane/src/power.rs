// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Whether the units have power, by what the deck says that they hang on.

use crate::datarefs::Bus;
use crate::datarefs::servos::{COMPUTER_FAILS, POWER};
use crate::installation::{ServoSupply, Supply};
use crate::record::Record;

/// Whether something that feeds a unit is alive. A bus of which X-Plane tells no voltage is not.
pub(crate) fn has_power(record: &Record, supply: Option<Supply>) -> bool {
    let volts = |bus: &u8| {
        let index = usize::from(*bus).checked_sub(1)?;
        record.number(&Bus::Volts.of(index))
    };
    supply.is_none_or(|Supply { buses, least }| {
        let mut volts = buses.iter().filter_map(volts);
        volts.any(|volts| volts >= least.0)
    })
}

/// What the servos of an autopilot have of what they hang on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ServoPower {
    On,
    Off,
    /// The computer has failed that has them. X-Plane tells of no power then, which would leave the crew
    /// without the reason.
    Failed,
}

/// What the servos say and whether they are moved both go by this.
pub(crate) fn of_servos(record: &Record, supply: Option<ServoSupply>) -> ServoPower {
    let (has_failed, is_on) = match supply {
        Some(ServoSupply::Autopilot) => (record.has_failed(COMPUTER_FAILS), record.flag(POWER)),
        Some(ServoSupply::Buses(supply)) => (false, has_power(record, Some(supply))),
        None => (false, true),
    };
    match (has_failed, is_on) {
        (true, _) => ServoPower::Failed,
        (false, true) => ServoPower::On,
        (false, false) => ServoPower::Off,
    }
}
