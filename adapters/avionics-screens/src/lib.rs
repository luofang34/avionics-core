// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A deck's displays on the screens of the cockpit that the simulator draws.
//!
//! A [`CockpitDisplay`] is one display. It takes the frame that its unit has now, draws it on the
//! device the simulator draws with, and hands the picture over as a texture. Nothing is read back
//! from the graphics card and nobody waits for it, so it also does in a browser, and several
//! displays can change at once.
//!
//! A cockpit that takes its pictures from memory, as other simulators do, has the screens of
//! [`sim_glass_screen`] instead.
//!
//! What a device makes ready is not always there at once: a [`Fitting`] asks for it and has it
//! some frames later.

mod display;
mod fitting;
#[cfg(test)]
mod tests;

pub use display::{CockpitDisplay, DisplayError};
pub use fitting::Fitting;
