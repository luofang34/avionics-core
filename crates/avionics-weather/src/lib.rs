// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Data-link weather products, grids, radar loops, reports, advisories, and expiration logic.
//!
//! Reads no receiver, bus, or clock, knows no display, and needs no operating system.
#![no_std]
#![cfg_attr(test, allow(clippy::arithmetic_side_effects))]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod product;
mod report;
#[cfg(test)]
mod tests;
mod weather;

pub use product::WeatherProduct;
pub use report::{
    Advisory, AdvisoryKind, AirmetKind, Forecast, Intensity, Metar, Notam, PilotReport, Reported,
    SkyCover,
};
pub use weather::{Aloft, AloftStation, Observed, RadarLoop, Weather, WeatherGrid, WeatherSlice};
