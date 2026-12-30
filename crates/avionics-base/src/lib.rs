// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What every part of the avionics builds on: places and courses over the ground, the calendar,
//! the sun, Morse code, time, the step, lists and names of a fixed greatest size, what the units
//! of an aircraft tell and the laws by which they work it out, what the satellites will give at
//! another place and time, how an aircraft lies to a selected course, a radio as the crew tunes
//! it, what is asked of the radios, of the transponder and of a navigation database, and the legs
//! of a flight plan.
//!
//! It reads no sensor, file or clock, knows no display, and needs neither an operating system
//! nor a memory allocator.
#![no_std]
// As with the lints that `clippy.toml` turns off in tests: a sum that overflows there fails.
#![cfg_attr(test, allow(clippy::arithmetic_side_effects))]

#[cfg(test)]
extern crate std;

pub mod calendar;
pub mod cause;
pub mod command;
pub mod course;
#[cfg(test)]
mod demo;
pub mod earth;
pub mod laws;
pub mod legs;
pub mod memory;
pub mod morse;
pub mod navdata;
pub mod outlook;
pub mod readings;
pub mod step;
pub mod sun;
pub mod time;
pub mod transponder;
pub mod tuning;
