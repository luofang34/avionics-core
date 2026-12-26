// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! From what the sensors of the simulator's aircraft measure to the readings of the avionics.
//!
//! [`Sensors::sense`] takes the simulator's readings of one step and gives [`Sensed`]: the last
//! message of each unit, with the instant it measured at and never that of the step. A unit that
//! gives nothing keeps its last message, which grows old. A unit that lacks a part of what it
//! measures has no data for that part. A value that cannot be true has failed.
//!
//! A unit that says that it has failed or has no value has neither a value here. One whose value
//! is stale has said nothing new. That a unit is degraded is not passed on: its value counts as
//! valid.
//!
//! One unit is no sensor and stands here all the same: the transponder, for a deck that has one
//! ([`Sensors::with_transponder`]). [`Sensors::squawk`] hands on what the deck asks of it. It is
//! the deck's own, so that it lies in the aircraft wherever the deck does; one that the aircraft
//! of the simulator has beside it knows nothing of it.
//!
//! The receivers to navigate by are the deck's own too ([`Sensors::with_receivers`]). They hear the
//! simulator's stations at the antenna, each on the frequency that [`Sensors::tune`] set. The
//! simulator tells of no power and no failure of them.
//!
//! A deck adds what belongs to its aircraft: the signals that have names, among them voltages
//! and buttons, and its standby instrument. For that one the simulator gives how the aircraft
//! really moves, and the errors are the deck's to add.
//!
//! ```
//! # use avionics_base::{readings::{Bus, Message, Readings}, step::Event};
//! # use avionics_simulate::Sensors;
//! # fn step(_: Readings<'_>) {}
//! # fn go_on(
//! #     sensors: &mut Sensors,
//! #     simulator: &sim_avionics_bay::Readings<'_>,
//! #     rewind: Option<Event>,
//! #     buses: &[Message<Bus>],
//! # ) {
//! if let Some(event) = rewind {
//!     sensors.hear(&event);
//! }
//! let sensed = sensors.sense(simulator);
//! step(Readings { buses, ..sensed.readings() });
//! # }
//! ```

mod equipment;
mod flight;
mod powerplant;
mod radios;
mod ranges;
mod satellites;
mod sensed;
mod sensors;
mod state;
#[cfg(test)]
mod tests;
mod transponder;
mod variation;

pub use powerplant::{EngineSensors, Powerplant};
pub use radios::{NotSet, Receivers};
pub use ranges::Ranges;
pub use sensed::Sensed;
pub use sensors::{Sensors, instant};
pub use sim_navaids::MarkerSensitivity;
pub use transponder::NoTransponder;
