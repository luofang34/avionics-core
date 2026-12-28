// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The transponder: what it says, and what a deck asks of it.
//!
//! The simulator has one and gives it no number. Four bits hold each digit of its code, the first
//! digit highest. For what is sent the pages say so; for what is read they name only the unit, and
//! that it is the same there is assumed.
//!
//! **The code that is read is not certain.** It was not yet compared with the real simulator. If that
//! tells it in another way, most codes have no data and some are taken for others. So no deck
//! shows it before a flight beside the simulator has shown its unit.
//!
//! **The mode is read and not written.** The simulator has events for the code and for the
//! identification, and its pages name none for the mode.

use avionics_base::readings::{Failure, Reading, Transponder};
use avionics_base::transponder::{Code, Mode, Squawk, Working};

use crate::error::SquawkError;
use crate::installation::Installation;
use crate::names;
use crate::record::{Condition, Record};
use crate::sensing::told;
use crate::simulator::Event;

const SET_CODE: &str = "XPNDR_SET";
const IDENTIFY: &str = "XPNDR_IDENT_ON";
/// Bits of a digit.
const BITS: u32 = 4;

/// The names of the events that are sent to it, if one is `fitted`.
pub(crate) fn names(fitted: &Installation) -> Vec<&'static str> {
    let has_one = fitted.transponder;
    has_one
        .then_some([SET_CODE, IDENTIFY])
        .into_iter()
        .flatten()
        .collect()
}

/// The events that do what `squawk` asks. All of them are there or none.
pub(crate) fn events(squawk: &Squawk, fitted: &Installation) -> Result<Vec<Event>, SquawkError> {
    if !fitted.transponder || squawk.transponder != names::TRANSPONDER {
        return Err(SquawkError::NoTransponder);
    }
    if squawk.mode.is_some() {
        return Err(SquawkError::NoMode);
    }
    let code = squawk.code.map(|code| Event {
        name: SET_CODE,
        value: packed(code),
    });
    let ident = squawk.ident.then_some(Event {
        name: IDENTIFY,
        value: 0,
    });
    Ok(code.into_iter().chain(ident).collect())
}

/// What it says in `record`. One that the aircraft does not have says nothing; one that is off
/// or running a self-test reports `is_on` and `testing` separately. Nothing tells whether it
/// answers a radar.
pub(crate) fn hear(record: &Record) -> Transponder {
    if record.value(names::SQUAWKS) == Some(0.0) {
        return Transponder::default();
    }
    match record.condition(names::SQUAWK_FAILS) {
        Condition::Failed => return failed(),
        Condition::Blank => return Transponder::default(),
        Condition::Works => {}
    }
    let Some(number) = record.value(names::SQUAWK_STATE) else {
        return Transponder::default();
    };
    let code = record
        .value(names::SQUAWK)
        .and_then(unpacked)
        .map_or_else(Reading::no_data, Reading::told);
    if number == 0.0 {
        return Transponder {
            code,
            mode: Reading::no_data(),
            working: Reading::no_data(),
            replying: Reading::no_data(),
            identifying: Reading::told(false),
            is_on: Reading::told(false),
            testing: Reading::told(false),
        };
    }
    if number == 2.0 {
        return Transponder {
            code,
            mode: Reading::no_data(),
            working: Reading::no_data(),
            replying: Reading::no_data(),
            identifying: told(record.value(names::IDENTIFIES)),
            is_on: Reading::told(true),
            testing: Reading::told(true),
        };
    }
    let Some((mode, working)) = state(number) else {
        return Transponder::default();
    };
    Transponder {
        code,
        mode: Reading::told(mode),
        working: Reading::told(working),
        replying: Reading::no_data(),
        identifying: told(record.value(names::IDENTIFIES)),
        is_on: Reading::told(true),
        testing: Reading::told(false),
    }
}

fn failed() -> Transponder {
    Transponder {
        code: Reading::failed(Failure::Told),
        mode: Reading::failed(Failure::Told),
        working: Reading::failed(Failure::Told),
        replying: Reading::failed(Failure::Told),
        identifying: Reading::failed(Failure::Told),
        is_on: Reading::failed(Failure::Told),
        testing: Reading::failed(Failure::Told),
    }
}

/// What the crew has chosen by the `number` of the state, and what the transponder does in it: 1 is
/// standby, 3 is without the altitude, 4 with it and 5 on the ground. That the altitude is chosen
/// in the last one is assumed. None when it is off, which is 0, or being tested, which is 2.
fn state(number: f64) -> Option<(Mode, Working)> {
    let is = |state: f64| number == state;
    if is(1.0) {
        Some((Mode::Standby, Working::Standby))
    } else if is(3.0) {
        Some((Mode::On, Working::On))
    } else if is(4.0) {
        Some((Mode::Altitude, Working::Altitude))
    } else if is(5.0) {
        Some((Mode::Altitude, Working::Ground))
    } else {
        None
    }
}

/// A code as the simulator has it.
fn packed(code: Code) -> u32 {
    let digits = code.digits().into_iter();
    digits.fold(0, |number, digit| (number << BITS) | u32::from(digit))
}

/// The code of a `number` of four digits. None when one of them is above seven.
fn unpacked(number: f64) -> Option<Code> {
    let is_whole = number.fract() == 0.0 && (0.0..=f64::from(u16::MAX)).contains(&number);
    let number = is_whole.then_some(number as u16)?;
    // Four bits, which fit.
    let digits = [12, 8, 4, 0].map(|below| ((number >> below) & 0xF) as u8);
    Code::from_digits(digits)
}
