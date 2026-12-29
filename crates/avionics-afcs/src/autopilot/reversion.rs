// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Modes ending because what they follow has gone.
//!
//! Every mode, active or armed, lives as long as its source. An active one that loses it
//! gives way to the default of its axis: roll hold, wings level, or pitch hold at the last
//! pitch. An armed one is armed no longer. The annunciation of what was lost flashes until
//! the pilot answers.

use avionics_base::step::Timer;

use super::laws::State;
use super::modes::within;
use super::{Autopilot, Situation, descent};
use crate::inputs::Guide;
use crate::keys::Key;
use crate::modes::{Lateral, Vertical};

impl Autopilot {
    /// Ends every mode whose source has gone.
    pub(super) fn check_modes(&mut self, situation: &Situation<'_>, state: &State) {
        self.arm_switched_localizer(situation);
        // What is armed first: where both are lost the active mode is the one to be told of.
        self.check_armed(situation, state);
        if !self.lateral_holds(situation, state) {
            self.lose_lateral(situation);
        }
        if !self.vertical_holds(situation, state) {
            self.lose_vertical(situation, state);
        }
        self.keep_to_courses(situation, state);
    }

    /// Ends the path whose course is no longer flown.
    pub(super) fn keep_to_courses(&mut self, situation: &Situation<'_>, state: &State) {
        if !self.on_its_course(situation) {
            self.lose_vertical(situation, state);
        }
        self.drop_stray(situation);
    }

    /// When the navigation source changes itself to the localizer of the approach, the
    /// satellite course is followed on until the localizer is captured. One only armed gives
    /// way to the localizer at once.
    fn arm_switched_localizer(&mut self, situation: &Situation<'_>) {
        let switched = situation.plan.has_changed_to_localizer;
        let answered = core::mem::replace(&mut self.switch_answered, switched);
        let now = switched && !answered;
        let flown = self.lateral == Lateral::Gps && self.lateral_armed.is_none();
        if now && (flown || self.lateral_armed == Some(Lateral::Gps)) {
            self.lateral_armed = Some(Lateral::Localizer);
        }
    }

    fn lateral_holds(&self, situation: &Situation<'_>, state: &State) -> bool {
        let plan = &situation.plan;
        match self.lateral {
            Lateral::Heading => state.heading_deg.is_some(),
            Lateral::Track => state.track_deg.is_some(),
            Lateral::Gps => {
                // On the final approach only the localizer may lead to the runway.
                let waits = plan.has_changed_to_localizer && !plan.is_past_final_fix;
                situation.has_steering() && (situation.guide() == Some(Guide::Gps) || waits)
            }
            Lateral::Vor | Lateral::VorApproach => received(situation, Guide::Vor),
            Lateral::Localizer | Lateral::BackCourse => received(situation, Guide::Localizer),
            Lateral::Roll | Lateral::Level | Lateral::Takeoff | Lateral::GoAround => true,
        }
    }

    fn vertical_holds(&self, situation: &Situation<'_>, state: &State) -> bool {
        if state.air.is_none() && !self.vertical.flies_without_air_data() {
            return false;
        }
        match self.vertical {
            Vertical::Glidepath => situation.plan.glidepath.is_some(),
            Vertical::Glideslope => situation.glide_slope().is_some(),
            Vertical::Descent => state
                .air
                .as_ref()
                .is_some_and(|air| self.follows_descent(situation, air)),
            _ => true,
        }
    }

    /// Disarms what has lost its source.
    fn check_armed(&mut self, situation: &Situation<'_>, state: &State) {
        let lateral = self.lateral_armed;
        self.lateral_armed = lateral.filter(|mode| may_wait(*mode, situation));
        if let Some(lost) = lateral.filter(|_| self.lateral_armed.is_none()) {
            self.flashing.lost_lateral = Some((lost, Timer::new()));
        }
        let has_air = state.air.is_some();
        let given = Self::approach_path(situation).map(|(_, path)| path);
        let path = self.path_armed;
        self.path_armed = path.filter(|_| has_air && path == given);
        let descent = self.descent_armed;
        self.descent_armed = descent.filter(|_| has_air && descent::is_ahead(situation));
        let descent = descent.map(|_| Vertical::Descent);
        for (mode, waits) in [
            (descent, self.descent_armed.is_some()),
            (path, self.path_armed.is_some()),
        ] {
            if let Some(lost) = mode.filter(|_| !waits) {
                self.flashing.lost_vertical = Some((lost, Timer::new()));
            }
        }
        if !has_air {
            self.altitude_armed = None;
        }
    }

    /// Rolls the wings level because the lateral mode has nothing to follow any more.
    fn lose_lateral(&mut self, situation: &Situation<'_>) {
        let lost = self.lateral;
        self.flashing.lost_lateral = Some((lost, Timer::new()));
        self.flashing.lateral = None;
        self.lateral = Lateral::Roll;
        self.reference.roll_deg = 0.0;
        // The station may come back; the rest is chosen anew.
        if !situation.of.rules.radial_ends_with_signal {
            self.arm_radial(lost, situation);
        }
    }

    /// Arms `mode` again where it followed a radial.
    fn arm_radial(&mut self, mode: Lateral, situation: &Situation<'_>) {
        if mode.follows_radial() && may_wait(mode, situation) {
            self.lateral_armed = Some(mode);
        }
    }

    /// Holds the pitch because the vertical mode has nothing to follow any more.
    fn lose_vertical(&mut self, situation: &Situation<'_>, state: &State) {
        let lost = self.vertical;
        self.flashing.lost_vertical = Some((lost, Timer::new()));
        self.flashing.vertical = None;
        self.vertical = Vertical::Pitch;
        self.reference.pitch_deg = within(situation.of.ranges.pitch_deg, state.pitch_deg);
        self.altitude_armed = state.air.map(|_| Vertical::SelectedCapture);
        if lost == Vertical::Descent && state.air.is_some() && descent::is_ahead(situation) {
            if self.descent_ends_with_display(situation) {
                self.interrupt_descent();
            } else {
                self.arm_lost_descent();
            }
        }
    }

    /// Ends the flashing of the lost mode that `key` selects, and tells whether there was one.
    pub(super) fn answer_loss(&mut self, key: Key) -> bool {
        let flashing = &mut self.flashing;
        let lateral = flashing
            .lost_lateral
            .take_if(|(mode, _)| mode.is_chosen_by(key));
        let vertical = flashing
            .lost_vertical
            .take_if(|(mode, _)| mode.is_chosen_by(key));
        lateral.is_some() || vertical.is_some()
    }

    /// The vertical mode has the lateral mode it is flown with.
    pub(super) fn on_its_course(&self, situation: &Situation<'_>) -> bool {
        course_of(self.vertical, situation).is_none_or(|course| self.lateral == course)
    }

    /// A path is flown only along its course: without that it is not armed either. The path
    /// of an approach may wait together with its course; a descent needs its own flown.
    pub(super) fn drop_stray(&mut self, situation: &Situation<'_>) {
        let (active, armed) = (self.lateral, self.lateral_armed);
        self.path_armed = self.path_armed.filter(|path| {
            course_of(*path, situation)
                .is_none_or(|course| active == course || armed == Some(course))
        });
        let along = course_of(Vertical::Descent, situation).is_none_or(|course| active == course);
        self.descent_armed = self.descent_armed.filter(|_| along);
    }

    /// The crew chose another source than the one before, which was the plan if `from_plan`. What
    /// followed the old one ends, but an approach armed on the satellite course goes on waiting
    /// for its localizer.
    pub(super) fn source_chosen(&mut self, from_plan: bool, situation: &Situation<'_>) {
        let Some(state) = situation.state().filter(|_| self.director) else {
            return;
        };
        let ahead = |mode: &Lateral| from_plan && mode.follows_localizer();
        if let Some(lost) = self.lateral_armed.filter(|mode| !ahead(mode)) {
            self.lateral_armed = None;
            self.flashing.lost_lateral = Some((lost, Timer::new()));
        }
        self.check_armed(situation, &state);
        if self.lateral.navigates() {
            self.lose_lateral(situation);
            self.lateral_armed = self.lateral_armed.filter(ahead);
        }
        self.keep_to_courses(situation, &state);
    }

    /// The controller leads to the final course from now on. An approach that is flown ends where
    /// the installation has it so: the aircraft does not turn to where the plan leads now. One that
    /// is only armed goes on waiting.
    pub(super) fn vectors_begin(&mut self, situation: &Situation<'_>) {
        let ends = self.director && situation.of.rules.approach_ends_with_vectors;
        let Some(state) = situation.state().filter(|_| ends) else {
            return;
        };
        let flown = Some(self.vertical).filter(|path| path.is_approach_path());
        let path = self.path_armed.or(flown);
        let by_path = path.and_then(|path| course_of(path, situation));
        if [by_path, self.approach_course].contains(&Some(self.lateral)) {
            let armed = self.lateral_armed;
            self.lose_lateral(situation);
            self.lateral_armed = armed;
            self.keep_to_courses(situation, &state);
            self.forget_approach_left();
        }
    }

    /// The receiver being followed is tuned to another station.
    pub(super) fn station_tuned(&mut self, situation: &Situation<'_>) {
        let Some(state) = situation.state() else {
            return;
        };
        let followed = self.lateral;
        if followed.navigates() && followed != Lateral::Gps {
            self.lose_lateral(situation);
            self.arm_radial(followed, situation);
            self.keep_to_courses(situation, &state);
        }
    }
}

/// The selected receiver gives a signal of `guide` that may be flown.
fn received(situation: &Situation<'_>, guide: Guide) -> bool {
    let is_received = situation.guide() == Some(guide) && situation.needle().is_some();
    situation.may_receive().is_ok() && is_received
}

/// `mode` may be armed: the source it is to follow is there, or comes by itself.
fn may_wait(mode: Lateral, situation: &Situation<'_>) -> bool {
    let guide = situation.guide();
    match mode {
        Lateral::Gps => guide == Some(Guide::Gps) && situation.has_steering(),
        // A station may be out of reach for a while.
        Lateral::Vor | Lateral::VorApproach => guide == Some(Guide::Vor),
        Lateral::Localizer => {
            received(situation, Guide::Localizer)
                || (situation.may_receive().is_ok() && situation.plan.is_localizer_ahead)
        }
        Lateral::BackCourse => received(situation, Guide::Localizer),
        _ => false,
    }
}

/// The lateral mode that `path` is flown with, where it needs one.
pub(super) fn course_of(path: Vertical, situation: &Situation<'_>) -> Option<Lateral> {
    match path {
        Vertical::Glideslope => Some(Lateral::Localizer),
        Vertical::Glidepath => Some(Lateral::Gps),
        Vertical::Descent => descent::course(situation),
        _ => None,
    }
}
