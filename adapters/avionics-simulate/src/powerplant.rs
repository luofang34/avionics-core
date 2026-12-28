// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the unit says that hears the engines and the tanks.
//!
//! The simulator reads them where the gauges of the cockpit do. Where its aircraft has no such
//! gauge it puts a figure that looks like one, say the temperature of a cold engine. Of five of them
//! it says that they are none. For the others a deck says what is fitted, and there is no data of
//! anything else.

use std::num::NonZeroU8;

use avionics_base::readings::{
    Celsius, Cylinder, Engine, InchesOfMercury, Message, Percent, Pounds, PoundsPerHour,
    PoundsPerSquareInch, Quantity, Range, Reading, RevolutionsPerMinute, Tank, UnitKind,
};
use avionics_base::time::Time;
use sim_core::{AirframeArticulation, EngineReadout};

const PASCALS_IN_AN_INCH: f64 = 3_386.389;

/// What is measured of each engine. A sensor that is fitted has a range, which is what it can
/// measure and not what a gauge shows. Of what is not fitted there is no data.
///
/// The simulator tells neither the pressure of the fuel nor its temperature, no ignition and no
/// fire, so they are not here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineSensors {
    /// The speed of the crankshaft.
    pub speed: Option<Range<RevolutionsPerMinute>>,
    /// The speed of the fan of a turbofan. The simulator tells that of the core of a turboprop
    /// in the same place, and it is not to be fitted there.
    pub fan_speed: Option<Range<Percent>>,
    /// The speed of the core of a turbofan.
    pub core_speed: Option<Range<Percent>>,
    /// The pressure in the intake.
    pub manifold_pressure: Option<Range<InchesOfMercury>>,
    /// The temperature between the stages of the turbine.
    pub turbine_temperature: Option<Range<Celsius>>,
    /// The pressure of the oil.
    pub oil_pressure: Option<Range<PoundsPerSquareInch>>,
    /// The temperature of the oil.
    pub oil_temperature: Option<Range<Celsius>>,
    /// The fuel that the engine takes.
    pub fuel_flow: Option<Range<PoundsPerHour>>,
    /// Whether the starter is told of. The simulator does so for the first engine alone.
    pub starter: bool,
    /// The one cylinder with sensors. The simulator has one temperature of the exhaust gas and
    /// one of the heads for each engine, and does not say of which cylinder they are.
    pub cylinder: Option<NonZeroU8>,
    /// The temperature of its exhaust gas.
    pub exhaust: Option<Range<Celsius>>,
    /// The temperature of its head.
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
        fuel_flow: None,
        starter: false,
        cylinder: None,
        exhaust: None,
        head: None,
    };
}

/// What the unit hears that listens to the engines and the tanks. The simulator tells nothing of
/// batteries here; an aircraft that measures them has signals with names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Powerplant {
    /// Engines, four at most.
    pub engines: usize,
    /// What is measured of each of them.
    pub each: EngineSensors,
    /// Fuel tanks, five at most, in the order of the simulator's flight model.
    pub tanks: usize,
    /// The fuel in each of them.
    pub fuel: Option<Range<Pounds>>,
}

impl Powerplant {
    /// There is no such unit.
    pub const NONE: Self = Self {
        engines: 0,
        each: EngineSensors::NONE,
        tanks: 0,
        fuel: None,
    };
}

/// What it said last.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Heard {
    pub(crate) engines: Vec<Message<Engine>>,
    pub(crate) cylinders: Vec<Message<Cylinder>>,
    pub(crate) tanks: Vec<Message<Tank>>,
}

/// What the unit says of `now`, which is of the moment `at`.
pub(crate) fn hear(at: Time, now: &AirframeArticulation, fitted: &Powerplant) -> Heard {
    let gauges = &now.gauges;
    let numbers = || (1..=u8::MAX).filter_map(NonZeroU8::new);
    // Past its last engine the simulator repeats the first one.
    let engines = || {
        let there = gauges.engines.iter().take(gauges.engine_count).map(Some);
        let all = there.chain(std::iter::repeat(None));
        numbers().zip(all).take(fitted.engines)
    };
    let each = &fitted.each;
    let density = gauges.fuel_lb_per_gal;
    let tanks = gauges.fuel_tanks_lbs.iter().copied();
    let tanks = tanks.chain(std::iter::repeat(None));
    Heard {
        engines: engines()
            .map(|(number, told)| {
                let said = told.map_or(Engine::of(number), |told| {
                    engine(number, told, each, density)
                });
                let is_first = number == NonZeroU8::MIN;
                let starter = if each.starter && is_first && told.is_some() {
                    Reading::told(now.starter_engaged)
                } else {
                    Reading::no_data()
                };
                message(at, Engine { starter, ..said })
            })
            .collect(),
        cylinders: engines()
            .filter_map(|(number, told)| {
                let cylinder = Cylinder::of(number, each.cylinder?);
                Some(message(
                    at,
                    Cylinder {
                        exhaust: sensor(
                            told.and_then(|told| {
                                there_is(told.sources.egt, celsius(told.egt_deg_f))
                            }),
                            each.exhaust,
                        ),
                        head: sensor(told.map(|told| celsius(told.cht_deg_f)), each.head),
                        ..cylinder
                    },
                ))
            })
            .collect(),
        tanks: (numbers().zip(tanks).take(fitted.tanks))
            .map(|(number, pounds)| {
                let fuel = sensor(pounds, fitted.fuel);
                message(
                    at,
                    Tank {
                        fuel,
                        ..Tank::of(number)
                    },
                )
            })
            .collect(),
    }
}

/// What the unit says of an engine, but for its starter. A gallon of its fuel weighs `density`
/// pounds.
fn engine(number: NonZeroU8, told: &EngineReadout, each: &EngineSensors, density: f64) -> Engine {
    let inches = told.manifold_pressure_pa / PASCALS_IN_AN_INCH;
    let there = &told.sources;
    let oil_celsius = there_is(there.temperature, celsius(told.oil_temp_deg_f));
    let flow = there_is(there.flow, told.fuel_flow_gph * density);
    Engine {
        speed: sensor(there_is(there.rpm, told.rpm), each.speed),
        fan_speed: sensor(Some(told.n1_pct), each.fan_speed),
        core_speed: sensor(Some(told.n2_pct), each.core_speed),
        manifold_pressure: sensor(Some(inches), each.manifold_pressure),
        turbine_temperature: sensor(Some(told.itt_deg_c), each.turbine_temperature),
        oil_pressure: sensor(
            there_is(there.pressure, told.oil_pressure_psi),
            each.oil_pressure,
        ),
        oil_temperature: sensor(oil_celsius, each.oil_temperature),
        fuel_flow: sensor(flow, each.fuel_flow),
        ..Engine::of(number)
    }
}

/// The `figure`, if the simulator has one `there` and not only something in its place.
fn there_is(there: bool, figure: f64) -> Option<f64> {
    there.then_some(figure)
}

/// What a sensor tells, if it is fitted and there is something to tell.
fn sensor<Q: Quantity>(value: Option<f64>, range: Option<Range<Q>>) -> Reading<Q> {
    match (value, range) {
        (Some(value), Some(range)) => Reading::measured(value, range),
        _ => Reading::no_data(),
    }
}

fn celsius(fahrenheit: f64) -> f64 {
    (fahrenheit - 32.0) / 1.8
}

fn message<T>(at: Time, body: T) -> Message<T> {
    Message::measured(at, UnitKind::EngineInterface, 1, body)
}
