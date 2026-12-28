// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! From the simulator's variables to what the units of the aircraft say.
//!
//! The simulator tells some values as an instrument shows them, and some as they are in its world.
//! No display reads the second kind: a unit stands in between, which has a range and can fail.
//!
//! | Value | Stands for | As shown |
//! |---|---|---|
//! | pitch, bank, heading | attitude unit 1, which is the module `attitude` | no |
//! | rate of turn | the same unit, by the simulator's turn indicator | yes |
//! | side force, load factor | its accelerometers | no |
//! | airspeed, pressure altitude, vertical speed | air data unit 1 | yes |
//! | Mach number, temperature outside | the same unit, which is the module `air` | no |
//! | track, speed over the ground | satellite receiver 1 | yes |
//! | place and height | satellite receiver 1 | yes |
//! | vertical speed over the sea | satellite receiver 1 | no |
//! | magnetic variation | the model of the field, no unit | no |
//! | frequencies | the radio itself | yes |
//! | code, mode and identification | transponder 1 | yes |
//! | volts and load | the bus | yes |
//! | on the ground | the switches on the wheels | yes |
//! | pitch trim | its own sensor | yes |
//! | engines, tanks, batteries | engine interface 1 | yes |
//!
//! **Pitch and bank** are to come from the simulator's `ATTITUDE INDICATOR` instead, once a flight has
//! shown which instrument that is and how it lags. That changes the module `attitude` alone. The
//! heading stays with the unit: the only one that the simulator shows is of a gyroscope that drifts.
//!
//! **Faults.** The simulator has one for each instrument, which says that it has failed or that it is
//! blank. A value that is blank has no data. Which of its aircraft set them is not known. It has
//! none for the satellite receiver, and for the radios to navigate by only one of their
//! instruments, which is not read here.
//!
//! **Power.** The attitude unit hangs on the buses that the deck names. Of the others nothing is known,
//! so the air data unit, the receiver and the engine interface go on without power. A radio to talk
//! with tells that it has none. The displays get messages without a voltage: which bus feeds which
//! is not known, and whether one is on, the page in the cockpit is to tell.
//!
//! **The batteries** tell nothing while they are charged. That a current above zero is one that a
//! battery gives is assumed.

mod air;
mod attitude;
mod powerplant;

use avionics_base::earth::{wrap_180, wrap_360};
use avionics_base::readings::{
    AirData, Airframe, Attitude, Bus, Display, Failure, Heading, Kilohertz, Message, Part,
    Position, Quantity, Radio, Range, Reading, Readings, Track, Transponder, Unit, UnitKind,
    Variation,
};
use avionics_base::step::Pacer;
use avionics_base::time::Time;

use crate::installation::Installation;
use crate::names::{self, Name, RADIOS, up_to};
use crate::record::{Condition, Record};
use crate::transponder;

const RECEIVER: Unit = Unit {
    kind: UnitKind::SatelliteReceiver,
    number: 1,
};

/// What the units said last. Messages keep the instant they are of, so what is handed over
/// again only gets older.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sensed {
    attitude: Option<Message<Attitude>>,
    heading: Option<Message<Heading>>,
    air: Option<Message<AirData>>,
    track: Option<Message<Track>>,
    position: Option<Message<Position>>,
    variation: Option<Message<Variation>>,
    airframe: Option<Message<Airframe>>,
    displays: Vec<Message<Display>>,
    radios: Vec<Message<Radio>>,
    transponder: Option<Message<Transponder>>,
    buses: Vec<Message<Bus>>,
    powerplant: powerplant::Heard,
}

impl Sensed {
    /// The same for the avionics.
    #[must_use]
    pub fn readings(&self) -> Readings<'_> {
        Readings {
            attitude: self.attitude.as_slice(),
            heading: self.heading.as_slice(),
            air: self.air.as_slice(),
            variation: self.variation,
            track: self.track.as_slice(),
            position: self.position.as_slice(),
            airframe: self.airframe,
            displays: &self.displays,
            radios: &self.radios,
            transponders: self.transponder.as_slice(),
            buses: &self.buses,
            engines: &self.powerplant.engines,
            cylinders: &self.powerplant.cylinders,
            tanks: &self.powerplant.tanks,
            batteries: &self.powerplant.batteries,
            ..Readings::NONE
        }
    }
}

/// The units of the aircraft, with what they remember between two records.
#[derive(Debug, Clone, PartialEq)]
pub struct Sensors {
    installation: Installation,
    attitude: attitude::Unit,
    /// What the attitude unit said last. Without power it says nothing more, and that grows old.
    lies: Option<(Message<Attitude>, Message<Heading>)>,
}

impl Sensors {
    /// The units of `installation`, which have measured nothing yet.
    #[must_use]
    pub fn new(installation: Installation) -> Self {
        Self {
            installation,
            attitude: attitude::Unit::default(),
            lies: None,
        }
    }

    /// What the units say in `record`, at the instant that its flight had for `pacer`, which
    /// [went on](crate::Turn::go_on) to it. In another flight they begin anew. None when that was
    /// before the start.
    pub fn sense(&mut self, record: &Record, pacer: &Pacer) -> Option<Sensed> {
        let at = pacer.time_of(record.clock()?)?;
        if record.begins() {
            self.attitude = attitude::Unit::default();
            self.lies = None;
        }
        Some(self.sense_at(record, at))
    }

    /// What the units say of the moment `at` that `record` tells of.
    pub(crate) fn sense_at(&mut self, record: &Record, at: Time) -> Sensed {
        let Installation {
            ranges, powerplant, ..
        } = &self.installation;
        let fitted = &self.installation.attitude;
        let one = |kind| (at, kind, 1);
        if let Some((attitude, heading)) = self.attitude.measure(record, at, fitted, ranges) {
            let unit = one(UnitKind::Attitude);
            self.lies = Some((message(unit, attitude), message(unit, heading)));
        }
        Sensed {
            attitude: self.lies.map(|(attitude, _)| attitude),
            heading: self.lies.map(|(_, heading)| heading),
            air: Some(message(one(UnitKind::AirData), self.air(record))),
            track: Some(message(one(RECEIVER.kind), self.track(record))),
            position: Some(message(one(RECEIVER.kind), self.position(record))),
            variation: Some(self.variation(record, at)),
            airframe: Some(message(one(UnitKind::Airframe), airframe(record))),
            displays: (1..=self.installation.displays)
                .map(|number| message((at, UnitKind::Display, number), Display::default()))
                .collect(),
            radios: self.radios(record, at),
            transponder: (self.installation.transponder)
                .then(|| message(one(UnitKind::Transponder), transponder::hear(record))),
            buses: self.buses(record, at),
            powerplant: powerplant::hear(record, at, powerplant, ranges),
        }
    }

    fn air(&self, record: &Record) -> AirData {
        let ranges = &self.installation.ranges;
        // Wind from behind is no airspeed and no fault, as in the law of airspeed indicators.
        let airspeed = record.value(names::AIRSPEED);
        let airspeed = airspeed.map(|knots| if knots < 0.0 { 0.0 } else { knots });
        AirData {
            airspeed: reading(
                record.condition(names::AIRSPEED_FAILS),
                airspeed,
                ranges.airspeed,
            ),
            pressure_altitude: reading(
                record.condition(names::ALTITUDE_FAILS),
                record.value(names::PRESSURE_ALTITUDE),
                ranges.pressure_altitude,
            ),
            // The pressure altitude jumps now and then, so it is not worked out of that.
            vertical_speed: reading(
                record.condition(names::CLIMB_FAILS),
                record.value(names::VERTICAL_SPEED),
                ranges.vertical_speed,
            ),
            mach: air::mach(record, ranges.mach),
            outside_temperature: air::outside_temperature(record, ranges.outside_temperature),
        }
    }

    fn track(&self, record: &Record) -> Track {
        let ranges = &self.installation.ranges;
        let speed = record.value(names::GROUND_SPEED);
        let least = self.installation.least_speed_for_track.0;
        let moves = speed.is_some_and(|knots| knots >= least);
        let track = record.value(names::TRACK).map(wrap_360);
        Track {
            true_track: measured(track.filter(|_| moves), ranges.bearing),
            ground_speed: measured(speed, ranges.ground_speed),
        }
    }

    fn position(&self, record: &Record) -> Position {
        let ranges = &self.installation.ranges;
        let climb = record.value(names::CLIMB).map(|feet| feet * 60.0);
        Position {
            latitude: measured(record.value(names::LATITUDE), ranges.latitude),
            longitude: measured(record.value(names::LONGITUDE), ranges.longitude),
            height_above_sea: measured(record.value(names::HEIGHT), ranges.height_above_sea),
            vertical_speed: measured(climb, ranges.vertical_speed),
            ..Position::default()
        }
    }

    /// The model of the field knows it where the receiver knows the place. It is the difference of
    /// the two headings, whose sign is certain.
    fn variation(&self, record: &Record, at: Time) -> Message<Variation> {
        let east = record
            .value(names::TRUE_HEADING)
            .zip(record.value(names::HEADING))
            .map(|(truly, magnetic)| wrap_180(truly - magnetic));
        let east = measured(east, self.installation.ranges.variation);
        Message::worked_out(Part::FieldModel, RECEIVER, at, [], Variation { east })
    }

    fn radios(&self, record: &Record, at: Time) -> Vec<Message<Radio>> {
        let Installation {
            coms, navs, ranges, ..
        } = &self.installation;
        let com = |(index, number)| {
            let is = com_condition(record, index);
            let names = [names::COM_ACTIVE, names::COM_STANDBY];
            let radio = radio(record, names, index, is, ranges.com);
            message((at, UnitKind::Com, number), radio)
        };
        let nav = |(index, number)| {
            let is = nav_condition(record, index);
            let names = [names::NAV_ACTIVE, names::NAV_STANDBY];
            let radio = radio(record, names, index, is, ranges.nav);
            message((at, UnitKind::Nav, number), radio)
        };
        let coms = up_to(*coms, RADIOS).zip(1..).map(com);
        coms.chain(up_to(*navs, RADIOS).zip(1..).map(nav)).collect()
    }

    fn buses(&self, record: &Record, at: Time) -> Vec<Message<Bus>> {
        let ranges = &self.installation.ranges;
        let numbered = (1..=u8::MAX).zip(self.installation.buses);
        let tell = |(number, index): (u8, &u32)| {
            let bus = Bus {
                volts: measured(record.of(names::BUS_VOLTS, *index), ranges.volts),
                load: measured(record.of(names::BUS_LOAD, *index), ranges.load),
            };
            message((at, UnitKind::Bus, number), bus)
        };
        numbered.map(tell).collect()
    }
}

fn message<T>((at, kind, number): (Time, UnitKind, u8), body: T) -> Message<T> {
    Message::measured(at, kind, number, body)
}

/// A unit that has failed says so; one that is blank or has no value has no data.
fn reading<Q: Quantity>(is: Condition, value: Option<f64>, range: Range<Q>) -> Reading<Q> {
    match is {
        Condition::Failed => Reading::failed(Failure::Told),
        Condition::Blank => Reading::no_data(),
        Condition::Works => {
            value.map_or_else(Reading::no_data, |value| Reading::measured(value, range))
        }
    }
}

/// What a unit measures for which the simulator has no fault.
fn measured<Q: Quantity>(value: Option<f64>, range: Range<Q>) -> Reading<Q> {
    reading(Condition::Works, value, range)
}

/// Yes or no, where something is known.
pub(crate) fn told(value: Option<f64>) -> Reading<bool> {
    let value = value.filter(|value| value.is_finite());
    value.map_or_else(Reading::no_data, |value| Reading::told(value != 0.0))
}

fn airframe(record: &Record) -> Airframe {
    let share = Range::new(-1.0, 1.0);
    Airframe {
        on_ground: told(record.value(names::ON_GROUND)),
        pitch_trim: share.map_or_else(Reading::no_data, |range| measured(trim(record), range)),
        ..Airframe::default()
    }
}

/// The pitch trim as a share of its way to that side. Without a limit there is none.
fn trim(record: &Record) -> Option<f64> {
    let stands = record.value(names::TRIM)?;
    let limit = if stands < 0.0 {
        names::TRIM_DOWN
    } else {
        names::TRIM_UP
    };
    let limit = record.value(limit)?.abs();
    (limit != 0.0).then_some(stands / limit)
}

/// How a radio to talk with is. Its status is 0 when it works, 1 when there is none, 2 without
/// power, 3 when it has failed, and -1 when it means nothing.
fn com_condition(record: &Record, index: u32) -> Condition {
    let all = record.condition(names::COM_FAILS);
    if all != Condition::Works {
        return all;
    }
    match record.of(names::COM_STATUS, index) {
        None | Some(0.0) => Condition::Works,
        Some(-1.0 | 1.0 | 2.0) => Condition::Blank,
        Some(_) => Condition::Failed,
    }
}

/// How a radio to navigate by is, of which only this is told: whether there is one.
fn nav_condition(record: &Record, index: u32) -> Condition {
    if record.of(names::NAV_FITTED, index) == Some(0.0) {
        Condition::Blank
    } else {
        Condition::Works
    }
}

/// What a radio is tuned to: `names` are of the frequency in use and of the one waiting. There is no
/// frequency of zero. The simulator counts in other units, so a whole number of kilohertz comes
/// with a tiny rest.
fn radio(
    record: &Record,
    names: [Name; 2],
    index: u32,
    is: Condition,
    range: Range<Kilohertz>,
) -> Radio {
    let [active, standby] = names.map(|name| {
        let khz = record.of(name, index).map(f64::round);
        reading(is, khz.filter(|khz| *khz != 0.0), range)
    });
    Radio {
        active,
        standby,
        ..Radio::default()
    }
}
