// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The lamps on a unit, for whoever has some to show: a cockpit, a screen or a real panel.
//!
//! The deck says which of them are lit, how bright, in what colour, and since when, and nothing in
//! the avionics depends on them.

use core::time::Duration;

/// The colour of the light that a lamp gives. A lamp behind a coloured lens gives white light, and
/// whoever shows it has the lens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LampColour {
    /// White.
    #[default]
    White,
    /// Blue.
    Blue,
}

/// How the `N` lamps of a unit are lit; `L` names one of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamps<L, const N: usize> {
    lit: [(L, bool); N],
    colours: [LampColour; N],
    brightness: f32,
}

impl<L: Copy + PartialEq, const N: usize> Lamps<L, N> {
    /// The lamps `all` in the order of the unit, of which those are lit that `is_lit` says. They
    /// have the share `brightness` of the most they can give, zero to one, which the deck takes
    /// from the light on the unit or from a knob. A share outside of that counts as the nearer
    /// end, and one that is no number as none. All of them are white.
    #[must_use]
    pub fn new(all: [L; N], is_lit: impl Fn(L) -> bool, brightness: f32) -> Self {
        let brightness = if brightness.is_finite() {
            brightness.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            lit: all.map(|lamp| (lamp, is_lit(lamp))),
            colours: [LampColour::White; N],
            brightness,
        }
    }

    /// The same lamps, each in the `colour` that it has when it is lit: for a unit on which a lamp
    /// tells one thing in white and another in blue.
    #[must_use]
    pub fn coloured(self, colour: impl Fn(L) -> LampColour) -> Self {
        Self {
            colours: self.lit.map(|(lamp, _)| colour(lamp)),
            ..self
        }
    }

    /// The same lamps with every one lit, as a unit has them while it tests them. The deck knows
    /// when that is.
    #[must_use]
    pub fn all_lit(self) -> Self {
        Self {
            lit: self.lit.map(|(lamp, _)| (lamp, true)),
            ..self
        }
    }

    /// The same lamps on a unit without power.
    #[must_use]
    pub const fn dark(self) -> Self {
        Self {
            brightness: 0.0,
            ..self
        }
    }

    /// The share of its full brightness that `lamp` has, zero to one. One that is dark has none,
    /// nor has one that the unit lacks.
    #[must_use]
    pub fn brightness(&self, lamp: L) -> f32 {
        if self.lit.contains(&(lamp, true)) {
            self.brightness
        } else {
            0.0
        }
    }

    /// The colour that `lamp` has when it is lit. One that the unit lacks is white.
    #[must_use]
    pub fn colour(&self, lamp: L) -> LampColour {
        let mut lamps = self.lit.iter().zip(self.colours);
        let found = lamps.find(|((it, _), _)| *it == lamp);
        found.map_or(LampColour::White, |(_, colour)| colour)
    }

    /// Those that give light, in the order of the unit.
    pub fn lit(&self) -> impl Iterator<Item = L> + '_ {
        let has_light = self.brightness > 0.0;
        let lamps = self
            .lit
            .iter()
            .filter(move |(_, is_lit)| *is_lit && has_light);
        lamps.map(|(lamp, _)| *lamp)
    }
}

/// Whether a lamp that has flashed for so long is lit now: it is in the first half of each
/// `period`. Without a period it stays lit.
#[must_use]
pub fn flashes(so_long: Duration, period: Duration) -> bool {
    let period = period.as_micros();
    let into = so_long.as_micros().checked_rem(period);
    into.is_none_or(|into| into < period / 2)
}

#[cfg(test)]
mod tests;
