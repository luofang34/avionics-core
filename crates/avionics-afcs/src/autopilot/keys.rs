// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The keys of the mode controller.

use avionics_base::step::Timer;
use libm::round;

use super::capture::within_a_dot;
use super::laws::State;
use super::modes::{ArmedDescent, held_bank, moved};
use super::{Autopilot, Disconnect, Situation, Test};
use crate::inputs::{Controller, Guide};
use crate::installation::{AirspeedOnGround, Fitted, Range};
use crate::keys::{Key, Refusal};
use crate::modes::{Lateral, Vertical};

impl Key {
    /// The key asks for something that air data are needed for.
    const fn needs_air_data(self) -> bool {
        matches!(
            self,
            Self::Autopilot
                | Self::Level
                | Self::Altitude
                | Self::VerticalSpeed
                | Self::Airspeed
                | Self::Descent
        )
    }

    /// The installation has what the key asks for.
    const fn is_fitted(self, fitted: &Fitted, on_ground: bool) -> bool {
        match self {
            Self::YawDamper => fitted.yaw_damper,
            Self::Level => fitted.level_key,
            Self::Track => fitted.track_mode,
            Self::BackCourse => fitted.back_course_key,
            Self::Bank(_) => fitted.bank_knob,
            Self::TakeoffGoAround => fitted.takeoff_mode || !on_ground,
            _ => true,
        }
    }
}

impl Autopilot {
    /// Does what pressing `key` does, or tells why it cannot. Whoever asks keeps what the
    /// autopilot was when it cannot.
    pub(super) fn press(&mut self, key: Key, situation: &Situation<'_>) -> Result<(), Refusal> {
        // The breaker takes the button with the servos.
        let is_deaf = situation.servos.controller == Controller::Unpowered;
        match key {
            Key::Protection(on) => {
                situation.of.stability.ok_or(Refusal::NotFitted)?;
                self.protection.is_on = on;
            }
            Key::Disconnect if is_deaf => return Err(Refusal::NoAutopilot),
            Key::Disconnect if self.engaged || self.yaw_damper => self.disconnect_by_hand(),
            Key::Disconnect | Key::Acknowledge => self.acknowledge(),
            Key::Silence => self.silence(),
            _ => {
                // The key of a mode that lost its source has done something in ending the
                // flashing of that, even where it can do no more.
                let answers = self.answer_loss(key);
                let done = self.press_with_attitude(key, situation);
                if !answers {
                    return done;
                }
            }
        }
        Ok(())
    }

    /// The keys of the director and the autopilot, which can do nothing without an attitude.
    fn press_with_attitude(&mut self, key: Key, situation: &Situation<'_>) -> Result<(), Refusal> {
        let state = situation.state().ok_or(Refusal::NoAttitude)?;
        if state.air.is_none() && key.needs_air_data() {
            return Err(Refusal::NoAirData);
        }
        if !key.is_fitted(&situation.of.fitted, situation.on_ground) {
            return Err(Refusal::NotFitted);
        }
        let was = self.lateral;
        match key {
            Key::Autopilot if self.engaged => self.disengage(),
            Key::Autopilot => self.engage(situation, &state)?,
            Key::Director => self.toggle_director(&state)?,
            Key::YawDamper => {
                self.yaw_disconnect = self.yaw_damper.then(Disconnect::by_hand);
                self.yaw_damper = !self.yaw_damper;
            }
            Key::Level => self.level(situation, &state)?,
            Key::TakeoffGoAround => self.takeoff_go_around(situation, &state),
            Key::Heading => self.toggle_lateral(Lateral::Heading, situation, &state)?,
            Key::Track => self.toggle_lateral(Lateral::Track, situation, &state)?,
            Key::Navigation | Key::BackCourse => self.navigate(situation, &state)?,
            Key::Approach => self.approach(situation, &state)?,
            Key::Altitude => self.toggle_vertical(Vertical::Altitude, &state),
            Key::VerticalSpeed => self.toggle_vertical(Vertical::VerticalSpeed, &state),
            Key::Airspeed => {
                self.toggle_vertical(Vertical::Airspeed, &state);
                // Before the takeoff the only speed worth holding is the one to climb at.
                if self.vertical == Vertical::Airspeed
                    && situation.stands()
                    && let AirspeedOnGround::Fixed(kt) = situation.of.ranges.airspeed_on_ground
                {
                    self.reference.ias_kt = kt;
                }
            }
            Key::Descent => self.descend(situation, &state)?,
            Key::Wheel(clicks) => self.wheel(clicks, situation, &state)?,
            Key::Bank(clicks) => self.turn_bank(clicks)?,
            Key::Protection(_) | Key::Disconnect | Key::Acknowledge | Key::Silence => {}
        }
        self.leave_arc(was, situation);
        self.end_go_around(situation, &state);
        self.arm_altitude(situation, &state);
        self.forget_approach_left();
        Ok(())
    }

    /// The course that the approach key has chosen is that key's only as long as it is flown or
    /// armed.
    pub(super) fn forget_approach_left(&mut self) {
        let on = |course: &Lateral| self.lateral == *course || self.lateral_armed == Some(*course);
        self.approach_course = self.approach_course.filter(on);
    }

    pub(super) fn engage(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
        let servos = situation.servos;
        if servos.controller != Controller::Works {
            return Err(Refusal::NoAutopilot);
        }
        // Waiting for the servos is of no use after this.
        if self.test == Test::Failed {
            return Err(Refusal::TestFailed);
        }
        if !servos.fly || servos.disconnect_held {
            return Err(Refusal::ServosNotReady);
        }
        if self.test != Test::Passed {
            return Err(Refusal::TestRuns);
        }
        if !state.is_within(&situation.of.steepest) {
            return Err(Refusal::TooSteep);
        }
        self.turn_on(state);
        self.engaged = true;
        self.yaw_damper = situation.of.fitted.yaw_damper && servos.yaw;
        self.acknowledge();
        Ok(())
    }

    /// Levels the aircraft with the autopilot, whatever was flown or armed. The other modes
    /// lead out of it.
    pub(super) fn level(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
        if !self.engaged {
            self.engage(situation, state)?;
        }
        self.clear_modes();
        self.select_lateral(Lateral::Level, state);
        self.select_vertical(Vertical::Level, state);
        Ok(())
    }

    /// Turns the director on in its default modes, if it is off.
    pub(super) fn turn_on(&mut self, state: &State) {
        if !self.director {
            self.director = true;
            self.clear_modes();
            self.select_lateral(Lateral::Roll, state);
            self.select_vertical(Vertical::Pitch, state);
        }
    }

    pub(super) fn clear_modes(&mut self) {
        self.lateral_armed = None;
        self.altitude_armed = None;
        self.descent_armed = None;
        self.path_armed = None;
        self.approach_course = None;
    }

    fn toggle_director(&mut self, state: &State) -> Result<(), Refusal> {
        // The key is dead while the autopilot follows the director.
        if self.engaged {
            return Err(Refusal::AutopilotEngaged);
        }
        if self.director {
            self.turn_off();
        } else {
            self.turn_on(state);
        }
        Ok(())
    }

    fn toggle_lateral(
        &mut self,
        mode: Lateral,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
        let chosen = if self.lateral == mode {
            Lateral::Roll
        } else {
            mode
        };
        match chosen {
            Lateral::Heading if state.heading_deg.is_none() => {
                return Err(Refusal::NoHeading);
            }
            Lateral::Track if state.track_deg.is_none() => return Err(Refusal::NoPosition),
            _ => {}
        }
        self.turn_on(state);
        self.select_lateral(chosen, state);
        self.leave_paths(situation, state);
        Ok(())
    }

    fn toggle_vertical(&mut self, mode: Vertical, state: &State) {
        self.turn_on(state);
        // A descent another mode interrupts waits to be captured again.
        if self.vertical == Vertical::Descent {
            self.descent_armed = Some(ArmedDescent::Interrupted);
        }
        let chosen = if self.vertical == mode {
            Vertical::Pitch
        } else {
            mode
        };
        self.select_vertical(chosen, state);
    }

    /// Leaves the paths whose course the crew has just given up. The pitch is held then; it
    /// flashes, as nobody asked for it.
    fn leave_paths(&mut self, situation: &Situation<'_>, state: &State) {
        if !self.on_its_course(situation) {
            self.select_vertical(Vertical::Pitch, state);
            self.flashing.vertical = Some(Timer::new());
        }
        self.drop_stray(situation);
    }

    /// Gives up the glide slope or glidepath of the approach, flown or armed.
    fn leave_approach_path(&mut self, state: &State) {
        self.path_armed = None;
        if self.vertical.is_approach_path() {
            self.select_vertical(Vertical::Pitch, state);
        }
    }

    fn navigate(&mut self, situation: &Situation<'_>, state: &State) -> Result<(), Refusal> {
        // The first press gives up the path of the approach and keeps its course.
        if self.on_approach_path() {
            self.leave_approach_path(state);
            return Ok(());
        }
        // The next one takes off the course: first the one armed, then the one flown.
        if self.lateral_armed.take().is_none() {
            if self.lateral.navigates() {
                self.select_lateral(Lateral::Roll, state);
            } else {
                return self.arm_course(situation, state);
            }
        }
        self.leave_paths(situation, state);
        Ok(())
    }

    /// Arms the course of the selected source, or flies it where it is near.
    fn arm_course(&mut self, situation: &Situation<'_>, state: &State) -> Result<(), Refusal> {
        if situation.guide() != Some(Guide::Gps) {
            situation.may_receive()?;
        }
        let mode = Self::lateral_for_source(situation, state).ok_or(Refusal::NoGuidance)?;
        self.turn_on(state);
        self.flashing.lost_lateral = None;
        self.lateral_armed = Some(mode);
        self.approach_course = None;
        self.capture_at_key(situation, state);
        Ok(())
    }

    /// Flies the course just armed where it is less than a dot away.
    fn capture_at_key(&mut self, situation: &Situation<'_>, state: &State) {
        if within_a_dot(situation) {
            self.capture_lateral(situation, state);
            self.flashing.lateral = None;
        }
    }

    fn approach(&mut self, situation: &Situation<'_>, state: &State) -> Result<(), Refusal> {
        if self.on_approach_path() {
            // The course flown until the localizer is met is not part of the approach.
            let on_the_way = self.lateral_armed == Some(Lateral::Localizer);
            self.lateral_armed = None;
            self.leave_approach_path(state);
            if self.lateral.navigates() && !on_the_way {
                self.select_lateral(Lateral::Roll, state);
            }
            self.leave_paths(situation, state);
            return Ok(());
        }
        let Some((lateral, path)) = Self::approach_path(situation) else {
            return self.approach_by_course(situation, state);
        };
        if !situation.is_guided() {
            return Err(Refusal::NoGuidance);
        }
        if lateral == Lateral::Localizer {
            situation.may_receive()?;
        } else if state.ground_speed_kt.is_none() {
            return Err(Refusal::NoPosition);
        }
        if state.air.is_none() {
            return Err(Refusal::NoAirData);
        }
        self.flashing.lost_lateral = None;
        self.flashing.lost_vertical = None;
        self.turn_on(state);
        self.approach_course = None;
        // Armed first: the path tells which way its localizer is meant.
        self.path_armed = Some(path);
        if self.lateral != lateral {
            self.lateral_armed = Some(lateral);
            self.capture_at_key(situation, state);
        }
        // The localizer may have been captured at once, and no descent goes along it.
        self.leave_paths(situation, state);
        Ok(())
    }

    /// Flies an approach without a path by its course, and leaves it at the next press. A course
    /// that another key has chosen is flown already, and stays.
    fn approach_by_course(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
        if let Some(course) = self.approach_course.take() {
            if self.lateral_armed == Some(course) {
                self.lateral_armed = None;
            } else {
                self.select_lateral(Lateral::Roll, state);
            }
            self.leave_paths(situation, state);
            return Ok(());
        }
        if self.lateral.navigates() || self.lateral_armed.is_some() {
            return Err(Refusal::NoPath);
        }
        self.arm_course(situation, state)?;
        self.approach_course = self.lateral_armed.or(Some(self.lateral));
        Ok(())
    }

    /// The glide slope or glidepath of an approach is being flown or waited for.
    const fn on_approach_path(&self) -> bool {
        self.path_armed.is_some() || self.vertical.is_approach_path()
    }

    fn takeoff_go_around(&mut self, situation: &Situation<'_>, state: &State) {
        self.turn_on(state);
        self.clear_modes();
        let (lateral, vertical) = if situation.on_ground {
            (Lateral::Takeoff, Vertical::Takeoff)
        } else {
            if !situation.of.rules.go_around.stays_engaged {
                self.disengage();
            }
            (Lateral::GoAround, Vertical::GoAround)
        };
        self.select_lateral(lateral, state);
        self.select_vertical(vertical, state);
    }

    fn wheel(
        &mut self,
        clicks: i32,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
        if !self.director {
            return Err(Refusal::DirectorOff);
        }
        if self.vertical == Vertical::GoAround && situation.of.rules.go_around.is_one_mode {
            self.select_vertical(Vertical::Pitch, state);
            return Ok(());
        }
        let clicks = f64::from(clicks);
        self.flashing.reference = Some(Timer::new());
        let ranges = &situation.of.ranges;
        let reference = &mut self.reference;
        match (self.vertical, ranges.altitude_by_wheel) {
            (Vertical::Pitch, _) => {
                reference.pitch_deg = moved(ranges.pitch_deg, reference.pitch_deg, clicks);
            }
            (Vertical::Altitude, Some(wheel)) => {
                let begun_ft = reference.altitude_begun_ft;
                let about = Range {
                    least: begun_ft - wheel.most_ft,
                    greatest: begun_ft + wheel.most_ft,
                    step: wheel.step_ft,
                };
                reference.altitude_ft = moved(about, reference.altitude_ft, clicks);
            }
            (Vertical::VerticalSpeed, _) => {
                reference.vs_fpm = moved(ranges.vertical_speed_fpm, reference.vs_fpm, clicks);
            }
            // Nose up is slower. The speed is a whole number of what the crew reads it in.
            (Vertical::Airspeed | Vertical::Glide, _) => {
                let Range {
                    least,
                    greatest,
                    step,
                } = ranges.airspeed_kt;
                let turned = (round(reference.ias_kt / step) - clicks) * step;
                reference.ias_kt = turned.clamp(least, greatest);
            }
            _ => return Err(Refusal::NothingToAdjust),
        }
        Ok(())
    }

    /// Turns the knob of the bank that roll hold keeps. Where that becomes too little to keep the
    /// wings go level, and then there is none to change.
    fn turn_bank(&mut self, clicks: i32) -> Result<(), Refusal> {
        if !self.director {
            return Err(Refusal::DirectorOff);
        }
        let hold = self.of.get().banks.roll_hold;
        let bank = &mut self.reference.roll_deg;
        if self.lateral != Lateral::Roll || *bank == 0.0 {
            return Err(Refusal::NothingToAdjust);
        }
        let kept = (bank.abs() - f64::from(clicks)).max(0.0);
        *bank = held_bank(hold, kept * bank.signum());
        Ok(())
    }
}
