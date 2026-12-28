// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The radios to talk with and to navigate by: how they are tuned, and what the audio panel does with them.
//!
//! X-Plane has no squelch that the crew could switch off, so of that nothing is told. It has one switch for
//! listening to a radio to navigate by and none for the identifier alone: whoever listens hears the
//! identifier, so that switch is taken for both.

use avionics_base::readings::{Failure, Kilohertz, Percent, Radio, Range, Reading};

use super::reading;
use crate::datarefs;
use crate::record::Record;

/// How a radio stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Standing {
    /// It is switched off or has no power.
    Off,
    Failed,
    Works,
}

/// How radio `index` of a kind stands. A switch that is on is no power, and without power nobody
/// can say that it has failed.
pub(super) fn standing(
    record: &Record,
    radio: datarefs::Radio,
    index: usize,
    is_fed: bool,
) -> Standing {
    use datarefs::Part::{BoxFails, Fails, Power};
    let path = |part| radio.of(part, index);
    if !is_fed {
        Standing::Off
    } else if record.has_failed(&path(Fails)) || record.has_failed(&path(BoxFails)) {
        Standing::Failed
    } else if record.number(&path(Power)) == Some(0.0) {
        Standing::Off
    } else {
        Standing::Works
    }
}

/// Radio `index` of a kind. One that is switched off or has no power has no data, and there is no
/// frequency of zero.
pub(super) fn radio_of(
    record: &Record,
    radio: datarefs::Radio,
    index: usize,
    is_fed: bool,
    range: Range<Kilohertz>,
) -> Radio {
    use datarefs::Part::{Active, Standby, Volume};
    let standing = standing(record, radio, index, is_fed);
    let has_failed = standing == Standing::Failed;
    let tuned = |part| {
        let value = record.value(&radio.of(part, index));
        let value = value.filter(|value| *value != 0.0 && standing != Standing::Off);
        reading(has_failed, value.map(|value| value * radio.khz()), range)
    };
    // What is not read is not told of a radio that has failed either.
    let fact = |known: Option<bool>| match known.filter(|_| standing != Standing::Off) {
        None => Reading::no_data(),
        Some(_) if has_failed => Reading::failed(Failure::Told),
        Some(known) => Reading::told(known),
    };
    let flag = |path: String| fact(record.number(&path).map(|number| number != 0.0));
    let share = record.number(&radio.of(Volume, index));
    let share = share.filter(|_| standing != Standing::Off);
    let volume = Range::<Percent>::new(0.0, 100.0).map_or_else(Reading::no_data, |range| {
        let percent = share.map(|share| share * 100.0);
        reading(has_failed && percent.is_some(), percent, range)
    });
    let has = Radio {
        active: tuned(Active),
        standby: tuned(Standby),
        volume,
        ..Radio::default()
    };
    match radio {
        datarefs::Radio::Com => Radio {
            selected_to_transmit: fact(is_selected(record, index)),
            transmitting: flag(datarefs::transmits(index)),
            receiving: flag(datarefs::receives(index)),
            ..has
        },
        datarefs::Radio::Nav => Radio {
            ident_audio: flag(datarefs::listens(index)),
            ..has
        },
    }
}

/// Whether radio `index` to talk with is the one that is selected for transmitting. Of another number than
/// those of the two nobody can say it.
fn is_selected(record: &Record, index: usize) -> Option<bool> {
    let selected = record.number(datarefs::TRANSMITTER)?;
    let numbers = [6.0, 7.0];
    numbers
        .contains(&selected)
        .then(|| numbers.get(index) == Some(&selected))
}
