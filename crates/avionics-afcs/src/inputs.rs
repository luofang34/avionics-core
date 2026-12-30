// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the autopilot reads in one step.

use avionics_base::readings::{
    AirData, Airframe, Attitude, Axis, Heading, Message, Servo, Track, Variation, Yoke,
};
use avionics_base::time::Time;

#[cfg(doc)]
use crate::modes::{Lateral, Vertical};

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
/// message that is [too old](avionics_base::readings::Kind::limits), or a value in it that is not
/// valid. The default is a deck that has heard nothing and has no plan.
///
/// Each field says what is lost without it. That is the same in every aircraft:
///
/// - An active mode that is lost gives way to the default of its axis: the wings go level in
///   [`Lateral::Roll`], or the present pitch is kept in [`Vertical::Pitch`]. One that is armed is
///   armed no longer. The crew is [told of both](crate::shown::Lost), and neither comes back by
///   itself unless its field says so.
/// - The autopilot or the yaw damper that goes off by itself [tells the
///   crew](crate::shown::Disconnected::by_itself) until that is answered. The crew has to engage
///   it again.
/// - What the autopilot needs to engage is what keeps it engaged, so its key is refused as long as
///   that is missing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Inputs {
    /// How the aircraft lies. Without the pitch or the bank the autopilot and the yaw damper go off
    /// by themselves, the director goes off with all its modes, the envelope protection does not
    /// push, and the pitch trim does not run.
    pub attitude: Option<Message<Attitude>>,
    /// Where the nose points. Without it [`Lateral::Heading`] is lost. A localizer that is armed
    /// waits, for the heading says from which side it is met. A course is followed by the track
    /// alone, and with the wings level where that is not known either.
    pub heading: Option<Message<Heading>>,
    /// What the air says. Without the airspeed or the vertical speed the autopilot disconnects by
    /// itself, whatever the modes are, and the envelope protection does not push. The director goes
    /// on, with [`Vertical::Pitch`], [`Vertical::Takeoff`] or [`Vertical::GoAround`]. Every other
    /// mode of the pitch is lost, active or armed.
    pub air: Option<Message<AirData>>,
    /// What is worked out from the air data. Each value in it says what is lost without it.
    pub worked_out: Option<Message<WorkedOut>>,
    /// Where the aircraft goes over the ground. Without the track [`Lateral::Track`] is lost, and a
    /// course is followed by the heading, so that the wind carries the aircraft beside it. Without
    /// the ground speed the true airspeed stands for it.
    pub ground: Option<Message<Track>>,
    /// The wheels. While nothing is known of them the aircraft counts as flying.
    pub airframe: Option<Message<Airframe>>,
    /// The servos.
    pub servos: Servos,
    /// The buttons on the yoke, for as long as they are held.
    ///
    /// The autopilot makes no key of them: at the message with which the disconnect button or the
    /// one for a go-around is held first, the deck gives the
    /// [key](crate::keys::Key::Disconnect). The key comes first and then the step: a step that finds
    /// the button held disconnects too, and a key after it ends the alert at once.
    ///
    /// From here the autopilot takes what lasts: no servo has power while the first one is held,
    /// steering by hand goes on for as long as its button is, and the trim runs as its switch says.
    /// A button or a switch of which nothing is known counts as let go.
    pub yoke: Option<Message<Yoke>>,
    /// The height above the ground. Without it the envelope protection watches at every height, but
    /// leaves a low airspeed alone. It levels the aircraft then only where
    /// [no height](crate::installation::LevelRule::heights) limits that.
    pub above_ground: Option<Message<AboveGround>>,
    /// The magnetic variation, by which a course of the plan and the track over the ground become
    /// magnetic. Without it [`Lateral::Gps`] is lost, and with the track what is lost without that.
    pub variation: Option<Message<Variation>>,
    /// The stall warning. While nothing is known of it there is none.
    pub stall: Option<Message<Stall>>,
    /// The deck trusts the place of the aircraft, which is more than that there is one. Without
    /// that envelope protection leaves a low airspeed alone: it may be a landing.
    pub is_place_trusted: bool,
    /// How the units are that the autopilot works in.
    pub units: Units,
    /// The course of the selected source. None while none is selected: then every mode that follows
    /// a course is lost, and the path of an approach with it.
    pub course: Option<Course>,
    /// The flight plan that leads. None without one: then [`Lateral::Gps`] and
    /// [`Vertical::Glidepath`] are lost.
    pub plan: Option<Plan>,
    /// The descent of the plan. None while none is planned, and once its end is passed: then
    /// [`Vertical::Descent`] is lost.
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

/// The last message of each servo. One can fall silent alone. The director goes on without any of
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Servos {
    /// That of the ailerons. Without it the autopilot disconnects by itself, and the envelope
    /// protection does not push.
    pub roll: Option<Message<Servo>>,
    /// That of the elevator. Without it the same happens as without that of the ailerons.
    pub pitch: Option<Message<Servo>>,
    /// That of the rudder. Without it the yaw damper goes off by itself, and the autopilot goes on.
    pub yaw: Option<Message<Servo>>,
    /// That of the pitch trim. Without it the trim does not run, and the autopilot goes on.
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
    /// It has failed, and with it the trim that it runs. The autopilot disconnects by itself, the
    /// yaw damper goes off, and the envelope protection does not push. The director goes on.
    Failed,
    /// It has no power, and hears neither its keys nor the disconnect button. The same is lost as
    /// when it has failed.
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
        /// It is the one with the flight instruments that shows nothing. Where the
        /// [rules](crate::installation::Rules::disconnects_with_flight_display) say so the
        /// autopilot disconnects by itself when that happens, and can be engaged again. Elsewhere
        /// it goes on. The director keeps its modes, and the yaw damper goes on. If another display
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
    /// The altitude, by the setting of the altimeter. None until one is selected: then none is
    /// levelled off at, and a descent is neither captured nor flown on.
    pub altitude_ft: Option<f64>,
    /// The magnetic heading, or the track in [`Lateral::Track`].
    pub heading_deg: f64,
    /// The turn that is left to it, to the right above zero, as the last
    /// [answer](crate::answer::Answer::heading_turn_deg) gave it and with what the crew has turned
    /// since. It goes beyond half a circle where the crew has turned the knob that far. Where the
    /// aircraft has turned so far under another mode, the answer gives the shorter turn the other
    /// way.
    pub heading_turn_deg: f64,
}
