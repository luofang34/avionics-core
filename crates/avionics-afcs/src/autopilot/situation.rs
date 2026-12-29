// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the laws and the modes read: plain numbers, made of [`Inputs`] that are not too old.

use avionics_base::earth::wrap_360;
use avionics_base::readings::{
    Message, Quantity, Reading, Servo, State as Health, Told, TrimWay, Unit,
};
use avionics_base::time::Time;
use libm::round;

use super::laws::{AirState, State};
use crate::inputs::{Controller, Course, Descent, DescentPath, Displays, Guide, Inputs, Plan};
use crate::inputs::{GlideSlope, Selected};
use crate::installation::Installation;
use crate::keys::Refusal;

/// Slower than this over the ground an aircraft on its wheels stands or taxies, knots.
const STANDS_KT: f64 = 3.0;

/// Everything that is read, at one time.
#[derive(Debug, Clone, Copy)]
pub(super) struct Situation<'a> {
    /// What the laws read. None without an attitude.
    state: Option<State>,
    /// Height over the ground, feet.
    pub(super) above_ground_ft: Option<f64>,
    /// The deck trusts the place of the aircraft.
    pub(super) is_place_trusted: bool,
    /// A stall is warned of.
    pub(super) is_stalling: bool,
    /// Magnetic variation, degrees, east positive.
    variation_deg: Option<f64>,
    /// The wheels are on the ground.
    pub(super) on_ground: bool,
    /// The servos and the buttons.
    pub(super) servos: Servos,
    /// No display shows the flight instruments.
    pub(super) is_dark: bool,
    /// The display that they belong to shows nothing.
    pub(super) is_flight_dark: bool,
    /// One display shows the pictures of both.
    pub(super) are_shared: bool,
    /// The course that the needle shows.
    pub(super) course: Option<Course>,
    /// The plan that leads. One without any guidance where there is none.
    pub(super) plan: Plan,
    /// None while no descent is planned.
    pub(super) descent: Option<Descent>,
    /// What the crew has selected.
    pub(super) selected: Selected,
    /// How this aircraft is flown.
    pub(super) of: &'a Installation,
}

/// The servos, and the buttons on the yoke that they obey.
#[derive(Debug, Clone, Copy)]
pub(super) struct Servos {
    /// The unit that they belong to.
    pub(super) controller: Controller,
    /// Those that the autopilot needs are ready.
    pub(super) fly: bool,
    /// That of the yaw damper is.
    pub(super) yaw: bool,
    /// That of the pitch trim is.
    pub(super) trims: bool,
    /// The disconnect button is held.
    pub(super) disconnect_held: bool,
    /// The button to steer by hand is held.
    pub(super) is_steered: bool,
    /// The half of the trim switch that gives it power is held, which takes the controls from the
    /// autopilot.
    pub(super) trim_armed: bool,
    /// The other half is held, the one that says which way.
    pub(super) trim_way_held: bool,
    /// Where the switch of the pitch trim is held to.
    pub(super) trim_asked: Option<TrimWay>,
    /// Those that have failed: that of the roll, of the pitch, of the yaw and of the trim.
    pub(super) failed: [Option<Unit>; 4],
    /// What that of the roll and that of the pitch have to hold, as shares of the most they can.
    pub(super) efforts: [Option<f64>; 2],
}

/// What `message` says at `now`. One that is not there says nothing.
fn told<T: Told + Default>(message: Option<Message<T>>, now: Time) -> T {
    message.map_or_else(T::default, |message| message.read_at(now))
}

/// The number of a reading that can be trusted.
fn number<Q: Quantity>(reading: Reading<Q>) -> Option<f64> {
    reading.valid().map(Quantity::value)
}

/// Whether a servo is ready, and which unit it is if it has failed.
fn servo(message: Option<Message<Servo>>, now: Time) -> (bool, Option<Unit>) {
    let is_ready = told(message, now).is_ready;
    let has_failed = matches!(is_ready.state(), Health::Failed(_));
    let unit = message.map(|message| message.from().unit());
    (is_ready.known() == Some(true), unit.filter(|_| has_failed))
}

impl Servos {
    fn read(inputs: &Inputs, controller: Controller, now: Time, of: &Installation) -> Self {
        let works = controller == Controller::Works;
        let said = &inputs.servos;
        let [roll, pitch, yaw, trim] =
            [said.roll, said.pitch, said.yaw, said.pitch_trim].map(|message| servo(message, now));
        let yoke = told(inputs.yoke, now);
        // Without power it does not hear the button.
        let hears = controller != Controller::Unpowered;
        let switch = yoke.trim.known();
        let heard = switch.filter(|_| hears).unwrap_or_default();
        Self {
            controller,
            fly: works && roll.0 && pitch.0,
            yaw: works && yaw.0,
            trims: works && trim.0,
            disconnect_held: hears && yoke.disconnect.known() == Some(true),
            is_steered: hears && of.fitted.steering_by_hand && yoke.steering.known() == Some(true),
            trim_armed: heard.arm,
            trim_way_held: heard.up || heard.down,
            trim_asked: switch.and_then(|switch| switch.asks()),
            failed: [roll.1, pitch.1, yaw.1, trim.1],
            efforts: [said.roll, said.pitch].map(|servo| number(told(servo, now).effort)),
        }
    }
}

impl<'a> Situation<'a> {
    /// What `inputs` say at `now` to the autopilot of an aircraft with this installation, whose
    /// unit is as `controller` says.
    pub(super) fn read(
        inputs: &Inputs,
        now: Time,
        controller: Controller,
        of: &'a Installation,
    ) -> Self {
        let variation_deg = number(told(inputs.variation, now).east);
        let displays = inputs.units.displays;
        Self {
            state: state(inputs, now, variation_deg, of),
            above_ground_ft: number(told(inputs.above_ground, now).height),
            is_place_trusted: inputs.is_place_trusted,
            is_stalling: told(inputs.stall, now).warns.known() == Some(true),
            variation_deg,
            on_ground: told(inputs.airframe, now).on_ground.known() == Some(true),
            servos: Servos::read(inputs, controller, now, of),
            is_dark: displays == Displays::Dark,
            are_shared: matches!(displays, Displays::Shared { .. }),
            is_flight_dark: matches!(
                displays,
                Displays::Dark
                    | Displays::Shared {
                        flight_is_dark: true
                    }
            ),
            course: inputs.course,
            plan: inputs.plan.unwrap_or_default(),
            descent: inputs.descent,
            selected: inputs.selected,
            of,
        }
    }

    /// What the laws read, while there is an attitude.
    pub(super) const fn state(&self) -> Option<State> {
        self.state
    }

    /// What the air says, while there is an attitude to fly.
    pub(super) fn air_state(&self) -> Option<AirState> {
        self.state?.air
    }

    /// Speed over the ground, knots. None while the aircraft does not know where it is.
    pub(super) fn ground_speed_kt(&self) -> Option<f64> {
        self.state?.ground_speed_kt
    }

    /// The aircraft stands on the ground, or taxies.
    pub(super) fn stands(&self) -> bool {
        let rolls = self.ground_speed_kt().is_some_and(|kt| kt >= STANDS_KT);
        self.on_ground && !rolls
    }

    /// The true bearing `true_deg` as a magnetic one.
    pub(super) fn magnetic_deg(&self, true_deg: f64) -> Option<f64> {
        let variation_deg = self.variation_deg?;
        Some(wrap_360(true_deg - variation_deg))
    }

    /// Where the plan leads. Without the variation its courses mean nothing to the aircraft.
    pub(super) fn has_steering(&self) -> bool {
        self.plan.steering.is_some() && self.variation_deg.is_some()
    }

    /// What gives the course.
    pub(super) fn guide(&self) -> Option<Guide> {
        self.course.map(|course| course.guide)
    }

    /// Where the course lies, in parts of full scale.
    pub(super) fn needle(&self) -> Option<f64> {
        self.course?.needle
    }

    /// The course has no line here but a heading, for which there is nothing to wait.
    pub(super) fn is_on_heading(&self) -> bool {
        self.course.is_some_and(|course| course.is_heading)
    }

    /// There is something to follow: a line, or a heading.
    pub(super) fn is_guided(&self) -> bool {
        self.needle().is_some() || self.is_on_heading()
    }

    /// The glide slope that is received and may be flown.
    pub(super) fn glide_slope(&self) -> Option<GlideSlope> {
        self.may_receive().ok()?;
        self.course?.glide_slope
    }

    /// Where the aircraft is about the descent, while that has a path.
    pub(super) fn descent_path(&self) -> Option<DescentPath> {
        self.descent?.path
    }

    /// Whether what a receiver gives may be flown, or why not.
    pub(super) fn may_receive(&self) -> Result<(), Refusal> {
        let bar = self.course.and_then(|course| course.barred);
        bar.map_or(Ok(()), |bar| Err(Refusal::Receiver(bar)))
    }
}

/// What the laws read, while there is an attitude.
fn state(
    inputs: &Inputs,
    now: Time,
    variation_deg: Option<f64>,
    of: &Installation,
) -> Option<State> {
    let attitude = told(inputs.attitude, now);
    let ground = told(inputs.ground, now);
    let track = number(ground.true_track).zip(variation_deg);
    Some(State {
        pitch_deg: number(attitude.pitch)?,
        roll_deg: number(attitude.bank)?,
        heading_deg: number(told(inputs.heading, now).magnetic),
        track_deg: track.map(|(track_deg, east_deg)| wrap_360(track_deg - east_deg)),
        ground_speed_kt: number(ground.ground_speed),
        air: air(inputs, now, of),
    })
}

fn air(inputs: &Inputs, now: Time, of: &Installation) -> Option<AirState> {
    let air = told(inputs.air, now);
    let worked_out = told(inputs.worked_out, now);
    let ias_kt = number(air.airspeed)?;
    let step_kt = of.ranges.airspeed_kt.step;
    Some(AirState {
        ias_kt,
        whole_ias_kt: round(ias_kt / step_kt) * step_kt,
        // An autopilot is sent the indicated airspeed and no temperature, so it flies on while
        // the true airspeed is not known.
        tas_kt: number(worked_out.true_airspeed).unwrap_or(ias_kt),
        accel_kt_s: number(worked_out.acceleration).unwrap_or(0.0),
        vs_fpm: number(air.vertical_speed)?,
        altitude_ft: number(worked_out.altitude)?,
    })
}
