// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How fast the switch on the yoke runs the pitch trim.

use serde::{Deserialize, Serialize};

use super::{Named, Pair};

/// How fast the trim runs at one airspeed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrimPoint {
    /// The airspeed.
    pub airspeed_kt: f64,
    /// The share of the fastest: more than 0, and 1 at most.
    pub rate: f64,
}

/// How fast the switch on the yoke runs the pitch trim. What the fastest is belongs to the
/// aircraft.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TrimRate {
    /// As fast as it can.
    Full,
    /// By the airspeed, in a straight line from each of these to the next. Below the first and
    /// above the last it stays as it is there.
    ByAirspeed([TrimPoint; 3]),
}

impl TrimRate {
    pub(super) fn values(&self) -> impl Iterator<Item = Named> + use<> {
        let points = match self {
            Self::Full => None,
            Self::ByAirspeed(points) => Some(*points),
        };
        let points = points.into_iter().flatten();
        points.flat_map(|point| {
            [
                ("trim_rate.airspeed_kt", point.airspeed_kt),
                ("trim_rate.rate", point.rate),
            ]
        })
    }

    pub(super) fn contradictions(&self) -> [Pair; 2] {
        let (falls, odd) = match self {
            Self::Full => (false, false),
            Self::ByAirspeed(points) => (
                !points.is_sorted_by(|a, b| a.airspeed_kt < b.airspeed_kt),
                points.iter().any(|at| at.rate <= 0.0 || at.rate > 1.0),
            ),
        };
        [
            (falls, ["trim_rate.airspeed_kt", "the one before"]),
            (odd, ["trim_rate.rate", "a share"]),
        ]
    }
}
