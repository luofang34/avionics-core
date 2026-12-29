// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What is wrong with an installation.

/// Why an autopilot cannot fly by an installation. A value is named by its fields, as a deck
/// writes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fault {
    /// The value is no finite number.
    NotFinite(&'static str),
    /// Two values cannot both be meant, or one of them cannot be at all.
    Contradicts {
        /// The one.
        value: &'static str,
        /// The other one.
        with: &'static str,
    },
    /// It asks for something that the autopilot does not do yet.
    NoRule(MissingRule),
}

/// What an installation can ask for and the autopilot does not do yet. A rule that is written
/// goes from this list, and what it reads and shows from the one at the
/// [autopilot](crate::autopilot::Autopilot#what-it-does-not-do-yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MissingRule {
    /// The back course by a key of its own ([`back_course_key`](super::Fitted::back_course_key)).
    BackCourseKey,
    /// An approach along a radial ([`vor_approach`](super::Fitted::vor_approach)).
    VorApproach,
    /// Steering by hand with the autopilot engaged
    /// ([`steering_by_hand`](super::Fitted::steering_by_hand)). To it belong that the button keeps
    /// the envelope protection back while it is held, with the autopilot off too, and that a
    /// selected altitude which is reached meanwhile is held: letting go gives no new reference
    /// then.
    SteeringByHand,
    /// The present airspeed for the airspeed key on the ground
    /// ([`AirspeedOnGround::Present`](super::AirspeedOnGround::Present)).
    PresentAirspeedOnGround,
    /// A turn that is not one of the standard rate ([`TurnBank::Most`](super::TurnBank::Most)).
    BankOfTurns,
    /// A course that is captured near it only
    /// ([`CourseCapture::Near`](super::CourseCapture::Near)).
    CourseNearOnly,
    /// A radial that is not armed again when its signal is lost
    /// ([`radial_ends_with_signal`](super::Rules::radial_ends_with_signal)).
    RadialEndsWithSignal,
    /// An approach that ends when the controller leads to the final course
    /// ([`approach_ends_with_vectors`](super::Rules::approach_ends_with_vectors)).
    ApproachEndsWithVectors,
    /// An arc that is flown to its end before a course is captured
    /// ([`is_flown_out`](super::ArcRules::is_flown_out)).
    ArcFlownOut,
    /// An arc that is not taken up again once the crew has left it
    /// ([`ends_when_left`](super::ArcRules::ends_when_left)).
    ArcOnceLeft,
    /// One of the [rules for a descent](super::DescentRules) of the plan.
    Descent(MissingDescentRule),
    /// An airspeed that never leads away from the selected altitude
    /// ([`airspeed_never_leads_away`](super::Rules::airspeed_never_leads_away)).
    AirspeedNeverAway,
    /// A go-around that ends for both axes by a key for one of them, by the wheel or by the button
    /// to steer by hand ([`is_one_mode`](super::GoAround::is_one_mode)).
    GoAroundAsOne,
    /// An autopilot that disconnects when the display with the flight instruments goes dark
    /// ([`disconnects_with_flight_display`](super::Rules::disconnects_with_flight_display)).
    DisconnectedWithDisplay,
    /// A tone that ends before the flash ([`tone`](super::AlertTimes::tone)).
    ToneApart,
    /// A test of the servos that can fail ([`TestTimes`](super::TestTimes)).
    FailingTest,
    /// A trim switch that is stuck ([`switch_stuck_after`](super::AlertTimes::switch_stuck_after)).
    StuckTrimSwitch,
    /// A fast limit for some modes only, or for a pilot who flies by hand too
    /// ([`FastLimit`](super::FastLimit)).
    FastInSomeModes,
    /// Modes that a low airspeed sets back to armed ([`sets_back`](super::SlowRule::sets_back)).
    ModesSetBack,
    /// A crew that is told of a low airspeed before the nose goes down
    /// ([`SlowRule`](super::SlowRule)).
    SlowToldBefore,
    /// Other rules for a low airspeed in some modes, or a stall warning in its place
    /// ([`SlowLimit`](super::SlowLimit)).
    SlowInSomeModes,
    /// Envelope protection that works above a speed only
    /// ([`in_flight`](super::Stability::in_flight)).
    ProtectionBySpeed,
    /// A push that does not begin half way between where it ends and where it is greatest
    /// ([`PushLimit`](super::PushLimit)).
    UnevenPush,
    /// A push at a low airspeed that begins after a time, or by the stall warning
    /// ([`SlowPush`](super::SlowPush)).
    SlowPushLater,
    /// Levelling the aircraft, but not for a push that a low airspeed brings
    /// ([`counts_slow`](super::LevelRule::counts_slow)).
    LevelNotWhenSlow,
    /// Telling what a servo has to hold ([`Effort`](super::Effort)).
    SustainedEffort,
    /// A trim that runs slower or faster by the airspeed
    /// ([`TrimRate::ByAirspeed`](super::TrimRate::ByAirspeed)).
    TrimRateByAirspeed,
}

/// What an installation can ask for of a descent of the plan and the autopilot does not do yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MissingDescentRule {
    /// A time before an interrupted descent is met again
    /// ([`DescentMet::after`](super::DescentMet::after)).
    AfterTime,
    /// A descent that a jump of its deviation ends ([`jump_ft`](super::DescentRules::jump_ft)).
    LostByJump,
    /// A descent that a display ends which goes dark
    /// ([`ends_with_display`](super::DescentRules::ends_with_display)).
    LostWithDisplay,
    /// A next descent of the plan that is armed by itself where one ends
    /// ([`arms_next`](super::DescentRules::arms_next)).
    NextArmed,
    /// A descent whose altitude is changed while it is captured
    /// ([`ends_when_changed`](super::DescentRules::ends_when_changed)).
    Changed,
    /// A descent that is armed while something bars it that can pass
    /// ([`is_armed_while_barred`](super::DescentRules::is_armed_while_barred)).
    ArmedWhileBarred,
}

impl core::fmt::Display for Fault {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotFinite(name) => write!(f, "{name} is no finite number"),
            Self::Contradicts { value, with } => write!(f, "{value} does not fit {with}"),
            Self::NoRule(rule) => write!(f, "there is no rule yet for {rule:?}"),
        }
    }
}

impl core::error::Error for Fault {}
