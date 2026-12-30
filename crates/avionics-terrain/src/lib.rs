// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Terrain, obstacle, and excessive descent rate alerting.
//!
//! Takes plain ownship state, optional user-stored airport coordinates, settings, and a
//! [`NavDb`](avionics_base::navdata::NavDb), and returns alerts, aural call cues, and uncharted
//! ground status. Needs neither an operating system nor a memory allocator.
#![no_std]
#![cfg_attr(test, allow(clippy::arithmetic_side_effects))]

#[cfg(test)]
extern crate std;

mod look;
mod runways;
mod sink;
mod state;
#[cfg(test)]
mod tests;
mod types;

pub use look::{is_wanted, look};
pub use state::{KEPT_S, REPEAT_S, TerrainState};
pub use types::{
    AlertLevel, Call, CautionElevation, HazardAlert, HazardKind, LookAhead, LookOutcome, Ownship,
    Sensitivity, StepOutcome, TerrainSetup,
};
