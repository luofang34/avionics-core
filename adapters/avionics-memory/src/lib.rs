// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a unit remembers without power, on the disk of whoever hosts it.
//!
//! A [`MemoryFile`] holds one value, a struct with a field for each entry, as JSON:
//!
//! - **Written whole.** A memory takes the place of the one before in one step, so a program that is
//!   stopped at any moment leaves one or the other. It does not wait until the disk has it for good:
//!   a computer that loses its own power may leave a damaged file.
//! - **A damaged file is put aside** as `<name>.unusable.json`, for whoever wants to look into it. As
//!   long as that fails nothing is written in its place.
//! - **An entry that cannot be read is lost alone,** and is named in [`Remembered::lost`]. So are the
//!   fields of an entry, as `entry.field`, if serde can read the entry without them.
//! - **Written now and then** while it changes: [`MemoryFile::step_blocking`] is called for every
//!   frame, with the time.
//!
//! Nothing is logged here. What goes wrong is a [`MemoryError`] for the caller.

mod error;
mod file;
mod salvage;
#[cfg(test)]
mod tests;

pub use error::MemoryError;
pub use file::{MemoryFile, Remembered, WRITTEN_EVERY};
