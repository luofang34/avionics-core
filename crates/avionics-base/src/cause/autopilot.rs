// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What an autopilot has to tell the crew.

use serde::{Deserialize, Serialize};

/// What the crew has to know of the autopilot. One about a servo names that servo as the unit it
/// is about, all others are about the whole deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AutopilotCause {
    /// The crew has disconnected the autopilot, a moment ago.
    DisconnectedByHand,
    /// The autopilot has disconnected itself, and nobody has answered that yet.
    DisconnectedByItself,
    /// The crew has turned the yaw damper off, a moment ago.
    YawDamperOffByHand,
    /// The yaw damper has gone off by itself, and nobody has answered that yet.
    YawDamperOffByItself,
    /// A lateral mode has lost what it followed.
    LateralModeLost,
    /// A vertical mode has lost what it followed.
    VerticalModeLost,
    /// The airspeed soon falls to the slowest that the autopilot flies at.
    NearsSlowest,
    /// The airspeed has fallen to the slowest that the autopilot flies at.
    TooSlow,
    /// The airspeed has risen to the fastest that the director flies at.
    TooFast,
    /// The autopilot has engaged itself to level the aircraft: the crew flew too long beyond the
    /// limits.
    LevelsByItself,
    /// The roll servo has to hold the right wing down.
    EffortRight,
    /// The roll servo has to hold the left wing down.
    EffortLeft,
    /// The pitch servo has to hold the nose up.
    EffortUp,
    /// The pitch servo has to hold the nose down.
    EffortDown,
    /// A servo does not work.
    ServoFailed,
    /// One half of the trim switch was held alone for too long, and the switch does nothing until
    /// both are free again.
    TrimSwitchStuck,
    /// The autopilot does not work, nor does the trim that it runs.
    SystemFailed,
    /// The servos test themselves.
    TestRuns,
    /// The servos have failed their test.
    TestFailed,
    /// The descent of the plan cannot begin before the crew selects a lower altitude.
    WaitsForLowerAltitude,
}

impl AutopilotCause {
    /// Every one.
    pub const ALL: [Self; 20] = [
        Self::DisconnectedByHand,
        Self::DisconnectedByItself,
        Self::YawDamperOffByHand,
        Self::YawDamperOffByItself,
        Self::LateralModeLost,
        Self::VerticalModeLost,
        Self::NearsSlowest,
        Self::TooSlow,
        Self::TooFast,
        Self::LevelsByItself,
        Self::EffortRight,
        Self::EffortLeft,
        Self::EffortUp,
        Self::EffortDown,
        Self::ServoFailed,
        Self::TrimSwitchStuck,
        Self::SystemFailed,
        Self::TestRuns,
        Self::TestFailed,
        Self::WaitsForLowerAltitude,
    ];
}
