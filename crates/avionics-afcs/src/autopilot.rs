// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The flight director, its modes and the autopilot that follows it.
//!
//! The director works out the pitch and the bank that fly the selected modes. The
//! autopilot couples the servos to them; without it the pilot flies the command bars.
//! The aircraft's own control law moves the surfaces.

mod alert;
mod capture;
mod decide;
mod descent;
mod emergency;
mod heading;
mod keys;
mod laws;
mod modes;
mod protection;
mod reversion;
mod seen;
mod situation;
mod speeds;
mod turns;

pub use decide::Change;
pub use laws::{BANKED_IN_S, plan_bank_deg, plan_turn_deg};
pub(crate) use protection::LONGEST as LONGEST_WINDOW;

use core::time::Duration;

use avionics_base::step::{Tick, Timer};
use avionics_base::time::STEP;
use serde::{Deserialize, Serialize};

use crate::answer::Answer;
use crate::demand::Commands;
use crate::inputs::{Controller, Inputs};
use crate::installation::CheckedInstallation;
use crate::modes::{Lateral, Vertical};
use crate::shown::SpeedLimit;
use alert::{Disconnect, Flashes};
use heading::WayRound;
use laws::Laws;
use modes::{ArmedDescent, References};
use protection::Guard;
use seen::Seen;
use situation::{Servos, Situation};

#[cfg(doc)]
use crate::{
    inputs::{DescentPath, Plan},
    installation::{Installation, MissingRule},
    keys::Refusal,
    shown::{Director, ServoTest, ServosShown, Shown, SpeedShown, TrimShown},
};
#[cfg(doc)]
use avionics_base::readings::{Servo, Yoke};

/// The laws go on by no more than this. What lies farther apart is an interruption and no
/// flight.
const LONGEST: Duration = Duration::from_secs(1);

/// How the test of the servos stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum Test {
    /// They have no power.
    NotBegun,
    /// It began so long ago.
    Runs(Timer),
    /// They are known to work.
    Passed,
}

/// The autopilot with its flight director, the envelope protection and the yaw damper.
///
/// A deck [steps](Self::step) it, gives it the [keys](crate::keys::Key) with
/// [`carry_out`](avionics_base::command::carry_out) and tells it of [events](Self::tell). After
/// each of these it does what the [`Answer`] says, and takes what is [shown](Self::shown) and what
/// the [servos are to do](Self::demand). Whether a key would do something, and why not, says
/// [`can`](avionics_base::command::can).
///
/// # What it does not do yet
///
/// What an [`Installation`] can ask for and nobody has written stands in [`MissingRule`]. A deck
/// that sets such a value has its installation refused when it is
/// [checked](Installation::checked), so it does not fly by other rules than it asked for. What a
/// deck gives in vain, and looks for in vain, no check can tell it:
///
/// - Nothing follows from the [stall warning](Inputs::stall), the
///   [button to steer by hand](Yoke::steering), the [effort of a servo](Servo::effort), the
///   [number of an arc](Plan::arc), which [end](DescentPath::end) a descent leads to, whether it is
///   [direct](DescentPath::is_direct), and whether the plan [goes on](DescentPath::goes_on) behind
///   it.
/// - Not shown is that the crew [steers by hand](Shown::is_steered_by_hand), that the
///   [slowest airspeed](SpeedShown::nears_slowest) is near, which modes are
///   [set back](Director::set_back), the effort [in roll](ServosShown::roll_effort) and
///   [in pitch](ServosShown::pitch_effort), a [test that has failed](ServoTest::Failed) and a
///   [stuck trim switch](TrimShown::SwitchStuck). None of these is among the causes either, and no
///   key is refused with [`Refusal::TestFailed`].
///
/// Whoever writes a rule takes what it follows and what it shows off this list, and the words on it
/// at an input as well.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Autopilot {
    of: CheckedInstallation,
    /// The flight director is on.
    director: bool,
    /// The autopilot is engaged.
    engaged: bool,
    /// The yaw damper is engaged.
    yaw_damper: bool,
    /// The test of the servos.
    test: Test,
    /// It has worked out something that is no number, and does nothing more until new power.
    has_failed: bool,
    /// The active lateral mode.
    lateral: Lateral,
    /// The active vertical mode.
    vertical: Vertical,
    /// The lateral mode waiting to capture.
    lateral_armed: Option<Lateral>,
    /// The altitude waiting to be captured.
    altitude_armed: Option<Vertical>,
    /// The descent of the plan waiting to be captured.
    descent_armed: Option<ArmedDescent>,
    /// The glide slope or glidepath of the approach waiting to be captured, beside any
    /// descent that leads to it.
    path_armed: Option<Vertical>,
    /// What the modes hold.
    reference: References,
    /// What the director asks for, while it can.
    commands: Option<Commands>,
    /// The last disconnection, while it is alerted.
    disconnect: Option<Disconnect>,
    /// The last disconnection of the yaw damper, while it is alerted.
    yaw_disconnect: Option<Disconnect>,
    /// What flashes because a mode has changed.
    flashing: Flashes,
    /// The speed the autopilot flies away from, whatever the vertical mode wants.
    limit: Option<SpeedLimit>,
    /// Envelope protection.
    protection: Guard,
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
    /// Which way round the selected heading is.
    way_round: WayRound,
    /// No display showed the flight instruments.
    was_dark: bool,
    /// The display that they belong to showed nothing.
    was_flight_dark: bool,
    /// What was read last, as far as the deck is told of it.
    seen: Seen,
}

impl Autopilot {
    /// One that has just been given power: its servos have still to test themselves.
    #[must_use]
    pub fn new(of: CheckedInstallation) -> Self {
        Self {
            of,
            director: false,
            engaged: false,
            yaw_damper: false,
            test: Test::NotBegun,
            has_failed: false,
            lateral: Lateral::default(),
            vertical: Vertical::default(),
            lateral_armed: None,
            altitude_armed: None,
            descent_armed: None,
            path_armed: None,
            reference: References::default(),
            commands: None,
            disconnect: None,
            yaw_disconnect: None,
            flashing: Flashes::default(),
            limit: None,
            protection: Guard::default(),
            laws: Laws::default(),
            switch_answered: false,
            approach_course: None,
            began_at_ft: None,
            way_round: WayRound::default(),
            was_dark: false,
            was_flight_dark: false,
            seen: Seen::default(),
        }
    }

    /// One whose servos have passed their test, for a deck that begins with the aircraft in
    /// flight.
    #[must_use]
    pub fn tested(of: CheckedInstallation) -> Self {
        Self {
            test: Test::Passed,
            ..Self::new(of)
        }
    }

    /// Flies on to `tick`, at which `inputs` are read. The first one counts as a [`STEP`]: nobody
    /// knows what was before it.
    pub fn step(&mut self, tick: &Tick, inputs: &Inputs) -> Answer {
        let of = self.of;
        let controller = self.controller(inputs);
        let situation = Situation::read(inputs, tick.now(), controller, of.get());
        let turn_deg = self.fly_on(tick, &situation);
        let is_sound = self.is_sound();
        // Only a mode that follows the heading puts the turn into the commands.
        let heading_turn_deg = turn_deg.filter(|turn_deg| is_sound && turn_deg.is_finite());
        if !is_sound {
            self.fail();
        }
        self.look(&situation);
        Answer {
            heading_turn_deg,
            fly_missed: false,
            causes: self.causes(),
        }
    }

    /// How its unit is. New power ends a failure that it has found in itself.
    const fn controller(&mut self, inputs: &Inputs) -> Controller {
        match inputs.units.autopilot {
            Controller::Unpowered => {
                self.has_failed = false;
                Controller::Unpowered
            }
            Controller::Works if self.has_failed => Controller::Failed,
            of_unit => of_unit,
        }
    }

    /// Flies on to `tick`. Returns the turn that is left to the selected heading, degrees; none
    /// while nothing follows it.
    fn fly_on(&mut self, tick: &Tick, situation: &Situation<'_>) -> Option<f64> {
        self.go_on_telling(tick);
        let servos = situation.servos;
        self.go_on_testing(tick, &servos);
        self.look_at_displays(situation);
        if self.yaw_damper && !servos.yaw {
            self.yaw_damper = false;
            self.yaw_disconnect = Some(Disconnect::by_itself());
        }
        let Some(state) = situation.state() else {
            self.lose_attitude();
            return None;
        };
        let may_fly = servos.fly && state.air.is_some() && state.is_within(&situation.of.steepest);
        if self.engaged && !may_fly {
            self.drop_out();
        }
        if servos.disconnect_held {
            self.disconnect_by_hand();
        } else if servos.trim_armed {
            self.disengage();
        }
        self.protect(tick, situation, &state);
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
        let selected = &situation.selected;
        let follows = matches!(self.lateral, Lateral::Heading | Lateral::Track);
        let turn_left_deg =
            bug_from.map(|now_deg| self.way_round.turn_left_deg(selected, now_deg, follows));
        let turn_deg = turn_left_deg.unwrap_or(selected.heading_turn_deg);
        self.check_modes(situation, &state);
        self.capture_lateral(situation, &state);
        // The course just captured may not be the one the descent is flown along.
        self.keep_to_courses(situation, &state);
        self.capture_path(situation, &state);
        self.capture_altitude(situation, &state);
        self.forget_approach_left();
        let gone_by = tick.since_last().unwrap_or(STEP).min(LONGEST);
        self.commands = Some(self.fly(situation, &state, turn_deg, gone_by.as_secs_f64()));
        turn_left_deg
    }

    fn go_on_testing(&mut self, tick: &Tick, servos: &Servos) {
        let runs = self.of.get().alerts.test.runs;
        match &mut self.test {
            test if servos.controller == Controller::Unpowered => *test = Test::NotBegun,
            Test::NotBegun => self.test = Test::Runs(Timer::new()),
            Test::Runs(since) => {
                if since.step(tick, true) >= runs && servos.fly {
                    self.test = Test::Passed;
                }
            }
            Test::Passed => {}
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
            self.yaw_disconnect = Some(Disconnect::by_itself());
        }
        self.commands = None;
        self.limit = None;
        self.protection.release();
    }

    /// Lets go when a display goes dark. The autopilot can be engaged again, though that stays so.
    fn look_at_displays(&mut self, situation: &Situation<'_>) {
        let is_lost = situation.is_dark && !self.was_dark;
        let is_flight_lost = situation.is_flight_dark && !self.was_flight_dark;
        self.was_dark = situation.is_dark;
        self.was_flight_dark = situation.is_flight_dark;
        let lets_go = situation.of.rules.disconnects_with_flight_display && is_flight_lost;
        if self.engaged && (is_lost || lets_go) {
            self.drop_out();
        }
        // Without any display there is nobody to be directed.
        if is_lost {
            self.turn_off();
        }
    }

    /// Everything that it asks for is a number.
    fn is_sound(&self) -> bool {
        let asked = self
            .commands
            .map(|asked| [asked.roll_deg, asked.pitch_deg])
            .into_iter();
        let push = self.protection.push();
        let pushes = [push.roll, push.pitch].into_iter().flatten();
        let pushes = pushes.map(|push| [push.toward_deg, push.strength]);
        asked
            .chain(pushes)
            .all(|pair| pair.into_iter().all(f64::is_finite))
    }

    /// Lets go of everything, and does nothing more until new power. A deck has given a value
    /// that is no number, or one that no aircraft reaches.
    fn fail(&mut self) {
        self.has_failed = true;
        self.lose_attitude();
        self.laws = Laws::default();
        self.reference = References::default();
    }

    /// Turns the director off. It keeps no mode, so the next key begins afresh.
    fn turn_off(&mut self) {
        self.director = false;
        self.lateral = Lateral::default();
        self.vertical = Vertical::default();
        self.flashing = Flashes::default();
        self.clear_modes();
    }

    fn drop_out(&mut self) {
        self.engaged = false;
        self.disconnect = Some(Disconnect::by_itself());
    }

    /// The disconnect button on the yoke, which lets go of the yaw damper too.
    fn disconnect_by_hand(&mut self) {
        if self.yaw_damper {
            self.yaw_damper = false;
            self.yaw_disconnect = Some(Disconnect::by_hand());
        }
        self.disengage();
    }

    fn disengage(&mut self) {
        if self.engaged {
            self.engaged = false;
            self.disconnect = Some(Disconnect::by_hand());
        }
    }
}

#[cfg(test)]
mod tests;
