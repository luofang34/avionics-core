// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The servos of an autopilot: the attitude that it asks for, flown with the ailerons, the elevator
//! and the elevator trim of whatever simulator has the aircraft. A simulator that flies the attitude
//! by itself needs none of this.
//!
//! [`Servos`] works in the signs of the [demand](avionics_afcs::demand::ServoDemand): right and nose
//! up are positive. An adapter turns the signs of its simulator into these and back, and the
//! aircraft gives the [`Gains`] that suit it and its controls. [`Protection`] gives what is added to
//! the controls while the envelope protection pushes against the pilot.
//!
//! Not here yet: a servo of the rudder. What the demand asks of the yaw is left alone.
//!
//! It reads no sensor, file or clock, knows no simulator, and needs neither an operating system nor
//! a memory allocator.
#![no_std]

#[cfg(test)]
extern crate std;

mod effort;
mod gains;
mod law;
mod protection;
#[cfg(test)]
mod tests;
mod turning;

pub use effort::Effort;
pub use gains::{CheckedGains, Gains};
pub use law::{Controls, Servos};
pub use protection::Protection;
pub use turning::Seen;
