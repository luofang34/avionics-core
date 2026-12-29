// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What no unit measures in this form, and the stall warning.

use avionics_base::readings::{Feet, Kind, Knots, Quantity, Reading, State, Told};

/// A change of speed, knots a second.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct KnotsPerSecond(pub f64);

impl Quantity for KnotsPerSecond {
    fn of(value: f64) -> Self {
        Self(value)
    }

    fn value(self) -> f64 {
        self.0
    }
}

/// What is worked out from the air data, by
/// [`Part::AirData`](avionics_base::readings::Part::AirData).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WorkedOut {
    /// The altitude by the setting of the altimeter, as the crew reads it. Without it the same is
    /// lost as without the [air data](super::Inputs::air): the autopilot disconnects by itself.
    pub altitude: Reading<Feet>,
    /// The true airspeed. Nothing is lost without it: the airspeed stands for it.
    pub true_airspeed: Reading<Knots>,
    /// How fast the airspeed changes. Nothing is lost without it: it counts as steady, and an
    /// airspeed is kept less closely.
    pub acceleration: Reading<KnotsPerSecond>,
}

/// How high the aircraft is over the ground: worked out from its place and the heights in a
/// database, by [`Part::Terrain`](avionics_base::readings::Part::Terrain).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AboveGround {
    /// The height. The [message](super::Inputs::above_ground) says what is lost without it.
    pub height: Reading<Feet>,
}

/// What warns of a stall.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stall {
    /// It warns now. While that is not known it does not.
    pub warns: Reading<bool>,
}

impl Told for WorkedOut {
    const KIND: Kind = Kind::AirData;

    fn outdated(self, state: State) -> Self {
        Self {
            altitude: self.altitude.outdated(state),
            true_airspeed: self.true_airspeed.outdated(state),
            acceleration: self.acceleration.outdated(state),
        }
    }
}

impl Told for AboveGround {
    const KIND: Kind = Kind::Position;

    fn outdated(self, state: State) -> Self {
        Self {
            height: self.height.outdated(state),
        }
    }
}

impl Told for Stall {
    const KIND: Kind = Kind::Controls;

    fn outdated(self, state: State) -> Self {
        Self {
            warns: self.warns.outdated(state),
        }
    }
}

#[cfg(test)]
mod tests;
