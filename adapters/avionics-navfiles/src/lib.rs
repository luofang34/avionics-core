// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Finds the packs of navigation data on a computer and opens them as one database.
//!
//! A host asks [`Folders`] where to look, in order of trust, and gives that to [`open_blocking`].
//! It does both once before the flight. The clock is the host's: which cycle is in force depends
//! on the day, and on nothing else that is asked for here.
//!
//! What is missing or damaged is written in the log and left out. There is always a database, for
//! the program carries airports within itself.

mod manifest;
mod open;
mod places;

pub use open::open_blocking;
pub use places::{Folders, cycles_in_force_blocking};
