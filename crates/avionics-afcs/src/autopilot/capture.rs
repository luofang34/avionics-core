// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Armed modes becoming active.

use core::f64::consts::FRAC_PI_2;

use libm::{asin, cos, sin};

use avionics_base::earth::wrap_180;

use super::laws::{AirState, BANK_PER_DEG, ROLL_RATE_DPS, SLOWEST_KT, State};
use super::reversion::course_of;
use super::{Autopilot, Situation};
use crate::inputs::Guide;
use crate::installation::{CourseCapture, TurnBank};
use crate::modes::{FRONT_COURSE_WITHIN_DEG, HOLDS_WITHIN_FT, Lateral, Vertical};

/// Half of full scale: one dot.
const ONE_DOT: f64 = 0.5;
/// A glide slope or glidepath within this fraction of full scale is captured.
const PATH_CAPTURE: f64 = 0.12;
/// Slower than this the aircraft flies level as far as a capture goes, feet per minute.
const LEVEL_FPM: f64 = 200.0;
/// Within this the aircraft is at an altitude, feet.
pub(super) const THERE_FT: f64 = 20.0;
/// A mode that began at an altitude has left it, once so far away, feet. Assumed: farther than a
/// gust takes the aircraft back again.
const LEFT_FT: f64 = 30.0;
/// Seconds before reaching an altitude its capture starts.
const CAPTURE_LEAD_S: f64 = 10.0;
/// What an aircraft lags behind the bank it is commanded, seconds. Assumed: nothing tells it.
const BANK_LAG_S: f64 = 0.7;

impl Autopilot {
    /// The lateral mode the selected source gives. There is none without a signal, nor,
    /// from a receiver, without a position.
    pub(super) fn lateral_for_source(situation: &Situation<'_>, state: &State) -> Option<Lateral> {
        let course = situation.course.filter(|_| situation.is_guided())?;
        match course.guide {
            Guide::Gps => Some(Lateral::Gps),
            Guide::Vor => situation.may_receive().is_ok().then_some(Lateral::Vor),
            Guide::Localizer => {
                situation.may_receive().ok()?;
                localizer_course(state, course.course_deg)
            }
        }
    }

    /// The modes of the approach being flown that has a path of its own.
    pub(super) fn approach_path(situation: &Situation<'_>) -> Option<(Lateral, Vertical)> {
        let (guide, plan) = (situation.guide(), &situation.plan);
        let heard = situation.needle().is_some();
        if (heard && guide == Some(Guide::Localizer)) || plan.is_localizer_ahead {
            return Some((Lateral::Localizer, Vertical::Glideslope));
        }
        let guidance = plan.approach?;
        let given = guide == Some(Guide::Gps) && !plan.is_glidepath_lost;
        (given && guidance.has_glidepath()).then_some((Lateral::Gps, Vertical::Glidepath))
    }

    /// Captures the armed lateral mode when its course is near: within a dot, or where the turn
    /// onto it has to begin, if the installation has it captured there.
    pub(super) fn capture_lateral(&mut self, situation: &Situation<'_>, state: &State) {
        let Some(armed) = self.lateral_armed else {
            return;
        };
        if self.waits_for_arc(armed, situation) {
            return;
        }
        let Some(shown) = situation.course else {
            return;
        };
        if shown.guide != Guide::Gps && situation.may_receive().is_err() {
            return;
        }
        let mode = match (armed, shown.guide) {
            (Lateral::Gps, Guide::Gps) | (Lateral::Vor | Lateral::VorApproach, Guide::Vor) => armed,
            (Lateral::Localizer | Lateral::BackCourse, Guide::Localizer) => {
                let ahead = localizer_course(state, shown.course_deg);
                let by_key = situation.of.fitted.back_course_key;
                match self.localizer_to_capture(armed, ahead, by_key) {
                    Some(course) => course,
                    None => return,
                }
            }
            _ => return,
        };
        if self.lateral_armed.is_none() {
            return;
        }
        let course_deg = match mode {
            Lateral::BackCourse => shown.course_deg + 180.0,
            _ => shown.course_deg,
        };
        let is_ahead = situation.of.rules.course_capture == CourseCapture::Ahead;
        let turn = situation.of.banks.onto_course;
        let turn_room = shown
            .beside_nm
            .filter(|_| is_ahead)
            .is_some_and(|beside| beside.abs() < turn_width_nm(state, course_deg, turn));
        if within_a_dot(situation) || turn_room {
            self.capture_as_lateral(mode);
        }
    }

    /// The course of the localizer to capture, where `armed` waits for it and the heading leads onto
    /// the course `ahead`. None while it has to wait. `by_key` says that the back course has a key
    /// of its own, so that what is armed is what is meant. Otherwise the heading tells it.
    fn localizer_to_capture(
        &mut self,
        armed: Lateral,
        ahead: Option<Lateral>,
        by_key: bool,
    ) -> Option<Lateral> {
        if by_key {
            let leads = armed == Lateral::BackCourse || ahead == Some(armed);
            return leads.then_some(armed);
        }
        let course = ahead?;
        // With a glide slope armed only the front course can be meant.
        if self.path_armed == Some(Vertical::Glideslope) {
            self.lateral_armed = Some(Lateral::Localizer);
            return (course != Lateral::BackCourse).then_some(course);
        }
        // The side that is flown already has nothing left to wait for.
        self.lateral_armed = (course != self.lateral).then_some(course);
        Some(course)
    }

    /// Captures the armed glide slope, glidepath or descent when it is reached. The path of
    /// the approach comes first: it ends the descent that led to it.
    pub(super) fn capture_path(&mut self, situation: &Situation<'_>, state: &State) {
        let Some(air) = &state.air else { return };
        if let Some(path) = self
            .path_armed
            .filter(|path| self.meets_path(*path, situation))
        {
            self.path_armed = None;
            self.descent_armed = None;
            self.altitude_armed = None;
            self.capture_as_vertical(path);
            return;
        }
        if self.meets_descent(situation, air) {
            self.descent_armed = None;
            self.altitude_armed = None;
            self.capture_as_vertical(Vertical::Descent);
        }
    }

    /// The aircraft, on the course of the approach, reaches its `path`.
    fn meets_path(&self, path: Vertical, situation: &Situation<'_>) -> bool {
        let plan = &situation.plan;
        // A course the crew holds stops the sequence of the plan as well.
        let goes_on = !plan.is_suspended && !plan.is_course_held;
        let up = match path {
            Vertical::Glidepath if goes_on => plan.glidepath.map(|path| path.up),
            Vertical::Glideslope => situation.glide_slope().map(|slope| slope.up),
            _ => None,
        };
        course_of(path, situation) == Some(self.lateral)
            && situation.needle().is_some_and(|needle| needle.abs() < 1.0)
            && up.is_some_and(|up| up.abs() < PATH_CAPTURE)
    }

    /// The altitude the vertical mode is heading for, and the mode that captures it: with a
    /// descent flown or armed the first on the way down, its own or the selected one. Where
    /// both are the same it is the selected one. None while no altitude is selected.
    fn altitude_ahead(
        &self,
        situation: &Situation<'_>,
        altitude_ft: f64,
    ) -> Option<(Vertical, f64)> {
        let selected_ft = situation.selected.altitude_ft?;
        let selected = Some((Vertical::SelectedCapture, selected_ft));
        let Some(path) = situation.descent_path() else {
            return selected;
        };
        let target_ft = path.target_ft;
        let comes_first = target_ft > selected_ft;
        let ends_descent = comes_first
            && match self.vertical {
                Vertical::Descent => true,
                // The other modes may be climbing away from both.
                _ => self.awaits(path) && target_ft <= altitude_ft,
            };
        if ends_descent {
            Some((Vertical::DescentCapture, target_ft))
        } else {
            selected
        }
    }

    /// Arms the capture of the altitude the vertical mode is heading for, if to any.
    pub(super) fn arm_altitude(&mut self, situation: &Situation<'_>, state: &State) {
        if let Some(air) = state.air.as_ref().filter(|_| self.director)
            && self.vertical.seeks_altitude()
        {
            let ahead = self.altitude_ahead(situation, air.altitude_ft);
            self.altitude_armed = ahead.map(|(mode, _)| mode);
        }
    }

    /// Arms and captures the altitude the vertical mode is heading for.
    pub(super) fn capture_altitude(&mut self, situation: &Situation<'_>, state: &State) {
        let Some(air) = &state.air else { return };
        if self.vertical.captures() {
            self.level_off(situation, air, state);
            return;
        }
        if !self.vertical.seeks_altitude() {
            return;
        }
        self.arm_altitude(situation, state);
        let Some((mode, target)) = self.altitude_ahead(situation, air.altitude_ft) else {
            self.began_at_ft = None;
            return;
        };
        let away = target - air.altitude_ft;
        // A mode that the crew begins at the altitude is to leave it, so it is not held to it. One
        // that begins farther off may be there to reach it.
        self.began_at_ft = self
            .began_at_ft
            .filter(|began| away.abs() <= LEFT_FT && (target - began).abs() < THERE_FT);
        let closing_ft = (air.vs_fpm / 60.0 * CAPTURE_LEAD_S).abs();
        let approaching = away * air.vs_fpm > 0.0 && away.abs() <= closing_ft;
        let level = air.vs_fpm.abs() < LEVEL_FPM;
        let there = approaching || (level && away.abs() < THERE_FT);
        let leaving = level && self.began_at_ft.is_some();
        if there && !leaving {
            self.reference.altitude_ft = target;
            self.altitude_armed = Some(Vertical::Altitude);
            // The altitude of the descent is where it ends.
            if mode == Vertical::DescentCapture {
                self.reach_end(situation);
            }
            self.capture_as_vertical(mode);
        }
    }

    /// Goes from the capture of an altitude to holding it.
    fn level_off(&mut self, situation: &Situation<'_>, air: &AirState, state: &State) {
        let target = self.reference.altitude_ft;
        // Another altitude selected meanwhile is a new one to look for.
        let selected_ft = situation.selected.altitude_ft;
        if self.vertical == Vertical::SelectedCapture && selected_ft != Some(target) {
            self.select_vertical(Vertical::Pitch, state);
            self.began_at_ft = None;
            self.arm_altitude(situation, state);
            return;
        }
        if self.vertical == Vertical::DescentCapture && self.has_end_changed(situation) {
            self.select_vertical(Vertical::Pitch, state);
            self.began_at_ft = None;
            self.arm_changed_descent(situation);
            self.arm_altitude(situation, state);
            return;
        }
        if (target - air.altitude_ft).abs() <= HOLDS_WITHIN_FT {
            self.altitude_armed = None;
            self.reference.altitude_begun_ft = target;
            if self.vertical == Vertical::DescentCapture {
                self.arm_next_descent(situation);
            }
            self.capture_as_vertical(Vertical::Altitude);
            self.hand.has_levelled = situation.servos.is_steered;
        }
    }
}

/// The course of a localizer the present heading leads onto; none without a heading.
fn localizer_course(state: &State, front_deg: f64) -> Option<Lateral> {
    let off = wrap_180(state.heading_deg? - front_deg).abs();
    Some(if off <= FRONT_COURSE_WITHIN_DEG {
        Lateral::Localizer
    } else {
        Lateral::BackCourse
    })
}

/// The course is less than a dot away.
pub(super) fn within_a_dot(situation: &Situation<'_>) -> bool {
    let needle = situation.needle();
    // For a heading there is nothing to wait for.
    situation.is_on_heading() || needle.is_some_and(|needle| needle.abs() < ONE_DOT)
}

/// Distance from a course at which the turn onto it has to begin, nautical miles, so that the
/// aircraft comes out of it on the course: the way it is carried toward the course while the
/// bank comes about, in the turn itself, and while the law takes the bank off again.
fn turn_width_nm(state: &State, course_deg: f64, turn_bank: TurnBank) -> f64 {
    let Some(track) = state.track_deg.or(state.heading_deg) else {
        return 0.0;
    };
    let to_turn = wrap_180(course_deg - track);
    let turn = to_turn.abs().to_radians();
    let speed_kt = state.speed_kt();
    let closing_kt = speed_kt * sin(turn);
    // The turn is a circle in the air, and the wind carries it along. Without the heading and
    // the speed through the air there is no telling the wind.
    let (tas_kt, from) = match (&state.air, state.heading_deg) {
        (Some(air), Some(heading)) => (
            air.tas_kt.max(SLOWEST_KT),
            (wrap_180(course_deg - heading) * 1.0_f64.copysign(to_turn)).to_radians(),
        ),
        _ => (speed_kt, turn),
    };
    let drift_kt = closing_kt - tas_kt * sin(from);
    // It ends heading into the wind by as much as holds the course.
    let to = asin((-drift_kt / tas_kt).clamp(-1.0, 1.0));
    // An aircraft that flies away from where the course leads has to come round to it first.
    let from = from.min(FRAC_PI_2);
    if from <= to {
        return 0.0;
    }
    let rate = turn_bank.rate_dps(state.true_airspeed_kt()).to_radians();
    let turning_s = (from - to) / rate;
    let circle_kt_s = tas_kt / rate * (cos(to) - cos(from));
    // The bank comes about evenly, so half of that time is lost, and the aircraft lags behind.
    let bank_deg = turn_bank.bank_deg(state.true_airspeed_kt());
    let missing_deg = (bank_deg.copysign(to_turn) - state.roll_deg).abs();
    let banking_s = missing_deg / ROLL_RATE_DPS / 2.0 + BANK_LAG_S;
    // The law takes the bank off over the last degrees, in proportion to them.
    let last = (bank_deg / BANK_PER_DEG).to_radians().min(turn);
    let levelling_s = last * last / 2.0 / rate;
    let kt_s = circle_kt_s + drift_kt * turning_s + closing_kt * banking_s + speed_kt * levelling_s;
    kt_s / 3_600.0
}
