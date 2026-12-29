// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the crew asks the autopilot for, why it does not do it, and what a deck tells it of.

use serde::{Deserialize, Serialize};

mod refusal;

pub use refusal::Refusal;

/// A key of the autopilot, or a button on the yoke at the moment it is pressed. A deck has the
/// ones that its [`Installation`](crate::installation::Installation) names.
///
/// Each is done whole or refused, and a refused one changes nothing at all: an alert that it would
/// have answered goes on.
///
/// The key of a mode that flashes because it has [lost](crate::shown::Lost) what it followed ends
/// that flashing. This is something done: such a key is not refused, even where the mode cannot
/// come back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Key {
    /// Engages the autopilot, or disconnects it.
    Autopilot,
    /// Turns the director on or off.
    Director,
    /// Levels the aircraft.
    Level,
    /// Flies the selected heading.
    Heading,
    /// Flies the selected heading as a track over the ground.
    Track,
    /// Follows the course of the selected source.
    Navigation,
    /// Flies the approach by the selected source.
    Approach,
    /// Follows the localizer that is received the other way.
    BackCourse,
    /// Keeps the altitude, to the nearest
    /// [whole step](crate::modes::KEPT_ALTITUDE_STEP_FT).
    Altitude,
    /// Keeps the vertical speed.
    VerticalSpeed,
    /// Keeps the airspeed.
    Airspeed,
    /// Follows the descent of the plan from where it begins.
    Descent,
    /// Moves what the vertical mode keeps, in clicks of a wheel or presses of a key, nose up above
    /// zero. So an airspeed becomes less with each.
    Wheel(i32),
    /// Moves the bank that is kept, in clicks. To the right, above zero, it becomes less, whichever
    /// side it is to.
    Bank(i32),
    /// Turns the yaw damper on or off.
    YawDamper,
    /// Holds the nose up for the takeoff or for going around.
    TakeoffGoAround,
    /// Takes the servos away from the autopilot and the yaw damper. Where neither works it ends
    /// the alert of their disconnection.
    Disconnect,
    /// Turns the envelope protection on, or off. A deck with one key for both gives the other than
    /// is [shown](crate::shown::Protection::is_on).
    Protection(bool),
    /// Ends the alert of a disconnection, flash and tone, and does nothing else. It is no side
    /// effect of another key: one that is refused leaves the alert as it is. Whoever engages the
    /// autopilot again ends it, for it is not disconnected any more.
    Acknowledge,
    /// Ends the tone of a disconnection and leaves its sign, which goes on for as long as it would
    /// have. It is never refused: where nothing sounds, nothing changes.
    Silence,
}

/// What a deck tells of when it happens. None of it can be refused.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// What is followed is another source: the crew has chosen it, or the deck goes on along the
    /// plan of another navigator, as it may for a glide without the engine. What is read already
    /// has the new one.
    ///
    /// It is not told when the source changes itself to the localizer of an approach:
    /// [`has_changed_to_localizer`](crate::inputs::Plan::has_changed_to_localizer) says that, and
    /// [`Lateral::Gps`](crate::modes::Lateral::Gps) goes on until the localizer is captured. This
    /// event would end it.
    SourceChosen {
        /// The one before was the flight plan.
        from_plan: bool,
    },
    /// The receiver whose course is followed is tuned to another station.
    StationTuned,
    /// The crew has chosen to be led to the final course by the controller. Where
    /// [the installation](crate::installation::Rules::approach_ends_with_vectors) has it so, a
    /// course that the approach key has chosen and that is flown ends then, with its path: the
    /// wings go level, and the key begins the approach anew.
    VectorsToFinal,
    /// A glide without the engine goes on another way.
    Glide(Glide),
}

/// A glide without the engine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Glide {
    /// It begins, or leads elsewhere from now on. No altitude is levelled off at.
    Begins {
        /// It follows the flight plan. Otherwise it goes straight on.
        along_plan: bool,
        /// The airspeed of the best glide.
        airspeed_kt: f64,
    },
    /// The autopilot is to fly it, if it can.
    Engages,
    /// It is over. The airspeed is kept, toward the selected altitude.
    Ends {
        /// The course that it followed is left as well.
        leaves_course: bool,
    },
}
