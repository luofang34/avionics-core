// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Traffic track assessment, protected airspace volumes, altitude filtering, and alert state.
//!
//! Reads no receiver, bus, or clock, knows no display, and needs neither an operating system nor a
//! memory allocator.
#![no_std]
#![cfg_attr(test, allow(clippy::arithmetic_side_effects))]

#[cfg(test)]
extern crate std;

mod assess;
mod protection;
#[cfg(test)]
mod tests;
mod types;

pub use assess::{Call, LOST_S, NEAR_FT, NEAR_NM, TrafficOutcome, TrafficState, judge_one};
pub use protection::Protection;
pub use types::{
    AltitudeMode, Ownship, ReceiverState, Threat, Traffic, TrafficService, TrafficSetup,
    TrafficTrack,
};
