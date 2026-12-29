// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot reads in one step.

use avionics_base::readings::{
    AirData, Airframe, Attitude, Axis, Heading, Message, Servo, Track, Variation, Yoke,
};
use avionics_base::time::Time;

mod course;
mod descent;
mod plan;
mod worked_out;

pub use course::{Course, GlideSlope, Guide, ReceiverBar};
pub use descent::{Descent, DescentBar, DescentPath};
pub use plan::{Glidepath, Plan, Steering};
pub use worked_out::{AboveGround, KnotsPerSecond, Stall, WorkedOut};

/// All that the autopilot reads. The deck has chosen among units that measure the same.
///
/// Of a message that is not there nothing was heard yet. The autopilot takes that as it takes a
/// message that is [too old](avionics_base::readings::Kind::limits). The default is a deck that
/// has heard nothing and has no plan.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Inputs {
    /// How the aircraft lies.
    pub attitude: Option<Message<Attitude>>,
    /// Where the nose points.
    pub heading: Option<Message<Heading>>,
    /// What the air says.
    pub air: Option<Message<AirData>>,
    /// What is worked out from the air data.
    pub worked_out: Option<Message<WorkedOut>>,
    /// Where the aircraft goes over the ground.
    pub ground: Option<Message<Track>>,
    /// The wheels.
    pub airframe: Option<Message<Airframe>>,
    /// The servos.
    pub servos: Servos,
    /// The buttons on the yoke, for as long as they are held.
    ///
    /// The autopilot makes no key of them: at the message with which the disconnect button or the
    /// one for a go-around is held first, the deck gives the
    /// [key](crate::keys::Key::Disconnect). From here the autopilot takes what lasts: no servo has
    /// power while the first one is held, steering by hand goes on for as long as its button is,
    /// and the trim runs as its switch says.
    pub yoke: Option<Message<Yoke>>,
    /// The height above the ground.
    pub above_ground: Option<Message<AboveGround>>,
    /// The magnetic variation, by which a course of the plan becomes a magnetic one.
    pub variation: Option<Message<Variation>>,
    /// The stall warning.
    pub stall: Option<Message<Stall>>,
    /// The deck trusts the place of the aircraft, which is more than that there is one. Without
    /// that envelope protection leaves a low airspeed alone: it may be a landing.
    pub is_place_trusted: bool,
    /// How the units are that the autopilot works in.
    pub units: Units,
    /// The course of the selected source. None while none is selected.
    pub course: Option<Course>,
    /// The flight plan that leads. None without one.
    pub plan: Option<Plan>,
    /// The descent of the plan. None while none is planned, and once its end is passed.
    pub descent: Option<Descent>,
    /// What the crew has selected.
    pub selected: Selected,
}

/// What is read when a key is decided on or an event is told, and at what time.
#[derive(Debug, Clone, Copy)]
pub struct Given<'a> {
    /// The time, by which a message is too old.
    pub now: Time,
    /// What is read.
    pub inputs: &'a Inputs,
}

/// The last message of each servo. One can fall silent alone.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Servos {
    /// That of the ailerons.
    pub roll: Option<Message<Servo>>,
    /// That of the elevator.
    pub pitch: Option<Message<Servo>>,
    /// That of the rudder.
    pub yaw: Option<Message<Servo>>,
    /// That of the pitch trim.
    pub pitch_trim: Option<Message<Servo>>,
}

impl Servos {
    /// The last message of the one that moves `axis`.
    #[must_use]
    pub const fn of(&self, axis: Axis) -> Option<Message<Servo>> {
        match axis {
            Axis::Roll => self.roll,
            Axis::Pitch => self.pitch,
            Axis::Yaw => self.yaw,
            Axis::PitchTrim => self.pitch_trim,
        }
    }
}

/// How the units are that the autopilot works in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Units {
    /// The autopilot's own.
    pub autopilot: Controller,
    /// The displays.
    pub displays: Displays,
}

/// The unit of the autopilot itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Controller {
    /// It works.
    #[default]
    Works,
    /// It has failed, and with it the trim that it runs.
    Failed,
    /// It has no power, and hears neither its keys nor the disconnect button.
    Unpowered,
}

/// Which display shows what.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Displays {
    /// Each its own.
    #[default]
    Own,
    /// One shows nothing, and another one the pictures of both. What a descent does then stands in
    /// its [rules](crate::installation::DescentRules::ends_with_display).
    Shared {
        /// It is the one with the flight instruments that shows nothing. The autopilot disconnects
        /// by itself where the
        /// [rules](crate::installation::Rules::disconnects_with_flight_display) say so, and goes on
        /// elsewhere. The director keeps its modes, and the yaw damper goes on. If another display
        /// is the dark one, the autopilot goes on everywhere.
        flight_is_dark: bool,
    },
    /// None shows the flight instruments. The autopilot disconnects by itself and the director goes
    /// off, in every aircraft. The yaw damper goes on, and the autopilot can be engaged again.
    Dark,
}

/// What the crew has selected for the aircraft to fly by.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Selected {
    /// The altitude, by the setting of the altimeter. None until one is selected.
    pub altitude_ft: Option<f64>,
    /// The magnetic heading, or the track in [`Lateral::Track`](crate::modes::Lateral::Track).
    pub heading_deg: f64,
    /// The turn that is left to it, to the right above zero, as the last
    /// [answer](crate::answer::Answer::heading_turn_deg) gave it and with what the crew has turned
    /// since. It goes beyond half a circle where the crew has turned the knob that far.
    pub heading_turn_deg: f64,
}
