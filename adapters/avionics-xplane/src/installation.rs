// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the deck says of the aircraft it is in.

use avionics_base::readings::{
    Amperes, Bearing, Celsius, Degrees, DegreesPerSecond, Feet, FeetPerMinute, Gravities,
    InchesOfMercury, Kilohertz, Knots, Mach, Percent, Pounds, PoundsPerHour, PoundsPerSquareInch,
    Range, RevolutionsPerMinute, Volts,
};
use avionics_servos::CheckedGains;

/// What each unit can measure. These are figures of the units that the deck has, not of X-Plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ranges {
    /// Pitch.
    pub pitch: Range<Degrees>,
    /// Bank.
    pub bank: Range<Degrees>,
    /// Side force.
    pub side_force: Range<Gravities>,
    /// The load factor: one in level flight.
    pub load_factor: Range<Gravities>,
    /// Rate of turn.
    pub turn: Range<DegreesPerSecond>,
    /// The magnetic heading, and the true track.
    pub bearing: Range<Bearing>,
    /// Airspeed.
    pub airspeed: Range<Knots>,
    /// Mach number, which is reckoned and costs no value of the datagram.
    pub mach: Range<Mach>,
    /// The temperature of the air outside, where a thermometer is fitted.
    pub outside_temperature: Option<Range<Celsius>>,
    /// Pressure altitude.
    pub pressure_altitude: Range<Feet>,
    /// Vertical speed, of the air data unit and of the satellite receiver.
    pub vertical_speed: Range<FeetPerMinute>,
    /// Speed over the ground.
    pub ground_speed: Range<Knots>,
    /// Latitude of the place that the satellite receiver finds.
    pub latitude: Range<Degrees>,
    /// Longitude of that place.
    pub longitude: Range<Degrees>,
    /// Its height above the mean sea level.
    pub height_above_sea: Range<Feet>,
    /// Magnetic variation.
    pub variation: Range<Degrees>,
    /// What a radio to talk with can be tuned to.
    pub com: Range<Kilohertz>,
    /// What a radio to navigate by can be tuned to.
    pub nav: Range<Kilohertz>,
    /// The voltage of a bus or a battery.
    pub volts: Range<Volts>,
    /// The current drawn from a bus, and that of a battery.
    pub load: Range<Amperes>,
}

/// What is measured of each engine. A sensor that is fitted has a range, which is what it can
/// measure and not what a gauge shows: beyond the gauge a value is still a value. Of what is not
/// fitted there is no data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineSensors {
    /// The speed of the crankshaft.
    pub speed: Option<Range<RevolutionsPerMinute>>,
    /// The speed of the fan.
    pub fan_speed: Option<Range<Percent>>,
    /// The speed of the core.
    pub core_speed: Option<Range<Percent>>,
    /// The pressure in the intake.
    pub manifold_pressure: Option<Range<InchesOfMercury>>,
    /// The temperature between the stages of the turbine.
    pub turbine_temperature: Option<Range<Celsius>>,
    /// The pressure of the oil.
    pub oil_pressure: Option<Range<PoundsPerSquareInch>>,
    /// The temperature of the oil.
    pub oil_temperature: Option<Range<Celsius>>,
    /// The pressure of the fuel.
    pub fuel_pressure: Option<Range<PoundsPerSquareInch>>,
    /// The fuel that the engine takes.
    pub fuel_flow: Option<Range<PoundsPerHour>>,
    /// Whether the starter is told of.
    pub starter: bool,
    /// Whether the ignition is told of.
    pub ignition: bool,
    /// Whether there is a detector of fire.
    pub fire: bool,
    /// Cylinders with sensors, twelve at most.
    pub cylinders: usize,
    /// The temperature of the exhaust gas of each cylinder.
    pub exhaust: Option<Range<Celsius>>,
    /// The temperature of the head of each cylinder.
    pub head: Option<Range<Celsius>>,
}

impl EngineSensors {
    /// Nothing is measured.
    pub const NONE: Self = Self {
        speed: None,
        fan_speed: None,
        core_speed: None,
        manifold_pressure: None,
        turbine_temperature: None,
        oil_pressure: None,
        oil_temperature: None,
        fuel_pressure: None,
        fuel_flow: None,
        starter: false,
        ignition: false,
        fire: false,
        cylinders: 0,
        exhaust: None,
        head: None,
    };
}

/// What the unit hears that listens to the engines, the tanks and the batteries.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Powerplant {
    /// Engines, sixteen at most.
    pub engines: usize,
    /// What is measured of each of them.
    pub each: EngineSensors,
    /// Fuel tanks, nine at most.
    pub tanks: usize,
    /// The fuel in each of them.
    pub fuel: Option<Range<Pounds>>,
    /// The temperature of the fuel in each of them.
    pub fuel_temperature: Option<Range<Celsius>>,
    /// Batteries whose voltage and current are measured, eight at most.
    pub batteries: usize,
}

impl Powerplant {
    /// There is no such unit.
    pub const NONE: Self = Self {
        engines: 0,
        each: EngineSensors::NONE,
        tanks: 0,
        fuel: None,
        fuel_temperature: None,
        batteries: 0,
    };
}

/// The buses that feed a unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Supply {
    /// The buses, one to six. One of them is enough.
    pub buses: &'static [u8],
    /// With less than this on each of them the unit does not work.
    pub least: Volts,
}

/// What the servos of an autopilot hang on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ServoSupply {
    /// Buses, as any other unit. How X-Plane's own autopilot fares is all the same to them, and the
    /// aircraft may have none.
    Buses(Supply),
    /// X-Plane's own autopilot: they have power while it has, and fail with its computer. X-Plane counts
    /// its main switch, its buses and its failures in that power, and tells of it since version 12. In an
    /// older one they never have any.
    Autopilot,
}

/// What feeds each unit. X-Plane goes on telling what a unit says that has no power, so the deck
/// has to say what the unit hangs on; one of which it says nothing is taken to have power always.
/// A unit without power is silent, whether it has failed or not, and a radio has no frequencies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Supplies {
    /// The attitude unit, with its magnetometer.
    pub attitude: Option<Supply>,
    /// The air data unit.
    pub air_data: Option<Supply>,
    /// The satellite receiver.
    pub receiver: Option<Supply>,
    /// The unit that hears the engines, the tanks and the batteries.
    pub engine_interface: Option<Supply>,
    /// The radios to talk with.
    pub coms: [Option<Supply>; 2],
    /// The radios to navigate by.
    pub navs: [Option<Supply>; 2],
    /// The transponder.
    pub transponder: Option<Supply>,
    /// The unit that measures distances to stations.
    pub dme: Option<Supply>,
    /// The marker receiver.
    pub markers: Option<Supply>,
    /// The automatic direction finder.
    pub adf: Option<Supply>,
    /// The servos of the autopilot. Without power they are not moved either.
    pub servos: Option<ServoSupply>,
}

impl Supplies {
    /// Nothing is said of any unit.
    pub const UNSAID: Self = Self {
        attitude: None,
        air_data: None,
        receiver: None,
        engine_interface: None,
        coms: [None; 2],
        navs: [None; 2],
        transponder: None,
        dme: None,
        markers: None,
        adf: None,
        servos: None,
    };
}

/// What tunes the unit that measures distances to stations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DmeTuning {
    /// It goes by the radio to navigate by of this number, one or two, and by its switch.
    Radio(u8),
    /// It has a frequency and a switch of its own, which are set in X-Plane.
    Own,
}

/// What is fitted and what it can measure. X-Plane sends zero for what an aircraft does not
/// have, so the deck has to say it.
///
/// All of it has to fit one datagram, in which X-Plane sends 183 values at most. What asks for more
/// is refused with [`LinkError::TooMuch`](crate::LinkError::TooMuch). 71 values are always read. The
/// rest, by what is fitted:
///
/// | Fitted | Values |
/// |---|---|
/// | a radio to navigate by | 5, and 4 for its letters; 2 more for all of these radios together |
/// | a unit for distances | 4, and 4 for its letters; 2 more with a frequency of its own |
/// | a marker receiver | 4 |
/// | an automatic direction finder | 4, and 4 for its letters |
/// | the audio panel | 11 |
/// | a transponder | 5 |
/// | the pitch trim | 1 |
/// | the servos of an autopilot | 7, and 1 for the pitch trim if that is not among what is fitted; 2 more where they hang on X-Plane's own autopilot |
/// | a thermometer outside | 2 |
/// | a sensor of an engine | 1, and 1 for its failure in each of the first two engines |
/// | a sensor of each cylinder | 1 a cylinder, and 1 an engine for its failure as above |
/// | starter, ignition, fire | 1 each an engine |
/// | the temperature of the oil, of the turbine | 1 more each for all engines together |
/// | the tanks | 1 each, and 1 each for the temperature; 1 more for all together |
/// | a battery | 2 |
/// | the unit that hears engines, tanks and batteries, with any of them | 1, for its failure |
///
/// Whole aircraft with two radios to navigate by, a unit for distances that goes by one of them, a
/// marker receiver, a transponder, the trim, a thermometer outside, and two tanks and batteries an
/// engine:
///
/// | Aircraft | Values |
/// |---|---|
/// | a single with four cylinders, every sensor but fan, core and turbine | 147 |
/// | the same with fan, core and turbine | 154 |
/// | a twin with turbines, every sensor but those of pistons | 169 |
/// | a twin with six cylinders an engine, every sensor but fan, core and turbine | 188: refused |
/// | the same without letters | 176 |
///
/// None of these reads the audio panel, and none has servos that a deck moves. With one of the two the
/// first three still fit, and with both the first two.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Installation {
    /// What each unit can measure.
    pub ranges: Ranges,
    /// Radios to talk with, two at most.
    pub coms: usize,
    /// Radios to navigate by, two at most.
    pub navs: usize,
    /// Whether there is a transponder.
    pub transponder: bool,
    /// What tunes the unit that measures distances to stations, if there is one.
    pub dme: Option<DmeTuning>,
    /// Whether there is a marker receiver.
    pub markers: bool,
    /// Whether there is an automatic direction finder.
    pub adf: bool,
    /// Whether the letters of the stations are read, for the radios and the unit for distances.
    /// Without them nobody can tell when X-Plane has done with the station before, and nothing is
    /// told for ten seconds after tuning.
    pub letters: bool,
    /// Whether it is read what the pilot's audio panel does with the radios: how loud they are, which one
    /// is selected for transmitting, which one receives or transmits now, and which one is listened to.
    pub audio: bool,
    /// Buses of the electric system, six at most.
    pub buses: usize,
    /// What feeds the units.
    pub supplies: Supplies,
    /// The engines, the tanks and the batteries.
    pub powerplant: Powerplant,
    /// Whether the airframe tells where the pitch trim stands.
    pub pitch_trim: bool,
    /// The servos of an autopilot for the ailerons, the elevator and its trim, if there are some that a
    /// deck moves, and how strongly they work in this aircraft. Otherwise X-Plane's own autopilot has
    /// them, and nothing is told of them.
    pub servos: Option<CheckedGains>,
    /// Slower than this over the ground the satellite receiver tells no track.
    pub least_speed_for_track: Knots,
}
