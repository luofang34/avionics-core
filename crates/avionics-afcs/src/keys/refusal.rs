// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Why a key does nothing.

use crate::inputs::{DescentBar, ReceiverBar};

/// Why a key is refused. The autopilot is as it was, and the words are the deck's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// This aircraft has no such key or mode.
    NotFitted,
    /// The autopilot has failed or has no power.
    NoAutopilot,
    /// The attitude is not known.
    NoAttitude,
    /// The airspeed or the altitude is not known.
    NoAirData,
    /// The heading is not known.
    NoHeading,
    /// The place of the aircraft is not known, and with it its track.
    NoPosition,
    /// A servo that it needs is not ready, or the disconnect button is held.
    ServosNotReady,
    /// The servos test themselves.
    TestRuns,
    /// The servos have failed their test.
    TestFailed,
    /// The autopilot does not take the controls from an attitude as steep as this.
    TooSteep,
    /// The director stays on while the autopilot follows it.
    AutopilotEngaged,
    /// The director is off, and keeps nothing that could be changed.
    DirectorOff,
    /// The active mode keeps nothing that the key could change.
    NothingToAdjust,
    /// The key is for the air only.
    OnGround,
    /// The selected source gives nothing to follow, or not what the key is for.
    NoGuidance,
    /// This deck does not fly the course of a receiver now.
    Receiver(ReceiverBar),
    /// The course is followed already, and no glide slope or glidepath belongs to it.
    NoPath,
    /// No descent is planned, or its end is passed.
    NoDescent,
    /// The descent cannot be flown where the aircraft is.
    Descent(DescentBar),
    /// The descent is flown along the course of the plan only, which is not followed now.
    DescentNotAlongPlan,
    /// A descent is not flown while the needle follows a receiver.
    DescentWithReceiver,
    /// A descent is not flown while the crew holds a course to a point.
    DescentWithHeldCourse,
    /// The final fix is behind, and what leads down from there is the approach.
    DescentPastFinalFix,
    /// The path of an approach is flown, and no other descent goes on from there.
    DescentOnApproachPath,
}
