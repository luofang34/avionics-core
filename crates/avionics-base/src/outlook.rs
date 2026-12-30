// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a satellite receiver will have at another place and another time.
//!
//! A receiver has the ways of the satellites in its almanac, and works out from them before the
//! flight, or on the way, whether it will vouch for its place on arrival. It is a question that a
//! deck asks once, and whoever has the almanac gives an [`Outlook`]. No unit tells it by itself.

use crate::earth::LatLon;
use crate::memory::List;
use crate::readings::{Feet, Satellite};

/// So many satellites there is room for. No receiver has as many over its horizon.
pub const MOST_IN_VIEW: usize = 48;

/// The place and the time that are asked about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Asked {
    /// The place.
    pub at: LatLon,
    /// The time, seconds since the beginning of 1970, UTC.
    pub unix_s: f64,
}

/// How far off a place may be: over the ground, and in its height where the satellites give one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Off {
    /// Over the ground.
    pub across: Feet,
    /// In height.
    pub height: Option<Feet>,
}

/// The place that the satellites will give.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Foreseen {
    /// So far off it will be at most in 95 % of cases.
    pub accuracy: Off,
    /// So far off it will be at most, for which the receiver vouches. None: it will not vouch for
    /// it. Whether this is good enough depends on what is flown.
    pub protection: Option<Off>,
    /// Corrections for the area will be in use.
    pub is_corrected: bool,
}

/// What a receiver in a level aircraft will have there and then.
#[derive(Debug, Clone, PartialEq)]
pub struct Outlook {
    /// What was asked. An answer that comes late may be one to another question.
    pub asked: Asked,
    /// The satellites over the horizon, as the receiver will tell of them.
    pub satellites: List<Satellite, MOST_IN_VIEW>,
    /// The place. None: they are too few for one.
    pub place: Option<Foreseen>,
}
