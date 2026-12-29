// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The descent of the plan, as the autopilot reads it. It is not that of an approach.

/// A descent that is planned and whose end is not passed yet.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Descent {
    /// Where the aircraft is about it. None while that cannot be told, as without a speed over the
    /// ground. One that is flown is then lost and armed again, and one that is armed waits.
    pub path: Option<DescentPath>,
    /// Why it cannot be flown where the aircraft is now, though it is planned. That it is on the
    /// ground, that another source is selected, that a course is held and that the final fix is
    /// passed the autopilot sees by itself.
    pub barred: Option<DescentBar>,
    /// It is flown along the course of the plan only, so
    /// [`Lateral::Gps`](crate::modes::Lateral::Gps) has to be active.
    pub is_along_plan: bool,
}

/// Where the aircraft is about a descent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DescentPath {
    /// Which end it leads to. The deck gives another number when it is another place, and the same
    /// one while only the altitude there is changed. So the next altitude of the plan can be told
    /// from one that the crew has changed.
    ///
    /// Nothing follows from it yet.
    pub end: u32,
    /// The altitude where it ends, by the setting of the altimeter.
    pub target_ft: f64,
    /// It leads to an altitude that the crew has chosen to descend to at once, and not to the
    /// next one in the plan.
    ///
    /// Nothing follows from it yet.
    pub is_direct: bool,
    /// Behind its end the plan has another altitude to descend to.
    ///
    /// Nothing follows from it yet.
    pub goes_on: bool,
    /// How far the aircraft is above the path. None until the deck begins to show that, a little
    /// before the descent begins. A descent that is flown is lost without it, and armed again.
    ///
    /// The path is the slope, and before the descent begins the same slope drawn on upward. So this
    /// is below zero there and comes up to zero where the descent begins. It is not measured to the
    /// level way before it: the descent would be captured at once.
    pub above_ft: Option<f64>,
    /// The end is so near that the path is not captured any more. One that is flown is flown on.
    pub is_near_end: bool,
    /// The vertical speed that keeps the slope at the present ground speed, below zero, before the
    /// descent begins as well. It is that of the path itself, and not the one that would lead from
    /// the aircraft to its end.
    pub path_fpm: f64,
}

/// What keeps a descent from being flown. One that is flown is lost. One that is armed goes on
/// waiting for what can pass by itself, and is given up for the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DescentBar {
    /// The plan gives no guidance. A descent that is armed goes on waiting.
    NoGuidance,
    /// The place of the aircraft is not known. A descent that is armed goes on waiting.
    NoPlace,
    /// The plan does not go on by itself: it is stopped, or waits at the missed approach point or
    /// in a hold. A descent that is armed goes on waiting.
    PlanWaits,
    /// The aircraft is too far beside the plan. A descent that is armed goes on waiting.
    BesidePlan,
    /// The aircraft does not fly along the plan. A descent that is armed goes on waiting.
    AcrossPlan,
    /// A leg on the way has no length to descend along, or cannot be flown. A descent that is armed
    /// goes on waiting.
    LegWithoutPath,
    /// The altitude of the aircraft is not known. A descent that is armed goes on waiting.
    NoAltitude,
    /// The altitude at its end lies too far above the aircraft. A descent that is armed goes on
    /// waiting, for the aircraft can climb.
    EndsAbove,
    /// Its end is too near for the steepest path that is allowed. A descent that is armed goes on
    /// waiting, for the way can become longer.
    TooSteep,
    /// The aircraft flies along a track beside that of the plan, as the crew has chosen. A descent
    /// that is armed is given up.
    ParallelTrack,
    /// The place of the aircraft is reckoned and not known. A descent that is armed is given up.
    DeadReckoning,
    /// The crew has turned the vertical guidance of the plan off. A descent that is armed is given
    /// up.
    TurnedOff,
}
