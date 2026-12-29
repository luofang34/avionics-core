// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The flight director, its modes and the autopilot that follows it.
//!
//! The director works out the pitch and the bank that fly the selected modes. The
//! autopilot couples the servos to them; without it the pilot flies the command bars.
//! The aircraft's own control law moves the surfaces.

mod capture;
mod descent;
mod emergency;
mod heading;
mod keys;
mod laws;
mod limits;
mod modes;
mod protection;
mod refusal;
mod reversion;
mod situation;
mod speeds;
mod status;

pub use emergency::GlideModes;
pub use keys::AfcsKey;
pub use laws::plan_turn_deg;
pub use limits::{AutopilotFit, AutopilotLimits, SpeedUnit};
pub use modes::{ArmedDescent, Lateral, Vertical};
pub use protection::{EnvelopeProtection, EnvelopePush, Push};
pub use refusal::Refusal;
pub use situation::{
    Air, Attitude, Course, Descent, DescentBar, DescentPath, GlideSlope, Glidepath, Guide, Plan,
    ReceiverBar, Servos, Situation, Steering,
};
pub use status::{AutopilotStatus, YawDamperStatus};

use core::time::Duration;

use avionics_base::step::Tick;
use avionics_base::time::STEP;
use serde::{Deserialize, Serialize};

pub use heading::SelectedHeading;
use laws::Laws;
pub use laws::{BANKED_IN_S, Followed, plan_bank_deg};

/// The laws go on by no more than this. What lies farther apart is an interruption and no
/// flight.
const LONGEST: Duration = Duration::from_secs(1);
/// Seconds a mode change is flashed.
const FLASH_S: f64 = 10.0;
/// Seconds the disconnect of the autopilot is flashed.
const DISCONNECT_S: f64 = 5.0;
/// Seconds the servos test themselves after power is applied.
const PREFLIGHT_TEST_S: f64 = 8.0;

/// The attitude the director asks for.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Commands {
    /// Bank, degrees, right positive.
    pub roll_deg: f64,
    /// Pitch, degrees, up positive.
    pub pitch_deg: f64,
}

/// What each vertical mode holds, and the bank roll hold keeps.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct References {
    /// Bank of roll hold, degrees.
    pub roll_deg: f64,
    /// Pitch of pitch hold, degrees.
    pub pitch_deg: f64,
    /// Altitude of altitude hold, feet.
    pub altitude_ft: f64,
    /// Altitude held when the mode began, feet, which the wheel moves about.
    pub altitude_begun_ft: f64,
    /// Vertical speed, feet per minute.
    pub vs_fpm: f64,
    /// Airspeed, knots.
    pub ias_kt: f64,
}

/// How the autopilot was disconnected.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Disconnect {
    /// The pilot disconnected it this many seconds ago.
    Manual(f64),
    /// It disconnected itself; it alerts until acknowledged.
    Automatic,
}

/// Annunciations that flash for a while.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Flashing {
    /// Seconds the active lateral mode still flashes.
    pub lateral_s: f64,
    /// Seconds the active vertical mode still flashes.
    pub vertical_s: f64,
    /// Seconds the reference is still shown after it, or its mode, was changed.
    pub reference_s: f64,
    /// A lateral mode lost its data, and how long that still flashes.
    pub lost_lateral: Option<(Lateral, f64)>,
    /// A vertical mode lost its data, and how long that still flashes.
    pub lost_vertical: Option<(Vertical, f64)>,
}

/// A speed the autopilot will not fly past.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeedLimit {
    /// Too slow: the nose is lowered.
    Minimum,
    /// Too fast: the nose is raised.
    Maximum,
}

/// The automatic flight control system.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Afcs {
    /// The flight director is on.
    pub director: bool,
    /// The autopilot is engaged.
    pub engaged: bool,
    /// The yaw damper is engaged.
    pub yaw_damper: bool,
    /// The servos are testing themselves.
    pub testing: bool,
    /// The active lateral mode.
    pub lateral: Lateral,
    /// The active vertical mode.
    pub vertical: Vertical,
    /// The lateral mode waiting to capture.
    pub lateral_armed: Option<Lateral>,
    /// The altitude waiting to be captured.
    pub altitude_armed: Option<Vertical>,
    /// The descent of the plan waiting to be captured.
    pub descent_armed: Option<ArmedDescent>,
    /// The glide slope or glidepath of the approach waiting to be captured, beside any
    /// descent that leads to it.
    pub path_armed: Option<Vertical>,
    /// What the modes hold.
    pub reference: References,
    /// What the director asks for, while it can.
    pub commands: Option<Commands>,
    /// The last disconnection, while it is alerted.
    pub disconnect: Option<Disconnect>,
    /// The last disconnection of the yaw damper, while it is alerted.
    pub yaw_disconnect: Option<Disconnect>,
    /// There is an attitude to work with.
    pub attitude_valid: bool,
    /// The servos are able to engage.
    pub servos_ready: bool,
    /// The servo of the pitch trim works.
    pub trim_ready: bool,
    /// The wheels are on the ground, where the autopilot does not trim.
    pub on_ground: bool,
    /// Annunciations that flash.
    pub flashing: Flashing,
    /// The speed the autopilot flies away from, whatever the vertical mode wants.
    pub limit: Option<SpeedLimit>,
    /// Envelope protection.
    pub protection: EnvelopeProtection,
    laws: Laws,
    /// The change of the source to the localizer has been answered: the crew may have given
    /// the localizer up since.
    switch_answered: bool,
    /// The course that the approach key has chosen where the approach has no path, while it is
    /// flown or armed. The same key takes it off again.
    approach_course: Option<Lateral>,
    /// The altitude the vertical mode began at, while it may still be the one the crew wants
    /// to leave.
    began_at_ft: Option<f64>,
}

impl Afcs {
    /// Flies on to `tick`. The first one counts as a [`STEP`]: nobody knows what was before it.
    /// Returns the turn that is left to the `selected` heading, degrees; none while nothing
    /// follows it, and the turn stays as it is.
    pub fn step(
        &mut self,
        tick: &Tick,
        situation: &Situation<'_>,
        selected: SelectedHeading,
    ) -> Option<f64> {
        let gone_by = tick.since_last().unwrap_or(STEP).min(LONGEST);
        let dt_s = gone_by.as_secs_f64();
        self.count_down(dt_s);
        let servos = situation.servos;
        self.testing = servos.available && situation.uptime_s < PREFLIGHT_TEST_S;
        self.servos_ready = servos.available;
        self.trim_ready = !servos.trim_failed;
        self.on_ground = situation.on_ground;
        self.attitude_valid = situation.attitude.is_some();
        if self.yaw_damper && !servos.available {
            self.yaw_damper = false;
            self.yaw_disconnect = Some(Disconnect::Automatic);
        }
        let Some(state) = situation.state() else {
            self.lose_attitude();
            return None;
        };
        let may_fly = servos.available && state.air.is_some() && state.is_within(situation.limits);
        if self.engaged && !may_fly {
            self.drop_out();
        }
        if servos.disconnect_held {
            self.disconnect_by_hand();
        } else if servos.trim_switch {
            self.disengage();
        }
        self.protect(tick, situation, &state, dt_s);
        if !self.director {
            self.commands = None;
            self.limit = None;
            self.laws.rest(&state);
            return None;
        }
        let bug_from = if self.lateral == Lateral::Track {
            state.track_deg
        } else {
            state.heading_deg
        };
        let turn_left_deg = bug_from.map(|now_deg| selected.turn_left_deg(now_deg));
        let turn_deg = turn_left_deg.unwrap_or(selected.turn_deg);
        self.check_modes(situation, &state);
        self.capture_lateral(situation, &state);
        // The course just captured may not be the one the descent is flown along.
        self.keep_to_courses(situation, &state);
        self.capture_path(situation, &state);
        self.capture_altitude(situation, &state);
        self.forget_approach_left();
        self.commands = Some(self.fly(situation, &state, turn_deg, dt_s));
        turn_left_deg
    }

    fn count_down(&mut self, dt_s: f64) {
        let flashing = &mut self.flashing;
        flashing.lateral_s = (flashing.lateral_s - dt_s).max(0.0);
        flashing.vertical_s = (flashing.vertical_s - dt_s).max(0.0);
        flashing.reference_s = (flashing.reference_s - dt_s).max(0.0);
        let older = |left: f64| (left > dt_s).then_some(left - dt_s);
        flashing.lost_lateral = flashing
            .lost_lateral
            .and_then(|(mode, left)| Some((mode, older(left)?)));
        flashing.lost_vertical = flashing
            .lost_vertical
            .and_then(|(mode, left)| Some((mode, older(left)?)));
        for alert in [&mut self.disconnect, &mut self.yaw_disconnect] {
            if let Some(Disconnect::Manual(since)) = *alert {
                let since = since + dt_s;
                *alert = (since < DISCONNECT_S).then_some(Disconnect::Manual(since));
            }
        }
    }

    /// Without attitude the director has nothing to command.
    fn lose_attitude(&mut self) {
        if self.engaged {
            self.drop_out();
        }
        self.turn_off();
        if self.yaw_damper {
            self.yaw_damper = false;
            self.yaw_disconnect = Some(Disconnect::Automatic);
        }
        self.commands = None;
        self.limit = None;
        self.protection.release();
    }

    /// Without the display there is no director. The autopilot lets go, and can be engaged
    /// again.
    pub fn lose_display(&mut self) {
        if self.engaged {
            self.drop_out();
        }
        self.turn_off();
    }

    /// Turns the director off. It keeps no mode, so the next key begins afresh.
    pub fn turn_off(&mut self) {
        self.director = false;
        self.lateral = Lateral::default();
        self.vertical = Vertical::default();
        self.flashing = Flashing::default();
        self.clear_modes();
    }

    fn drop_out(&mut self) {
        self.engaged = false;
        self.disconnect = Some(Disconnect::Automatic);
    }

    /// The disconnect button on the yoke, which lets go of the yaw damper too.
    pub fn disconnect_by_hand(&mut self) {
        if self.yaw_damper {
            self.yaw_damper = false;
            self.yaw_disconnect = Some(Disconnect::Manual(0.0));
        }
        self.disengage();
    }

    fn disengage(&mut self) {
        if self.engaged {
            self.engaged = false;
            self.disconnect = Some(Disconnect::Manual(0.0));
        }
    }

    /// Silences the alert of a disconnection.
    pub fn acknowledge(&mut self) {
        self.disconnect = None;
        self.yaw_disconnect = None;
    }

    /// The vertical modes that wait, in the order they are shown.
    pub fn vertical_armed(&self) -> impl Iterator<Item = Vertical> + use<> {
        let descent = self.descent_armed.map(|_| Vertical::Profile);
        [self.altitude_armed, descent, self.path_armed]
            .into_iter()
            .flatten()
    }

    /// What the servos are to do: follow the director, or push back at the envelope.
    #[must_use]
    pub fn servo_commands(&self) -> ServoCommands {
        let trim_dead = !self.attitude_valid || !self.trim_ready;
        ServoCommands {
            follow: self.engaged.then_some(self.commands).flatten(),
            push: self.protection.push(),
            trim_dead,
            auto_trim_dead: trim_dead || self.on_ground,
        }
    }
}

/// What the servos are to do.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ServoCommands {
    /// Attitude to fly, while the autopilot is engaged.
    pub follow: Option<Commands>,
    /// Force to apply against the pilot at the edge of the envelope.
    pub push: EnvelopePush,
    /// The servo of the pitch trim has failed, or the director and the autopilot have and the
    /// electric trim with them: the switch on the yoke moves nothing.
    pub trim_dead: bool,
    /// The autopilot does not run the trim by itself: the trim is dead, or the aircraft is on
    /// the ground.
    pub auto_trim_dead: bool,
}
