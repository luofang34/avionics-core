// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The keys of the mode controller.

use avionics_base::step::Timer;
use serde::{Deserialize, Serialize};

use super::capture::within_a_dot;
use super::laws::State;
use super::modes::held_bank;
use super::{Afcs, ArmedDescent, Disconnect, Guide, Lateral, Refusal, Situation, Vertical};

/// Farthest the wheel moves altitude hold from where it began, feet.
const ALTITUDE_TRIM_FT: f64 = 200.0;
/// Limits of the vertical speed reference, feet per minute.
const VS_LIMIT_FPM: f64 = 2_000.0;

/// A key of the mode controller, or a button on the yoke.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AfcsKey {
    /// Engages or disengages the autopilot.
    Autopilot,
    /// Turns the flight director on or off.
    Director,
    /// Levels the aircraft.
    Level,
    /// Heading select.
    Heading,
    /// Track select.
    Track,
    /// Navigation.
    Nav,
    /// Approach.
    Approach,
    /// Altitude hold.
    Altitude,
    /// Vertical speed.
    VerticalSpeed,
    /// Indicated airspeed.
    Airspeed,
    /// Vertical navigation.
    VerticalNav,
    /// The nose up/down wheel, in clicks, nose up positive.
    Wheel(i32),
    /// The knob of roll hold's bank reference, in clicks. To the right, positive, the bank
    /// becomes less, whichever side it is to.
    Bank(i32),
    /// The yaw damper.
    YawDamper,
    /// Takeoff or go-around.
    TakeoffGoAround,
    /// The disconnect button on the yoke.
    Disconnect,
    /// Turns envelope protection on or off.
    Protection,
    /// A touch on the alert of a disconnection, which silences it and does nothing else.
    Acknowledge,
}

impl AfcsKey {
    /// The key asks for something that air data are needed for.
    const fn needs_air_data(self) -> bool {
        matches!(
            self,
            Self::Autopilot
                | Self::Level
                | Self::Altitude
                | Self::VerticalSpeed
                | Self::Airspeed
                | Self::VerticalNav
        )
    }

    /// The installation has what the key asks for.
    const fn installed(self, situation: &Situation<'_>) -> bool {
        let fit = situation.limits.fit;
        match self {
            Self::YawDamper => fit.yaw_damper,
            Self::Level => fit.level_key,
            Self::Track => fit.track_mode,
            Self::TakeoffGoAround => fit.takeoff_mode || !situation.on_ground,
            _ => true,
        }
    }
}

impl Afcs {
    /// Does what pressing `key` does, or tells why it cannot. The caller keeps what the
    /// director was when it cannot.
    pub fn press(&mut self, key: AfcsKey, situation: &Situation<'_>) -> Result<(), Refusal> {
        // The breaker takes the keys with the servos, and the alert of that is silenced on the
        // display alone (190-02472-00, "AFCS Aural Alert").
        let heard = !situation.servos.unpowered;
        match key {
            AfcsKey::Protection => self.protection.enabled = !self.protection.enabled,
            AfcsKey::Disconnect if !heard => {}
            AfcsKey::Disconnect if self.engaged || self.yaw_damper => self.disconnect_by_hand(),
            AfcsKey::Disconnect | AfcsKey::Acknowledge => self.acknowledge(),
            // Who silences the alert of the disconnection does not ask for the autopilot too.
            AfcsKey::Autopilot if heard && self.disconnect.is_some() => self.acknowledge(),
            _ => {
                // A key that answers an alert has done something, even where it can do no more:
                // that of a mode that lost its source, and the autopilot's own after the yaw
                // damper was disconnected.
                let answers = self.answer_loss(key);
                let alerted = self.yaw_disconnect.is_some();
                let done = self.press_with_attitude(key, situation);
                let silences = heard && key == AfcsKey::Autopilot && alerted && done.is_err();
                if silences {
                    self.acknowledge();
                }
                if !answers && !silences {
                    return done;
                }
            }
        }
        Ok(())
    }

    /// The keys of the director and the autopilot, which can do nothing without an attitude.
    fn press_with_attitude(
        &mut self,
        key: AfcsKey,
        situation: &Situation<'_>,
    ) -> Result<(), Refusal> {
        let state = situation.state().ok_or(Refusal::NoAttitude)?;
        if state.air.is_none() && key.needs_air_data() {
            return Err(Refusal::NoAirData);
        }
        if !key.installed(situation) {
            return Err(Refusal::NotFitted);
        }
        match key {
            AfcsKey::Autopilot if self.engaged => self.disengage(),
            AfcsKey::Autopilot => self.engage(situation, &state)?,
            AfcsKey::Director => self.toggle_director(&state)?,
            AfcsKey::YawDamper => {
                self.yaw_disconnect = self.yaw_damper.then_some(Disconnect::Manual(Timer::new()));
                self.yaw_damper = !self.yaw_damper;
            }
            AfcsKey::Level => self.level(situation, &state)?,
            AfcsKey::TakeoffGoAround => self.takeoff_go_around(situation, &state),
            AfcsKey::Heading => self.toggle_lateral(Lateral::Heading, situation, &state)?,
            AfcsKey::Track => self.toggle_lateral(Lateral::Track, situation, &state)?,
            AfcsKey::Nav => self.navigate(situation, &state)?,
            AfcsKey::Approach => self.approach(situation, &state)?,
            AfcsKey::Altitude => self.toggle_vertical(Vertical::Altitude, &state),
            AfcsKey::VerticalSpeed => self.toggle_vertical(Vertical::VerticalSpeed, &state),
            AfcsKey::Airspeed => {
                self.toggle_vertical(Vertical::Airspeed, &state);
                // Before the takeoff the only speed worth holding is the one to climb at.
                if self.vertical == Vertical::Airspeed && situation.stands {
                    self.reference.ias_kt = situation.limits.climb_kt;
                }
            }
            AfcsKey::VerticalNav => self.descend(situation, &state)?,
            AfcsKey::Wheel(clicks) => self.wheel(clicks, situation)?,
            AfcsKey::Bank(clicks) => self.turn_bank(clicks)?,
            AfcsKey::Protection | AfcsKey::Disconnect | AfcsKey::Acknowledge => {}
        }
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
        if !servos.available || servos.disconnect_held {
            return Err(Refusal::ServosNotReady);
        }
        if self.testing {
            return Err(Refusal::TestRuns);
        }
        if !state.is_within(situation.limits) {
            return Err(Refusal::TooSteep);
        }
        self.turn_on(state);
        self.engaged = true;
        self.yaw_damper = situation.limits.fit.yaw_damper;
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
        if self.vertical == Vertical::Profile {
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
        if situation.course.guide != Guide::Gps {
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
        if !situation.course.is_guided() {
            return Err(Refusal::NoGuidance);
        }
        if lateral == Lateral::Localizer {
            situation.may_receive()?;
        } else if situation.ground_speed_kt.is_none() {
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
            if !situation.limits.fit.flies_go_around {
                self.disengage();
            }
            (Lateral::GoAround, Vertical::GoAround)
        };
        self.select_lateral(lateral, state);
        self.select_vertical(vertical, state);
    }

    fn wheel(&mut self, clicks: i32, situation: &Situation<'_>) -> Result<(), Refusal> {
        if !self.director {
            return Err(Refusal::DirectorOff);
        }
        let clicks = f64::from(clicks);
        self.flashing.reference = Some(Timer::new());
        let limits = situation.limits;
        let reference = &mut self.reference;
        match self.vertical {
            Vertical::Pitch => {
                let turned = reference.pitch_deg + clicks * 0.5;
                reference.pitch_deg = turned.clamp(limits.pitch_deg[0], limits.pitch_deg[1]);
            }
            Vertical::Altitude => {
                let begun = reference.altitude_begun_ft;
                let turned = reference.altitude_ft + clicks * 10.0;
                reference.altitude_ft =
                    turned.clamp(begun - ALTITUDE_TRIM_FT, begun + ALTITUDE_TRIM_FT);
            }
            Vertical::VerticalSpeed => {
                let turned = reference.vs_fpm + clicks * 100.0;
                reference.vs_fpm = turned.clamp(-VS_LIMIT_FPM, VS_LIMIT_FPM);
            }
            // Nose up is slower.
            Vertical::Airspeed | Vertical::Glide => {
                let turned = situation.speed_unit.stepped_kt(reference.ias_kt, -clicks);
                reference.ias_kt = turned.clamp(limits.speed_kt[0], limits.speed_kt[1]);
            }
            _ => return Err(Refusal::NothingToAdjust),
        }
        Ok(())
    }

    /// Turns the knob of the bank that roll hold keeps. Less than six degrees is no bank to
    /// keep: the wings go level, and then there is none to change.
    fn turn_bank(&mut self, clicks: i32) -> Result<(), Refusal> {
        if !self.director {
            return Err(Refusal::DirectorOff);
        }
        let bank = &mut self.reference.roll_deg;
        if self.lateral != Lateral::Roll || *bank == 0.0 {
            return Err(Refusal::NothingToAdjust);
        }
        let kept = (bank.abs() - f64::from(clicks)).max(0.0);
        *bank = held_bank(kept * bank.signum());
        Ok(())
    }
}
