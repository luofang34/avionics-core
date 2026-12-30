// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the units of an aircraft tell the avionics: values that say whether they can be
//! trusted, and messages that say when they were measured and by what.

mod age;
mod all;
mod altimeter;
mod engine;
mod equipment;
mod message;
mod position;
mod quantity;
mod reading;
mod satellite;
mod signal;
#[cfg(test)]
mod tests;
mod told;
mod utc;

pub use age::{Kind, Limits};
pub use all::Readings;
pub use altimeter::{AltimeterSetting, PressureUnit};
pub use engine::{Battery, Cylinder, Engine, Tank};
pub use equipment::{
    Airframe, Bus, Display, Picture, Radio, Report, Servo, Transponder, TrimSwitch, TrimWay, Yoke,
};
pub use message::{Axis, Message, Part, Source, Told, Unit, UnitKind};
pub use position::{Position, Variation};
pub use quantity::{
    Amperes, Bearing, Celsius, DecibelHertz, Degrees, DegreesPerSecond, Feet, FeetPerMinute,
    FullScales, Gravities, InchesOfMercury, Kilohertz, Knots, Mach, NauticalMiles, Percent, Pounds,
    PoundsPerHour, PoundsPerSquareInch, Quantity, RevolutionsPerMinute, SecondsOfDay, Share, Volts,
};
pub use reading::{Fact, Failure, Range, Reading, State};
pub use satellite::{Reception, Satellite};
pub use signal::{Adf, Deflection, Dme, Heard, Markers, NavSignal};
pub use told::{AirData, Attitude, Heading, Track};
pub use utc::{Day, Utc};
