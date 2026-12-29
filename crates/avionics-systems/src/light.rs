// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How light a unit makes its screen and its lamps, and how light that looks to the crew.
//!
//! Every share is one of the most that the unit can give, in linear light from zero to one.

use libm::log10f;

#[cfg(test)]
mod tests;

/// Light on the panel from which on all of the backlight is asked for, lux (assumed).
const BRIGHT_LUX: f32 = 3_000.0;

/// The least light, by which the crew can still read a screen once their eyes are used to the
/// dark. Makers say that there is such a limit; the number is assumed.
pub const DIMMEST: f32 = 0.05;

/// The share of its light that suits a unit while so much light falls on the panel, `lux`. It is
/// never less than [`DIMMEST`].
#[must_use]
pub fn by_photocell(lux: f32) -> f32 {
    // The eye judges light by its ratio.
    (log10f(lux.max(1.0)) / log10f(BRIGHT_LUX)).clamp(DIMMEST, 1.0)
}

/// How light a screen that gives off the share `light` looks to an eye that is used to a cockpit
/// with so much light, `cockpit_lux`. Where nobody tells of that it looks as light as it is.
///
/// A picture of the screen is to be as light as this where it is looked at by an eye that is used
/// to another light: in a drawn cockpit, whose dark is only drawn, and on a tablet. A real panel
/// takes the share itself. What [`by_photocell`] asks for looks the same at every hour. More than
/// that dazzles, which no picture can show.
#[must_use]
pub fn seen(light: f32, cockpit_lux: Option<f32>) -> f32 {
    cockpit_lux.map_or(light, |lux| (light / by_photocell(lux)).min(1.0))
}
