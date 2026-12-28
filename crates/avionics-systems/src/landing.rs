// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! From where the height is counted that a voice calls on the way down to land.

use avionics_base::earth::LatLon;
use avionics_base::readings::Feet;

/// A place to land at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Landing {
    /// Where it is.
    pub at: LatLon,
    /// How high it lies above mean sea level. None where the database does not say.
    pub elevation: Option<Feet>,
}

impl Landing {
    /// The place above which "Five Hundred" is called: the landing `runway` of the approach that
    /// is loaded, else the airport or stored place that is the `destination`.
    ///
    /// That it is called above the destination is sourced: the display's guide, "Terrain Alerts".
    /// So is that a runway goes before it, though for a larger deck: its guide, "Altitude Voice
    /// Callout". The runway counts wherever the destination is, and also without an elevation:
    /// that is assumed. The caller then has the ground there, and has not the height of an airport
    /// to which the approach does not lead.
    #[must_use]
    pub fn called_above(runway: Option<Self>, destination: Option<Self>) -> Option<Self> {
        runway.or(destination)
    }
}

#[cfg(test)]
mod tests;
