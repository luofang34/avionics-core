// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Where the aircraft is.

use super::{Degrees, Feet, FeetPerMinute, Kind, Reading, State, Told};
use crate::earth::LatLon;

/// Where the aircraft is, as a satellite receiver finds it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Position {
    /// Latitude, north above zero.
    pub latitude: Reading<Degrees>,
    /// Longitude, east above zero.
    pub longitude: Reading<Degrees>,
    /// Height above the mean sea level, and not above the ellipsoid.
    pub height_above_sea: Reading<Feet>,
    /// Vertical speed, up.
    pub vertical_speed: Reading<FeetPerMinute>,
    /// How far off the place may be over the ground, as the receiver reckons: at most so far in 95 %
    /// of cases. Another measure of a receiver does not belong here.
    pub accuracy: Reading<Feet>,
    /// How far off the height may be, in the same measure as [`accuracy`](Self::accuracy). There is
    /// no data without a height.
    pub height_accuracy: Reading<Feet>,
    /// Corrections for the area are in use.
    pub is_corrected: Reading<bool>,
    /// The receiver has checked its satellites against each other and vouches for the place.
    pub is_vouched_for: Reading<bool>,
}

impl Position {
    /// The place, when both of its numbers are valid.
    #[must_use]
    pub fn place(&self) -> Option<LatLon> {
        let (Degrees(lat_deg), Degrees(lon_deg)) =
            (self.latitude.valid()?, self.longitude.valid()?);
        Some(LatLon { lat_deg, lon_deg })
    }
}

impl Told for Position {
    const KIND: Kind = Kind::Position;

    fn outdated(self, state: State) -> Self {
        Self {
            latitude: self.latitude.outdated(state),
            longitude: self.longitude.outdated(state),
            height_above_sea: self.height_above_sea.outdated(state),
            vertical_speed: self.vertical_speed.outdated(state),
            accuracy: self.accuracy.outdated(state),
            height_accuracy: self.height_accuracy.outdated(state),
            is_corrected: self.is_corrected.outdated(state),
            is_vouched_for: self.is_vouched_for.outdated(state),
        }
    }
}

/// How the magnetic field lies where the aircraft is. No receiver measures it: it comes from a
/// model of the field ([`Part::FieldModel`](super::Part::FieldModel)) and rests on the unit
/// that gave the place.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Variation {
    /// How far magnetic north lies to the east of true north.
    pub east: Reading<Degrees>,
}

impl Told for Variation {
    const KIND: Kind = Kind::Position;

    fn outdated(self, state: State) -> Self {
        Self {
            east: self.east.outdated(state),
        }
    }
}
