// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The blocks of a recording in bytes.

use std::io::{ErrorKind, Read, Write};

use avionics_base::readings::{Axis, Failure, State, Unit, UnitKind};
use avionics_base::step::{Event, EventNumber, Happening, Of};
use avionics_base::time::Time;

use crate::bytes::Parts;
use crate::error::RecordError;
use crate::head::Head;
use crate::row::{Body, Cell, Input, Place, Row, Step};

const MARK: [u8; 8] = *b"AVRECORD";
/// The number of the format. Whatever is read otherwise than before raises it.
const FORMAT: u32 = 1;
/// The longest body.
const LONGEST: usize = 16 << 20;

const HEAD: u8 = 1;
const EVENT: u8 = 2;
const INPUT: u8 = 3;
const COMMAND: u8 = 4;
const STEP: u8 = 5;
const REWIND: u8 = 6;
const END: u8 = 7;

/// The state of an output that is not there any more.
const GONE: u8 = 255;

const STATES: [State; 8] = [
    State::Valid,
    State::NoData,
    State::Test,
    State::Failed(Failure::Told),
    State::Failed(Failure::NotFinite),
    State::Failed(Failure::OutOfRange),
    State::Failed(Failure::Silent),
    State::Failed(Failure::Ahead),
];

/// The number of a state. The compiler asks for one for each new state.
pub(crate) const fn state_code(state: State) -> u8 {
    match state {
        State::Valid => 0,
        State::NoData => 1,
        State::Test => 2,
        State::Failed(Failure::Told) => 3,
        State::Failed(Failure::NotFinite) => 4,
        State::Failed(Failure::OutOfRange) => 5,
        State::Failed(Failure::Silent) => 6,
        State::Failed(Failure::Ahead) => 7,
    }
}

const fn unit_code(kind: UnitKind) -> u8 {
    match kind {
        UnitKind::Attitude => 0,
        UnitKind::AirData => 1,
        UnitKind::SatelliteReceiver => 2,
        UnitKind::Standby => 3,
        UnitKind::Display => 4,
        UnitKind::Magnetometer => 5,
        UnitKind::EngineInterface => 6,
        UnitKind::Servo(Axis::Roll) => 7,
        UnitKind::Servo(Axis::Pitch) => 8,
        UnitKind::Servo(Axis::Yaw) => 9,
        UnitKind::Servo(Axis::PitchTrim) => 10,
        UnitKind::Com => 11,
        UnitKind::Nav => 12,
        UnitKind::Transponder => 13,
        UnitKind::AudioPanel => 14,
        UnitKind::Navigator => 15,
        UnitKind::Bus => 16,
        UnitKind::Airframe => 17,
        UnitKind::Yoke => 18,
        UnitKind::Dme => 19,
        UnitKind::MarkerReceiver => 20,
        UnitKind::Adf => 21,
    }
}

const UNITS: [UnitKind; 22] = [
    UnitKind::Attitude,
    UnitKind::AirData,
    UnitKind::SatelliteReceiver,
    UnitKind::Standby,
    UnitKind::Display,
    UnitKind::Magnetometer,
    UnitKind::EngineInterface,
    UnitKind::Servo(Axis::Roll),
    UnitKind::Servo(Axis::Pitch),
    UnitKind::Servo(Axis::Yaw),
    UnitKind::Servo(Axis::PitchTrim),
    UnitKind::Com,
    UnitKind::Nav,
    UnitKind::Transponder,
    UnitKind::AudioPanel,
    UnitKind::Navigator,
    UnitKind::Bus,
    UnitKind::Airframe,
    UnitKind::Yoke,
    UnitKind::Dme,
    UnitKind::MarkerReceiver,
    UnitKind::Adf,
];

const fn happening_code(what: Happening) -> u8 {
    match what {
        Happening::PowerOn => 0,
        Happening::PowerOff => 1,
        Happening::Rewind => 2,
        Happening::ClockSet => 3,
    }
}

const HAPPENINGS: [Happening; 4] = [
    Happening::PowerOn,
    Happening::PowerOff,
    Happening::Rewind,
    Happening::ClockSet,
];

fn known<T: Copy>(all: &[T], code: u8) -> Result<T, RecordError> {
    let known = all.get(usize::from(code)).copied();
    known.ok_or(RecordError::Damaged("a code is not known"))
}

fn put_event(out: &mut Vec<u8>, event: &Event) {
    out.extend(event.number.get().to_le_bytes());
    out.extend(event.at.micros().to_le_bytes());
    out.extend(match event.of {
        Of::Deck => [0; 3],
        Of::Unit(unit) => [1, unit_code(unit.kind), unit.number],
    });
    out.push(happening_code(event.what));
}

fn read_event(parts: &mut Parts<'_>) -> Result<Event, RecordError> {
    let number = EventNumber::from_recorded(parts.eight()?);
    let at = Time::from_micros(parts.eight()?);
    let of = match parts.array()? {
        [0, 0, 0] => Of::Deck,
        [1, kind, number] => Of::Unit(Unit {
            kind: known(&UNITS, kind)?,
            number,
        }),
        _ => return Err(RecordError::Damaged("an event is of nobody")),
    };
    let what = known(&HAPPENINGS, parts.byte()?)?;
    Ok(Event {
        number,
        at,
        of,
        what,
    })
}

fn put_place(out: &mut Vec<u8>, place: Place) {
    out.extend(place.name.to_le_bytes());
    out.extend(place.index.to_le_bytes());
}

fn read_place(parts: &mut Parts<'_>) -> Result<Place, RecordError> {
    let (name, index) = (parts.two()?, parts.two()?);
    Ok(Place { name, index })
}

fn put_input(out: &mut Vec<u8>, input: &Input) {
    put_place(out, input.place);
    out.extend(input.at.micros().to_le_bytes());
    out.extend(input.under.get().to_le_bytes());
    out.push(state_code(input.state));
    match &input.body {
        Body::Bits(bits) => {
            out.push(0);
            out.extend(bits.to_le_bytes());
        }
        Body::Bytes(bytes) => {
            out.push(1);
            out.extend(bytes);
        }
    }
}

fn read_input(parts: &mut Parts<'_>) -> Result<Input, RecordError> {
    let place = read_place(parts)?;
    let at = Time::from_micros(parts.eight()?);
    let under = EventNumber::from_recorded(parts.eight()?);
    let state = known(&STATES, parts.byte()?)?;
    let body = match parts.byte()? {
        0 => Body::Bits(parts.eight()?),
        1 => Body::Bytes(parts.rest().to_vec()),
        _ => return Err(RecordError::Damaged("an input has no known form")),
    };
    Ok(Input {
        place,
        at,
        under,
        state,
        body,
    })
}

fn put_step(out: &mut Vec<u8>, step: &Step) -> Result<(), RecordError> {
    out.extend(step.now.micros().to_le_bytes());
    out.extend(step.digest);
    out.push(u8::from(step.is_whole));
    let too_many = |_| RecordError::Unfit("a step has too many outputs".to_owned());
    let count = u32::try_from(step.cells.len()).map_err(too_many)?;
    out.extend(count.to_le_bytes());
    for (place, cell) in &step.cells {
        put_place(out, *place);
        let (state, bits) = cell.map_or((GONE, 0), |cell| (state_code(cell.state), cell.bits));
        out.push(state);
        out.extend(bits.to_le_bytes());
    }
    Ok(())
}

fn read_step(parts: &mut Parts<'_>) -> Result<Step, RecordError> {
    let now = Time::from_micros(parts.eight()?);
    let digest = parts.array()?;
    let is_whole = match parts.byte()? {
        0 => false,
        1 => true,
        _ => return Err(RecordError::Damaged("a step is neither whole nor not")),
    };
    let mut cells = Vec::new();
    for _ in 0..parts.four()? {
        let place = read_place(parts)?;
        let (state, bits) = (parts.byte()?, parts.eight()?);
        let cell = if state == GONE {
            None
        } else {
            let state = known(&STATES, state)?;
            Some(Cell { state, bits })
        };
        cells.push((place, cell));
    }
    Ok(Step {
        now,
        digest,
        is_whole,
        cells,
    })
}

fn write_block(out: &mut impl Write, kind: u8, body: &[u8]) -> Result<(), RecordError> {
    let length = u32::try_from(body.len()).ok();
    let length = length.filter(|_| body.len() <= LONGEST);
    let length = length.ok_or_else(|| RecordError::Unfit("a block is too long".to_owned()))?;
    let mut block = vec![kind];
    block.extend(length.to_le_bytes());
    block.extend(body);
    Ok(out.write_all(&block)?)
}

/// Writes how the file begins.
pub(crate) fn write_head(out: &mut impl Write, head: &Head) -> Result<(), RecordError> {
    let body = head.bytes()?;
    out.write_all(&MARK)?;
    out.write_all(&FORMAT.to_le_bytes())?;
    write_block(out, HEAD, &body)
}

/// Writes what happened.
pub(crate) fn write_row(out: &mut impl Write, row: &Row) -> Result<(), RecordError> {
    let mut body = Vec::new();
    let kind = match row {
        Row::Event(event) => {
            put_event(&mut body, event);
            EVENT
        }
        Row::Input(input) => {
            put_input(&mut body, input);
            INPUT
        }
        Row::Command(command) => {
            body.extend(command);
            COMMAND
        }
        Row::Step(step) => {
            put_step(&mut body, step)?;
            STEP
        }
        Row::Rewind(event, to) => {
            put_event(&mut body, event);
            body.extend(to.to_le_bytes());
            REWIND
        }
        Row::End => END,
    };
    write_block(out, kind, &body)
}

/// Reads the next block. None at the end of the file.
fn read_block(from: &mut impl Read) -> Result<Option<(u8, Vec<u8>)>, RecordError> {
    let mut kind = [0];
    match from.read_exact(&mut kind) {
        Ok(()) => {}
        // Of one byte none has come.
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let [kind] = kind;
    let length = u32::from_le_bytes(whole(from)?) as usize;
    if length > LONGEST {
        return Err(RecordError::Damaged("a block is too long"));
    }
    let mut body = Vec::new();
    from.take(length as u64).read_to_end(&mut body)?;
    if body.len() != length {
        return Err(RecordError::Damaged("a block is cut off"));
    }
    Ok(Some((kind, body)))
}

fn whole<const N: usize>(from: &mut impl Read) -> Result<[u8; N], RecordError> {
    let mut bytes = [0; N];
    from.read_exact(&mut bytes).map_err(|error| {
        if error.kind() == ErrorKind::UnexpectedEof {
            RecordError::Damaged("a block is cut off")
        } else {
            error.into()
        }
    })?;
    Ok(bytes)
}

/// Reads how the file begins.
pub(crate) fn read_head(from: &mut impl Read) -> Result<Head, RecordError> {
    let mark = whole::<8>(from).map_err(|error| match error {
        RecordError::Damaged(_) => RecordError::Foreign,
        other => other,
    })?;
    if mark != MARK {
        return Err(RecordError::Foreign);
    }
    let format = u32::from_le_bytes(whole(from)?);
    if format != FORMAT {
        return Err(RecordError::Format(format));
    }
    match read_block(from)? {
        Some((HEAD, body)) => Head::read(&body),
        _ => Err(RecordError::Damaged("it does not begin with its head")),
    }
}

/// Reads what happened next. None at the end of the file.
pub(crate) fn read_row(from: &mut impl Read) -> Result<Option<Row>, RecordError> {
    let Some((kind, body)) = read_block(from)? else {
        return Ok(None);
    };
    let mut parts = Parts(&body);
    let row = match kind {
        EVENT => Row::Event(read_event(&mut parts)?),
        INPUT => Row::Input(read_input(&mut parts)?),
        COMMAND => Row::Command(parts.rest().to_vec()),
        STEP => Row::Step(read_step(&mut parts)?),
        REWIND => Row::Rewind(read_event(&mut parts)?, parts.eight()?),
        END => Row::End,
        _ => return Err(RecordError::Damaged("a block is of no known kind")),
    };
    parts.end()?;
    Ok(Some(row))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording holds these numbers: one that is given stays, and new ones follow.
    #[test]
    fn a_unit_is_read_as_the_one_that_was_written() {
        for (code, kind) in (0..).zip(UNITS) {
            assert_eq!(unit_code(kind), code, "{kind:?}");
        }
        assert!(known(&UNITS, unit_code(UnitKind::Adf) + 1).is_err());
    }
}
