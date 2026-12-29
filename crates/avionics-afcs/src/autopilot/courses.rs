// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The keys that choose a course to follow, and the path of an approach along it.

use avionics_base::step::Timer;

use super::capture::within_a_dot;
use super::laws::State;
use super::{Autopilot, Situation};
use crate::inputs::Guide;
use crate::keys::{Key, Refusal};
use crate::modes::{Lateral, Vertical};

impl Autopilot {
    pub(super) fn navigate(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
        // The first press gives up the path of the approach and keeps its course.
        if self.on_approach_path() {
            self.leave_approach_path(state);
            return Ok(());
        }
        // A radial that the approach key follows more closely goes on as any other.
        if self.is_on(Lateral::VorApproach) {
            self.follow_radial(Lateral::Vor, state);
            return Ok(());
        }
        // With a key for the back course this one means the front course.
        let has_back = situation.of.fitted.back_course_key && self.is_on(Lateral::BackCourse);
        if has_back && !self.is_on(Lateral::Localizer) {
            return self.arm_course(Key::Navigation, situation, state);
        }
        // The next one takes off the course: first the one armed, then the one flown.
        if self.lateral_armed.take().is_none() {
            if self.lateral.navigates() {
                self.select_lateral(Lateral::Roll, state);
            } else {
                return self.arm_course(Key::Navigation, situation, state);
            }
        }
        self.leave_paths(situation, state);
        Ok(())
    }

    /// The key for the back course alone. A front course that is armed meanwhile is given up first,
    /// and so is the glide slope, which belongs to that.
    pub(super) fn fly_back_course(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
        let is_flown = self.lateral == Lateral::BackCourse;
        let is_armed = self.lateral_armed == Some(Lateral::BackCourse);
        if is_armed || (is_flown && self.lateral_armed.is_some()) {
            self.lateral_armed = None;
        } else if is_flown {
            self.select_lateral(Lateral::Roll, state);
        } else {
            self.arm_course(Key::BackCourse, situation, state)?;
            self.leave_approach_path(state);
        }
        self.leave_paths(situation, state);
        Ok(())
    }

    /// The mode in which `key` follows the selected source. None where that does not guide to it.
    fn course_for(key: Key, situation: &Situation<'_>, state: &State) -> Option<Lateral> {
        let fitted = &situation.of.fitted;
        let mode = Self::lateral_for_source(situation, state)?;
        match (key, mode) {
            (Key::BackCourse, _) => mode.follows_localizer().then_some(Lateral::BackCourse),
            (Key::Approach, Lateral::Vor) if fitted.vor_approach => Some(Lateral::VorApproach),
            (_, Lateral::BackCourse) if fitted.back_course_key => Some(Lateral::Localizer),
            _ => Some(mode),
        }
    }

    /// The mode `course` is flown or armed.
    fn is_on(&self, course: Lateral) -> bool {
        self.lateral == course || self.lateral_armed == Some(course)
    }

    /// Follows the radial that is flown or armed by `mode`. There is nothing to wait for that is
    /// not waited for already.
    fn follow_radial(&mut self, mode: Lateral, state: &State) {
        if self.lateral.follows_radial() {
            self.select_lateral(mode, state);
        } else {
            self.lateral_armed = Some(mode);
            self.flashing.lost_lateral = None;
        }
    }

    /// Arms the course of the selected source for `key`, or flies it where it is near.
    fn arm_course(
        &mut self,
        key: Key,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
        if situation.guide() != Some(Guide::Gps) {
            situation.may_receive()?;
        }
        let mode = Self::course_for(key, situation, state).ok_or(Refusal::NoGuidance)?;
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

    pub(super) fn approach(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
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
        } else if self.lateral_armed == Some(Lateral::BackCourse) {
            self.lateral_armed = None;
        }
        // The localizer may have been captured at once, and no descent goes along it.
        self.leave_paths(situation, state);
        Ok(())
    }

    /// Flies an approach without a path by its course, and leaves it at the next press. A course
    /// that another key has chosen is flown already, and stays, but a radial is followed more
    /// closely from now on where the installation has that.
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
        if situation.of.fitted.vor_approach && self.is_on(Lateral::Vor) {
            self.follow_radial(Lateral::VorApproach, state);
            self.approach_course = Some(Lateral::VorApproach);
            return Ok(());
        }
        if self.lateral.navigates() || self.lateral_armed.is_some() {
            return Err(Refusal::NoPath);
        }
        self.arm_course(Key::Approach, situation, state)?;
        self.approach_course = self.lateral_armed.or(Some(self.lateral));
        Ok(())
    }

    /// The glide slope or glidepath of an approach is being flown or waited for.
    const fn on_approach_path(&self) -> bool {
        self.path_armed.is_some() || self.vertical.is_approach_path()
    }

    /// Leaves the paths whose course the crew has just given up. The pitch is held then; it
    /// flashes, as nobody asked for it.
    pub(super) fn leave_paths(&mut self, situation: &Situation<'_>, state: &State) {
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

    /// The course that the approach key has chosen is that key's only as long as it is flown or
    /// armed.
    pub(super) fn forget_approach_left(&mut self) {
        self.approach_course = self.approach_course.filter(|course| self.is_on(*course));
    }
}
