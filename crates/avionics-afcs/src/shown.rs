// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a deck draws of the autopilot, without words and colours. It can be sent to another
//! display, and it is all that another display needs.

use core::time::Duration;

use avionics_base::legs::Side;
use avionics_base::readings::Axis;
use serde::{Deserialize, Serialize};

use crate::demand::EnvelopePush;

mod director;

pub use director::{Armed, Director, Flashing, Lost, Reference, SetBack};

/// The autopilot as it is after the last step, key or event.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Shown {
    /// The director, while it is on.
    pub director: Option<Director>,
    /// There is an attitude to work with. Without one there is neither a director nor an
    /// autopilot.
    pub has_attitude: bool,
    /// The autopilot is engaged. It stays so while the crew steers by hand.
    pub is_engaged: bool,
    /// The crew holds the button to steer by hand.
    pub is_steered_by_hand: bool,
    /// The autopilot has been disconnected, and the crew is told.
    pub disconnected: Option<Disconnected>,
    /// The yaw damper works.
    pub is_yaw_damped: bool,
    /// The yaw damper has gone off, and the crew is told.
    pub yaw_undamped: Option<Disconnected>,
    /// The servos.
    pub servos: ServosShown,
    /// What the airspeed does to the modes.
    pub speed: SpeedShown,
    /// The envelope protection.
    pub protection: Protection,
    /// The descent that is armed cannot begin before the crew selects a lower altitude, and it
    /// is about to.
    pub waits_for_lower_altitude: bool,
}

/// How the crew is told that something has let go of the controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Disconnected {
    /// It has done so by itself, and not because the crew wanted it.
    pub by_itself: bool,
    /// How long ago.
    pub since: Duration,
    /// Its sign flashes.
    pub flashes: bool,
    /// Its tone sounds. It can end before the sign does, by itself or by
    /// [the key for that](crate::keys::Key::Silence).
    pub sounds: bool,
}

/// What the servos and the unit of the autopilot are able to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ServosShown {
    /// Those that the autopilot needs are ready.
    pub are_ready: bool,
    /// Their test after they were given power.
    pub test: ServoTest,
    /// Which of them have failed, but for that of the pitch trim.
    pub failed: FailedServos,
    /// The unit of the autopilot has failed.
    pub has_system_failed: bool,
    /// The pitch trim.
    pub trim: TrimShown,
    /// The side to which the roll servo has to hold the ailerons for a long time.
    pub roll_effort: Option<Side>,
    /// The way in which the pitch servo has to hold the elevator for a long time.
    pub pitch_effort: Option<Nose>,
}

impl ServosShown {
    /// Whether the servo that moves `axis` has failed.
    #[must_use]
    pub const fn has_failed(&self, axis: Axis) -> bool {
        match axis {
            Axis::Roll => self.failed.roll,
            Axis::Pitch => self.failed.pitch,
            Axis::Yaw => self.failed.yaw,
            Axis::PitchTrim => matches!(self.trim, TrimShown::Failed),
        }
    }
}

/// The servos that have failed. One that says so itself has, and one that has fallen silent. One
/// that is not ready yet has not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct FailedServos {
    /// That of the ailerons.
    pub roll: bool,
    /// That of the elevator.
    pub pitch: bool,
    /// That of the rudder. It has not failed where none is fitted.
    pub yaw: bool,
}

/// How the test of the servos stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ServoTest {
    /// It has not begun: they have no power.
    #[default]
    NotBegun,
    /// It runs.
    Runs,
    /// They have passed it.
    Passed,
    /// They have failed it. Only new power begins another one.
    Failed,
}

/// Whether the pitch trim runs when it is asked to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TrimShown {
    /// It does.
    #[default]
    Works,
    /// One half of its switch was held alone for too long. It does not run by the switch until
    /// both halves are free again.
    SwitchStuck,
    /// Its servo has failed.
    Failed,
}

/// A way for the nose to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Nose {
    /// Up.
    Up,
    /// Down.
    Down,
}

/// How the airspeed stands to the limits of the autopilot and the director.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct SpeedShown {
    /// The slowest airspeed is reached soon, as the airspeed changes now.
    pub nears_slowest: bool,
    /// The limit that is reached or passed.
    pub beyond: Option<SpeedLimit>,
    /// The pitch is taken from the vertical mode to bring the airspeed back.
    pub acts: bool,
}

/// A limit of the airspeed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpeedLimit {
    /// The slowest. The nose goes down to come back from it.
    Slowest,
    /// The fastest. The nose goes up to come back from it.
    Fastest,
}

/// The envelope protection.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Protection {
    /// The crew has left it on.
    pub is_on: bool,
    /// It would push now, were the aircraft beyond a limit. A deck that marks the limits on a
    /// scale marks them while this holds.
    pub watches: bool,
    /// What it pushes against now.
    pub push: EnvelopePush,
}

#[cfg(test)]
mod tests;
