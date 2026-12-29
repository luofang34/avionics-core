// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Why the director or the autopilot does not take a key.

use super::situation::{DescentBar, ReceiverBar};

/// Why a key is refused. Whoever has pressed it finds the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The aircraft has no such key or mode.
    NotFitted,
    /// There is no attitude.
    NoAttitude,
    /// There is no airspeed or no altitude.
    NoAirData,
    /// There is no heading.
    NoHeading,
    /// The aircraft does not know where it is.
    NoPosition,
    /// The servos do not work, or the disconnect button is held.
    ServosNotReady,
    /// The servos test themselves.
    TestRuns,
    /// The autopilot does not take the controls from so steep an attitude.
    TooSteep,
    /// The director stays on while the autopilot follows it.
    AutopilotEngaged,
    /// The director is off, and holds nothing that could be changed.
    DirectorOff,
    /// The active mode holds nothing that the key could change.
    NothingToAdjust,
    /// A descent is not flown on the ground.
    OnGround,
    /// The source gives nothing to follow.
    NoGuidance,
    /// The course of a receiver is not flown now.
    Receiver(ReceiverBar),
    /// The course is flown already, and no glide slope or glidepath belongs to it.
    NoPath,
    /// No descent is planned, or its end is passed.
    NoDescent,
    /// The navigator does not lead down the descent now.
    Descent(DescentBar),
    /// The descent is flown along the course of the plan only, which is not flown now.
    DescentNotAlongPlan,
    /// A descent is not flown while the needle follows a receiver.
    DescentWithReceiver,
    /// A descent is not flown while the crew holds a course to a waypoint.
    DescentWithHeldCourse,
    /// The final fix is behind, and what leads down from there is the approach.
    DescentPastFinalFix,
    /// The path of an approach is flown, and no other descent goes on from there.
    DescentOnApproachPath,
}

impl From<ReceiverBar> for Refusal {
    fn from(bar: ReceiverBar) -> Self {
        Self::Receiver(bar)
    }
}
