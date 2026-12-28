// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! From X-Plane's datarefs to what the units of the aircraft say.
//!
//! X-Plane tells some values as an instrument shows them, with the faults of what they are
//! measured by, and some as they are in its world. The first are taken where there are any:
//!
//! | Value | Stands for | As shown |
//! |---|---|---|
//! | pitch, bank, heading | attitude unit 1 | yes |
//! | rate of turn | its gyroscopes, by [`Lie::turn`] | no |
//! | side force, load factor | its accelerometers | no |
//! | airspeed | air data unit 1, a blocked or iced pitot probe in it | yes |
//! | pressure altitude | air data unit 1, by the standby altimeter | yes |
//! | Mach number | air data unit 1, by the two above | no |
//! | outside temperature | the thermometer of air data unit 1 | yes |
//! | vertical speed | air data unit 1, by [`Climb`] on that altitude and on what the accelerometers of attitude unit 1 feel | no |
//! | track, speed over the ground | satellite receiver 1 | no |
//! | place, height and vertical speed over the sea | satellite receiver 1 | no |
//! | universal time, without the date | satellite receiver 1 | no |
//! | magnetic variation | the model of the field, no unit | no |
//! | frequencies | the radio itself | yes |
//! | stations, their bearing, course, letters and distance | the receivers | in part |
//! | code, mode, answers and identification | the transponder itself | yes |
//! | volts and load | the bus | yes |
//! | on the ground | the switches on the wheels | yes |
//! | pitch trim | its own sensor | yes |
//! | engines, tanks, batteries | engine interface 1 | yes |
//!
//! X-Plane's failure of a unit makes its values fail here. The attitude unit fails with either
//! of two: the one that X-Plane's list calls the AHRS, and that of the pilot's horizon with a
//! needle. Both make the pitch and the bank for glass displays stand still, which looks sound.
//! The heading fails with both as well. Whether it stands still too was not measured; it is
//! taken to, since it comes from the same unit.
//!
//! X-Plane tells no place that its receiver has found, only where the aircraft is. It is assumed
//! that the receiver measures that without error. How sure the receiver is of it, and whether it
//! has checked its satellites, X-Plane does not tell, and so neither does the receiver here.
//! X-Plane sends latitude and longitude with 32 bits: the place moves in steps of about a metre,
//! and of up to two near 180 degrees of longitude.
//!
//! When the engine interface fails as a whole, all that it hears has failed.
//!
//! In which unit X-Plane tells the temperatures of the engines stands in the module `temperature`
//! alone, with what of it was measured in a flight. The sign of the current of a battery was
//! measured there too: it is below zero while the battery is drawn from.
//!
//! It is not known yet whether X-Plane's outside temperature is that of the still air, for which
//! [`AirData`] has it, or that at a probe which the flight warms. X-Plane has another one for the
//! leading edge of the wing, which speaks for the still air. If it is that at the probe, it is too
//! warm by 2 degrees at Mach 0.2 and by 28 at Mach 0.8 high up, and a true airspeed reckoned from
//! it is too fast by half a knot in 132 and by 28 in 459.
//!
//! Two gaps are known. The pilot's altimeter follows a new setting with a lag, so its pressure
//! altitude would jump with every setting; the standby altimeter does not, but a static port that
//! is blocked on the pilot's side alone is not seen by it. And X-Plane goes on telling what a unit
//! says that has no power, so it is silent here only where the installation says what feeds it
//! ([`Supplies`](crate::Supplies)). How long it takes to align after that is not modelled: it tells
//! its attitude at once. X-Plane has a switch for its own receiver, `gps_power`, which is not read:
//! an aircraft that has no such receiver may well have it off, and a deck with a receiver of its
//! own would then lose its place. That was not measured.

mod air;
mod attitude;
#[cfg(test)]
pub(crate) use attitude::upward_m_s2;
mod powerplant;
mod receivers;
mod transponder;
mod utc;

use avionics_base::earth::{wrap_180, wrap_360};
use avionics_base::laws::{Climb, static_pressure};
use avionics_base::readings::{
    AirData, Airframe, Attitude, Bus, Dme, Failure, Feet, Heading, Kilohertz, Markers, Message,
    NavSignal, Part, Position, Quantity, Radio, Range, Reading, Readings, Track, Transponder, Unit,
    UnitKind, Utc, Variation,
};
use avionics_base::step::Pacer;
use avionics_base::time::Time;

use crate::datarefs::{self, BUSES, RADIOS};
use crate::installation::{Installation, Supply};
use crate::moments::{Moments, Went};
use crate::record::Record;

use air::{mach, pressure_altitude_ft};
use receivers::Receivers;

const KT_PER_M_S: f64 = 3_600.0 / 1_852.0;
const FT_PER_M: f64 = 1.0 / 0.304_8;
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
    utc: Option<Message<Utc>>,
    variation: Option<Message<Variation>>,
    airframe: Option<Message<Airframe>>,
    radios: Vec<Message<Radio>>,
    signals: Vec<Message<NavSignal>>,
    dme: Option<Message<Dme>>,
    markers: Option<Message<Markers>>,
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
            utc: self.utc.as_slice(),
            airframe: self.airframe,
            radios: &self.radios,
            signals: &self.signals,
            dmes: self.dme.as_slice(),
            markers: self.markers.as_slice(),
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
    climb: Climb,
    receivers: Receivers,
    moments: Moments,
}

impl Sensors {
    /// The units of `installation`, which have measured nothing yet.
    #[must_use]
    pub fn new(installation: Installation) -> Self {
        Self {
            installation,
            climb: Climb::default(),
            receivers: Receivers::new(installation.letters),
            moments: Moments::default(),
        }
    }

    /// What the units say in `record`, at the instant that its clock has for `pacer`, which
    /// [went on](crate::Turn::go_on) to it. In another flight they begin anew. None when the
    /// record tells no time, or one before the start.
    pub fn sense(&mut self, record: &Record, pacer: &Pacer) -> Option<Sensed> {
        let clock = record.clock()?;
        let at = pacer.time_of(clock)?;
        if self.moments.hear(record, clock) == Went::Anew {
            self.climb = Climb::default();
            self.receivers = Receivers::new(self.installation.letters);
        }
        Some(self.sense_at(record, at))
    }

    /// What the units say of the moment `at` that `record` tells of.
    pub(crate) fn sense_at(&mut self, record: &Record, at: Time) -> Sensed {
        let (ranges, supplies) = (&self.installation.ranges, self.installation.supplies);
        let lies = has_power(record, supplies.attitude);
        let flies = has_power(record, supplies.air_data);
        let receives = has_power(record, supplies.receiver);
        let attitude = attitude::attitude(record, ranges);
        let heading = attitude::heading(record, ranges);
        let air = if flies {
            let upward_m_s2 = attitude::upward_m_s2(record).filter(|_| lies);
            Some(self.air(record, at, upward_m_s2))
        } else {
            // It begins anew when its power comes back.
            self.climb = Climb::default();
            None
        };
        let track = self.track(record);
        let position = self.position(record);
        let on_ground = record.number(datarefs::ON_GROUND).map(|on| on != 0.0);
        let trim = record.value(datarefs::PITCH_TRIM);
        let airframe = Airframe {
            on_ground: on_ground.map_or_else(Reading::no_data, Reading::told),
            pitch_trim: Range::new(-1.0, 1.0)
                .map_or_else(Reading::no_data, |range| reading(false, trim, range)),
            ..Airframe::default()
        };
        let one = |kind| (at, kind, 1);
        let radios = self.radios(record, at);
        let signals = self.signals(record, at, &radios);
        let dme = self.installation.dme.map(|tuning| {
            let is_fed = has_power(record, supplies.dme);
            let range = self.installation.ranges.nav;
            let dme = (self.receivers).distance(record, at, (tuning, is_fed), range);
            message(one(UnitKind::Dme), dme)
        });
        let markers = self.installation.markers.then(|| {
            let markers = receivers::markers(record, has_power(record, supplies.markers));
            message(one(UnitKind::MarkerReceiver), markers)
        });
        let Installation {
            powerplant, ranges, ..
        } = &self.installation;
        Sensed {
            attitude: lies.then(|| message(one(UnitKind::Attitude), attitude)),
            heading: lies.then(|| message(one(UnitKind::Attitude), heading)),
            air: air.map(|air| message(one(UnitKind::AirData), air)),
            track: receives.then(|| message(one(RECEIVER.kind), track)),
            position: receives.then(|| message(one(RECEIVER.kind), position)),
            utc: receives.then(|| message(one(RECEIVER.kind), utc::utc(record))),
            variation: receives.then(|| self.variation(record, at)),
            airframe: Some(message(one(UnitKind::Airframe), airframe)),
            radios,
            signals,
            dme,
            markers,
            transponder: self.installation.transponder.then(|| {
                let is_fed = has_power(record, supplies.transponder);
                let says = transponder::transponder(record, is_fed);
                message(one(UnitKind::Transponder), says)
            }),
            buses: self.buses(record, at),
            powerplant: if has_power(record, supplies.engine_interface) {
                powerplant::hear(record, at, powerplant, ranges)
            } else {
                powerplant::Heard::default()
            },
        }
    }

    fn air(&mut self, record: &Record, at: Time, upward_m_s2: Option<f64>) -> AirData {
        let ranges = &self.installation.ranges;
        let unit = record.has_failed(datarefs::AIR_DATA_FAILS);
        let failed = |path| unit || record.has_failed(path);
        // Wind from behind is no airspeed and no fault, as in the law of airspeed indicators.
        let airspeed = record.value(datarefs::AIRSPEED);
        let airspeed = airspeed.map(|knots| if knots < 0.0 { 0.0 } else { knots });
        let altitude_ft = pressure_altitude_ft(record);
        let static_pa = altitude_ft.and_then(|feet| static_pressure(Feet(feet)));
        self.climb
            .measure(at, static_pa.filter(|_| !unit), upward_m_s2);
        let climb = match altitude_ft {
            Some(feet) if !feet.is_finite() => Some(feet),
            _ => self.climb.vertical_speed().map(Quantity::value),
        };
        AirData {
            airspeed: reading(failed(datarefs::AIRSPEED_FAILS), airspeed, ranges.airspeed),
            pressure_altitude: reading(
                failed(datarefs::ALTITUDE_FAILS),
                altitude_ft,
                ranges.pressure_altitude,
            ),
            vertical_speed: reading(failed(datarefs::CLIMB_FAILS), climb, ranges.vertical_speed),
            mach: mach(
                failed(datarefs::AIRSPEED_FAILS) || failed(datarefs::ALTITUDE_FAILS),
                airspeed.zip(altitude_ft),
                ranges.mach,
            ),
            outside_temperature: ranges.outside_temperature.map_or_else(
                Reading::no_data,
                |range| {
                    let celsius = record.value(datarefs::OUTSIDE_TEMPERATURE);
                    reading(failed(datarefs::THERMOMETER_FAILS), celsius, range)
                },
            ),
        }
    }

    fn track(&self, record: &Record) -> Track {
        let ranges = &self.installation.ranges;
        let failed = record.has_failed(datarefs::RECEIVER_FAILS);
        let speed = record.value(datarefs::GROUND_SPEED);
        let speed = speed.map(|metres| metres * KT_PER_M_S);
        let least = self.installation.least_speed_for_track.0;
        let moves = speed.is_some_and(|knots| knots >= least);
        let track = record.value(datarefs::TRACK).map(wrap_360);
        Track {
            true_track: reading(failed, track.filter(|_| moves), ranges.bearing),
            ground_speed: reading(failed, speed, ranges.ground_speed),
        }
    }

    fn position(&self, record: &Record) -> Position {
        let ranges = &self.installation.ranges;
        let failed = record.has_failed(datarefs::RECEIVER_FAILS);
        let height = record.value(datarefs::HEIGHT);
        let climb = record.value(datarefs::CLIMB);
        Position {
            latitude: reading(failed, record.value(datarefs::LATITUDE), ranges.latitude),
            longitude: reading(failed, record.value(datarefs::LONGITUDE), ranges.longitude),
            height_above_sea: reading(
                failed,
                height.map(|metres| metres * FT_PER_M),
                ranges.height_above_sea,
            ),
            vertical_speed: reading(
                failed,
                climb.map(|metres| metres * FT_PER_M * 60.0),
                ranges.vertical_speed,
            ),
            ..Position::default()
        }
    }

    /// The model of the field knows it where the receiver knows the place.
    fn variation(&self, record: &Record, at: Time) -> Message<Variation> {
        let failed = record.has_failed(datarefs::RECEIVER_FAILS);
        let east = record
            .value(datarefs::TRUE_HEADING)
            .zip(record.value(datarefs::MAGNETIC_HEADING))
            .map(|(truly, magnetic)| wrap_180(truly - magnetic));
        let east = reading(failed, east, self.installation.ranges.variation);
        Message::worked_out(Part::FieldModel, RECEIVER, at, [], Variation { east })
    }

    fn radios(&self, record: &Record, at: Time) -> Vec<Message<Radio>> {
        use datarefs::Radio::{Com, Nav};
        let Installation {
            coms,
            navs,
            supplies,
            ..
        } = self.installation;
        let ranges = &self.installation.ranges;
        let tell = |radio, kind, supplies: [Option<Supply>; RADIOS], range| {
            move |(index, number): (usize, u8)| {
                let fed = has_power(record, supplies.get(index).copied().flatten());
                let unit = (at, kind, number);
                message(unit, radio_of(record, radio, index, fed, range))
            }
        };
        let coms = numbered(coms, RADIOS).map(tell(Com, UnitKind::Com, supplies.coms, ranges.com));
        let navs = numbered(navs, RADIOS).map(tell(Nav, UnitKind::Nav, supplies.navs, ranges.nav));
        coms.chain(navs).collect()
    }

    /// What the radios to navigate by hear, each on the frequency that it says in `radios`.
    fn signals(
        &mut self,
        record: &Record,
        at: Time,
        radios: &[Message<Radio>],
    ) -> Vec<Message<NavSignal>> {
        let Installation { navs, supplies, .. } = self.installation;
        let ranges = &self.installation.ranges;
        let receivers = &mut self.receivers;
        let hear = |(index, number): (usize, u8)| {
            let unit = Unit {
                kind: UnitKind::Nav,
                number,
            };
            let radio = radios.iter().find(|radio| radio.from().unit() == unit);
            let khz = radio.map_or(Reading::no_data(), |radio| radio.read_at(at).active);
            let is_fed = has_power(record, supplies.navs.get(index).copied().flatten());
            let standing = standing(record, datarefs::Radio::Nav, index, is_fed);
            let signal = receivers.signal(record, at, (index, standing, khz), ranges);
            message((at, unit.kind, number), signal)
        };
        numbered(navs, RADIOS).map(hear).collect()
    }

    fn buses(&self, record: &Record, at: Time) -> Vec<Message<Bus>> {
        let ranges = &self.installation.ranges;
        let tell = |(index, number)| {
            let value = |part: datarefs::Bus| record.value(&part.of(index));
            let bus = Bus {
                volts: reading(false, value(datarefs::Bus::Volts), ranges.volts),
                load: reading(false, value(datarefs::Bus::Load), ranges.load),
            };
            message((at, UnitKind::Bus, number), bus)
        };
        numbered(self.installation.buses, BUSES).map(tell).collect()
    }
}

/// The places and the numbers of `fitted` units of a kind, of which X-Plane has `most`.
fn numbered(fitted: usize, most: usize) -> impl Iterator<Item = (usize, u8)> {
    (0..fitted.min(most)).zip(1..)
}

/// Whether something that feeds a unit is alive. A bus of which X-Plane tells no voltage is not.
fn has_power(record: &Record, supply: Option<Supply>) -> bool {
    let volts = |bus: &u8| {
        let index = usize::from(*bus).checked_sub(1)?;
        record.number(&datarefs::Bus::Volts.of(index))
    };
    supply.is_none_or(|Supply { buses, least }| {
        let mut volts = buses.iter().filter_map(volts);
        volts.any(|volts| volts >= least.0)
    })
}

fn message<T>((at, kind, number): (Time, UnitKind, u8), body: T) -> Message<T> {
    Message::measured(at, kind, number, body)
}

/// A unit that has failed says so; one that has no value has no data.
fn reading<Q: Quantity>(failed: bool, value: Option<f64>, range: Range<Q>) -> Reading<Q> {
    if failed {
        return Reading::failed(Failure::Told);
    }
    value.map_or_else(Reading::no_data, |value| Reading::measured(value, range))
}

/// How a radio stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// It is switched off or has no power.
    Off,
    Failed,
    Works,
}

/// How radio `index` of a kind stands. A switch that is on is no power, and without power nobody
/// can say that it has failed.
fn standing(record: &Record, radio: datarefs::Radio, index: usize, is_fed: bool) -> Standing {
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
fn radio_of(
    record: &Record,
    radio: datarefs::Radio,
    index: usize,
    is_fed: bool,
    range: Range<Kilohertz>,
) -> Radio {
    use datarefs::Part::{Active, Standby};
    let standing = standing(record, radio, index, is_fed);
    let tuned = |part| {
        let value = record.value(&radio.of(part, index));
        let value = value.filter(|value| *value != 0.0 && standing != Standing::Off);
        reading(
            standing == Standing::Failed,
            value.map(|value| value * radio.khz()),
            range,
        )
    };
    Radio {
        active: tuned(Active),
        standby: tuned(Standby),
        ..Radio::default()
    }
}
