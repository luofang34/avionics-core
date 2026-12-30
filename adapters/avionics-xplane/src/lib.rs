// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the units of an aircraft say that X-Plane 12 flies.
//!
//! X-Plane is spoken to through the UDP interface it always has, with no plugin and no change
//! of its settings. It is asked for its datarefs, and then sends all of them in one datagram a
//! frame: a [`Record`] is one datagram, so everything in it is of the same moment. [`XPlane`]
//! listens on this computer alone, and [`Sensors`] make
//! [`Readings`](avionics_base::readings::Readings) of a record, by what the deck says of its
//! [`Installation`].
//!
//! X-Plane is changed only when a deck asks for it. [`XPlane::tune`] writes the frequencies in
//! use and waiting of the two radios of each kind. [`XPlane::squawk`] writes the code and the mode
//! of the transponder, and runs the one command that has it identify the aircraft.
//! [`XPlane::listen`] writes how loud the pilot hears a radio, and whether one to navigate by is heard.
//! Of these nothing is written by itself, nothing while X-Plane is silent or shows what is past, and
//! nothing is written twice.
//!
//! [`XPlane::fly`] moves the servos of the autopilot, the elevator trim among them, for as long as an
//! autopilot asks for it. They are let go of by themselves as soon as X-Plane does not fly, also while it
//! is silent, and at the end of the program. The other settings of the deck are to come beside them.
//!
//! ```no_run
//! # use std::time::Instant;
//! # use avionics_base::{readings::Readings, step::{Events, Pacer}, time::Time};
//! # use avionics_xplane::{Installation, LinkError, Sensed, Sensors, XPlane};
//! # fn step(_: Time, _: Readings<'_>) {}
//! # fn fly(fitted: Installation) -> Result<(), LinkError> {
//! let mut xplane = XPlane::open(([127, 0, 0, 1], 49_000).into(), fitted)?;
//! let (mut pacer, mut events) = (Pacer::new(0), Events::new());
//! let (mut sensors, mut sensed) = (Sensors::new(fitted), Sensed::default());
//! loop {
//!     let turn = xplane.turn_blocking(Instant::now())?;
//!     let (steps, _clock_set) = turn.go_on(&mut pacer, &mut events);
//!     if let Some(now) = turn.record.and_then(|record| sensors.sense(&record, &pacer)) {
//!         sensed = now;
//!     }
//!     for now in steps {
//!         step(now, sensed.readings());
//!     }
//! }
//! # }
//! ```
//!
//! What X-Plane does not have it sends as zero, without a word. A dataref that an aircraft
//! lacks can therefore not be told from one that reads nothing, and the installation says what
//! is fitted.
//!
//! With the feature `stand-in` there is a stand-in for X-Plane, for the tests of a program.

mod datarefs;
mod dials;
mod error;
mod hearing;
mod installation;
mod link;
mod moments;
mod names;
mod power;
mod record;
mod sensing;
mod servos;
mod squawk;
#[cfg(any(test, feature = "stand-in"))]
mod stand_in;
mod temperature;
#[cfg(test)]
mod tests;
mod tuning;
mod wire;
mod xplane;

pub use dials::Change;
pub use error::{FlyError, LinkError, ListenError, RecordError, SquawkError, TuneError};
pub use installation::{
    DmeTuning, EngineSensors, Installation, Powerplant, Ranges, ServoSupply, Supplies, Supply,
};
pub use link::PATIENCE;
pub use record::Record;
pub use sensing::{Sensed, Sensors};
#[cfg(any(test, feature = "stand-in"))]
pub use stand_in::{StandIn, StandInError};
pub use xplane::{LATE, STANDS_STILL, Simulation, Turn, XPlane};
