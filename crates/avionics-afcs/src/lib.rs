// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The autopilot with its flight director, the envelope protection and the yaw damper: what a
//! deck and it say to each other.
//!
//! **Nothing here flies yet.** These are the types alone. The part that goes on with every
//! [`Tick`](avionics_base::step::Tick) is not in this crate yet, nor are the bank and the turn
//! that follow a plan. When they come, no type here changes its meaning.
//!
//! A deck chooses among the units, works out what no unit measures, and puts all of it into
//! [`inputs::Inputs`]. It passes the [keys](keys::Key) on and tells of [events](keys::Event), does
//! what an [`Answer`](answer::Answer) asks for, gives the
//! [demand](demand::ServoDemand) to its servos and draws what is [`Shown`](shown::Shown). What
//! differs from aircraft to aircraft stands in one
//! [`Installation`](installation::Installation). Words, colours, sounds and the strength of the
//! servos are of each deck.
//!
//! A number whose name ends in its unit is finite: what is not known is `None`. Nothing is kept
//! without power.
//!
//! It reads no sensor, file or clock, knows no display, and needs neither an operating system
//! nor a memory allocator.
#![no_std]
// As with the lints that `clippy.toml` turns off in tests: a sum that overflows there fails.
#![cfg_attr(test, allow(clippy::arithmetic_side_effects))]

#[cfg(test)]
extern crate std;

pub mod answer;
pub mod demand;
pub mod inputs;
pub mod installation;
pub mod keys;
pub mod modes;
pub mod shown;
