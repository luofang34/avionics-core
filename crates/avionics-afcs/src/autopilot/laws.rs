// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The laws that turn the active modes into a pitch and a bank.

use avionics_base::earth::{FEET_PER_NM, wrap_180, wrap_360};
use avionics_base::legs::{Side, turn_bank_deg};
use libm::{asin, exp, tan};
use serde::{Deserialize, Serialize};

use super::turns::Settled;
use super::{Autopilot, Situation};
use crate::demand::Commands;
use crate::inputs::{Given, Steering};
use crate::installation::{BankLimits, CheckedInstallation, SteepestAttitude};
use crate::modes::{Lateral, Vertical};
use crate::shown::SetBack;

/// Bank per degree of heading or track error.
pub(super) const BANK_PER_DEG: f64 = 1.2;
/// Steepest angle a course is intercepted at, degrees.
const MAX_INTERCEPT_DEG: f64 = 45.0;
/// A turn to a published side does not go round for a heading this near on the other,
/// degrees.
const NEARLY_ROUND_DEG: f64 = 45.0;
/// Time constant of closing on a course, seconds.
const COURSE_TAU_S: f64 = 22.0;
/// So many times as much counts a distance beside a radial on an approach, which is closed on in as
/// much less time. Basis: assumed. The guide 190-02177-03_b has more sensitivity there than on
/// another radial, in section 7.4, and no figure.
const CLOSER_ON_APPROACH: f64 = 1.5;
/// Time constant of finding what the track has to differ from the course of a localizer by,
/// seconds.
const TRIM_TAU_S: f64 = 2.0 * COURSE_TAU_S;
/// The most it is trimmed by, degrees: as much as a course published long ago is off.
const MOST_TRIM_DEG: f64 = 10.0;
/// So near the antenna the least error in its distance changes what a deviation means,
/// nautical miles.
const NEAR_ANTENNA_NM: f64 = 0.5;
/// Time constant of closing on a height or a path, seconds.
const HEIGHT_TAU_S: f64 = 8.0;
/// Time constant of closing on an airspeed, seconds.
const SPEED_TAU_S: f64 = 8.0;
/// Greatest vertical speed altitude hold uses, feet per minute.
const HOLD_LIMIT_FPM: f64 = 500.0;
/// Greatest correction about a glide slope or descent, feet per minute.
const PATH_LIMIT_FPM: f64 = 500.0;
/// Pitch that changes speed by a knot per second, degrees.
const PITCH_PER_KT_S: f64 = 3.0;
/// Fastest change of the bank command, degrees per second.
pub(super) const ROLL_RATE_DPS: f64 = 6.0;
/// A bank that is commanded now has come about on average this much later, seconds.
pub const BANKED_IN_S: f64 = 2.5;
/// Fastest change of the pitch command, degrees per second.
const PITCH_RATE_DPS: f64 = 2.5;
/// Time constant of the angle between the pitch and the flight path, seconds.
const INCIDENCE_TAU_S: f64 = 2.0;
/// Time constant of the pitch airspeed hold works about, seconds.
const PITCH_TAU_S: f64 = 1.5;
/// Feet per minute in a knot.
const FPM_PER_KT: f64 = FEET_PER_NM / 60.0;
/// Speed the laws go by when neither the air data nor the position gives one, knots.
const ASSUMED_SPEED_KT: f64 = 100.0;
/// Slower than this the laws no longer grow more sensitive, knots.
pub(super) const SLOWEST_KT: f64 = 40.0;
/// Full-scale deviation of a glide slope, degrees.
const GLIDE_SLOPE_FULL_DEG: f64 = 0.7;
/// Distance assumed to a glide slope's transmitter when none is known, nautical miles.
const ASSUMED_SLOPE_NM: f64 = 4.0;
/// Angle assumed of a glide slope when no approach in the plan has one, degrees. The law needs
/// a figure for the sink it begins with; the signal corrects it.
const ASSUMED_SLOPE_DEG: f64 = 3.0;

/// What the laws read.
#[derive(Debug, Clone, Copy)]
pub(super) struct State {
    pub(super) pitch_deg: f64,
    pub(super) roll_deg: f64,
    pub(super) heading_deg: Option<f64>,
    pub(super) track_deg: Option<f64>,
    pub(super) ground_speed_kt: Option<f64>,
    /// What the air data add; the attitude alone is enough to hold itself.
    pub(super) air: Option<AirState>,
}

/// What the laws read from the air data.
#[derive(Debug, Clone, Copy)]
pub(super) struct AirState {
    pub(super) ias_kt: f64,
    /// The same to a whole number of what the pilot reads it in.
    pub(super) whole_ias_kt: f64,
    /// The true airspeed, or the indicated one while that is not known.
    pub(super) tas_kt: f64,
    pub(super) accel_kt_s: f64,
    pub(super) vs_fpm: f64,
    pub(super) altitude_ft: f64,
}

impl State {
    /// Speed over the ground, or through the air while the position is not known.
    pub(super) fn speed_kt(&self) -> f64 {
        let through_air = self.air.map(|air| air.tas_kt);
        self.ground_speed_kt
            .or(through_air)
            .unwrap_or(ASSUMED_SPEED_KT)
            .max(SLOWEST_KT)
    }

    /// The attitude is one the servos take the controls in.
    pub(super) const fn is_within(&self, steepest: &SteepestAttitude) -> bool {
        self.pitch_deg.abs() <= steepest.pitch_deg && self.roll_deg.abs() <= steepest.bank_deg
    }

    /// The true airspeed, or the speed over the ground while the air data do not give one.
    pub(super) fn true_airspeed_kt(&self) -> f64 {
        self.air.map_or(self.speed_kt(), |air| air.tas_kt)
    }
}

/// The steepest bank a plan is followed at, degrees, at `true_airspeed_kt`. The director goes no
/// farther, so a deck plans the turns of its plan from this. `steers_by_bank` says that the
/// navigator of the plan [does so itself](crate::inputs::Plan::steers_by_bank).
#[must_use]
pub fn plan_bank_deg(true_airspeed_kt: f64, steers_by_bank: bool, banks: &BankLimits) -> f64 {
    let by_navigator = banks.by_navigator_deg.filter(|_| steers_by_bank);
    let most_deg = by_navigator.unwrap_or_else(|| banks.onto_course.bank_deg(true_airspeed_kt));
    most_deg.min(banks.greatest_deg)
}

/// Share of a step of `dt_s` a filter of time constant `tau_s` takes.
fn blend(dt_s: f64, tau_s: f64) -> f64 {
    1.0 - exp(-dt_s.max(0.0) / tau_s)
}

impl AirState {
    /// Angle of climb of `vs_fpm` at the present speed, degrees.
    fn climb_deg(&self, vs_fpm: f64) -> f64 {
        let along = self.tas_kt.max(SLOWEST_KT) * FPM_PER_KT;
        asin((vs_fpm / along).clamp(-0.5, 0.5)).to_degrees()
    }
}

/// Quantities the laws carry from step to step.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub(super) struct Laws {
    incidence_deg: Option<f64>,
    pitch_deg: Option<f64>,
    last: Option<Commands>,
    beam: Option<Beam>,
    /// The course that is followed, once the aircraft has come onto it.
    pub(super) settled: Option<Settled>,
}

/// The line of a localizer as it is flown: along the front course, or the other way.
#[derive(Debug, Clone, Copy)]
struct Line {
    /// Its course, degrees magnetic.
    course_deg: f64,
    /// Distance off it, nautical miles, right positive. None without a signal.
    across_nm: Option<f64>,
    /// Distance to the antenna, nautical miles, where it is known.
    antenna_nm: Option<f64>,
}

/// The localizer that is followed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Beam {
    /// The course flown along it, degrees magnetic.
    course_deg: f64,
    /// Distance off it, nautical miles, right positive.
    across_nm: f64,
    /// What the track differs from the course by to stay on it, degrees. The course is
    /// published with the variation of another year, and the attitude has an error of its own.
    trim_deg: f64,
}

impl Laws {
    /// Forgets the last commands while the director is off, and keeps the averages.
    pub(super) fn rest(&mut self, state: &State) {
        self.last = None;
        self.beam = None;
        self.settled = None;
        self.incidence_deg = state
            .air
            .map(|air| state.pitch_deg - air.climb_deg(air.vs_fpm));
        self.pitch_deg = Some(state.pitch_deg);
    }

    fn follow(&mut self, state: &State, dt_s: f64) {
        if let Some(air) = &state.air {
            let incidence = state.pitch_deg - air.climb_deg(air.vs_fpm);
            let was = self.incidence_deg.unwrap_or(incidence);
            self.incidence_deg = Some(was + (incidence - was) * blend(dt_s, INCIDENCE_TAU_S));
        }
        let was = self.pitch_deg.unwrap_or(state.pitch_deg);
        self.pitch_deg = Some(was + (state.pitch_deg - was) * blend(dt_s, PITCH_TAU_S));
    }

    /// Pitch that climbs at `vs_fpm`.
    pub(super) fn pitch_for_climb(&self, air: &AirState, vs_fpm: f64) -> f64 {
        self.incidence_deg.unwrap_or(0.0) + air.climb_deg(vs_fpm)
    }

    /// Pitch that brings the airspeed to `ias_kt`.
    pub(super) fn pitch_for_speed(&self, air: &AirState, ias_kt: f64) -> f64 {
        let wanted = ((ias_kt - air.ias_kt) / SPEED_TAU_S).clamp(-1.5, 1.5);
        self.pitch_deg.unwrap_or(0.0) + (air.accel_kt_s - wanted) * PITCH_PER_KT_S
    }

    /// Bank of up to `limit_deg` that follows the `line` of a localizer, of which `known` was
    /// found out until now.
    fn along_beam(
        &mut self,
        state: &State,
        line: Line,
        known: Option<Beam>,
        limit_deg: f64,
        dt_s: f64,
    ) -> f64 {
        let course_deg = line.course_deg;
        let Some(across_nm) = line.across_nm else {
            return course_bank(state, course_deg, 0.0).clamp(-limit_deg, limit_deg);
        };
        let fresh = Beam {
            course_deg,
            across_nm,
            trim_deg: 0.0,
        };
        let was = known.filter(|was| was.course_deg == course_deg);
        let was = was.unwrap_or(fresh);
        let bank = course_bank(state, wrap_360(course_deg + was.trim_deg), across_nm);
        let is_near = line.antenna_nm.is_some_and(|nm| nm < NEAR_ANTENNA_NM);
        let settles = bank.abs() < limit_deg && !is_near;
        // An aircraft that closes on the line at the angle it is asked to moves toward it by as
        // much in every time constant. Only what is missing there is trimmed, so an intercept
        // leaves nothing behind that would carry it across.
        let moved_deg = (across_nm - was.across_nm) * closing_deg_per_nm(state);
        let missing_deg_s = moved_deg * COURSE_TAU_S + intercept_deg(state, across_nm) * dt_s;
        let trim_deg = if settles {
            (was.trim_deg - missing_deg_s / TRIM_TAU_S).clamp(-MOST_TRIM_DEG, MOST_TRIM_DEG)
        } else {
            was.trim_deg
        };
        self.beam = Some(Beam { trim_deg, ..fresh });
        bank.clamp(-limit_deg, limit_deg)
    }

    /// Goes on with what was found out of the localizer until now. What the aircraft does in the
    /// hands of the crew, or with its wings level, says nothing of that, nor whether it is on its
    /// course.
    fn keep_known(&mut self, known: Option<Beam>) {
        self.settled = None;
        if let (Some(beam), Some(known)) = (&mut self.beam, known)
            && beam.course_deg == known.course_deg
        {
            beam.trim_deg = known.trim_deg;
        }
    }

    /// Moves from the last commands toward `asked` no faster than the servos may.
    fn limited(&mut self, asked: Commands, state: &State, dt_s: f64) -> Commands {
        let last = self.last.unwrap_or(Commands {
            roll_deg: state.roll_deg,
            pitch_deg: state.pitch_deg,
        });
        let toward = |from: f64, to: f64, rate: f64| from + (to - from).clamp(-rate, rate);
        let moved = Commands {
            roll_deg: toward(last.roll_deg, asked.roll_deg, ROLL_RATE_DPS * dt_s),
            pitch_deg: toward(last.pitch_deg, asked.pitch_deg, PITCH_RATE_DPS * dt_s),
        };
        self.last = Some(moved);
        moved
    }
}

impl Autopilot {
    pub(super) fn fly(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
        heading_turn_deg: f64,
        dt_s: f64,
    ) -> Commands {
        self.laws.follow(state, dt_s);
        let known = self.laws.beam;
        let roll = self.roll(situation, state, heading_turn_deg, dt_s);
        let pitch = self.pitch(situation, state);
        let pitch = self.within_speeds(pitch, situation, state.air.as_ref());
        let is_level = self.set_back() == Some(SetBack::Both);
        if is_level || situation.servos.is_steered {
            self.laws.keep_known(known);
        }
        let roll = if is_level { 0.0 } else { roll };
        let greatest_deg = situation.of.banks.greatest_deg;
        let pitches = situation.of.ranges.pitch_deg;
        let asked = Commands {
            roll_deg: roll.clamp(-greatest_deg, greatest_deg),
            pitch_deg: pitch.clamp(pitches.least, pitches.greatest),
        };
        let commands = self.laws.limited(asked, state, dt_s);
        if !situation.servos.is_steered {
            return commands;
        }
        let commands = self.beside_hand(commands, state);
        self.laws.last = Some(commands);
        commands
    }

    fn roll(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
        heading_turn_deg: f64,
        dt_s: f64,
    ) -> f64 {
        let front = situation.course.map(|course| Line {
            course_deg: course.course_deg,
            across_nm: course.beside_nm,
            antenna_nm: course.station_nm,
        });
        // Forgotten unless a localizer, or a course, is still followed.
        let known = self.laws.beam.take();
        let settled = self.laws.settled.take();
        match (self.lateral, front) {
            (Lateral::Roll, _) => self.reference.roll_deg,
            (Lateral::Heading | Lateral::Track, _) => {
                let most = situation.of.banks.to_heading;
                let most = most.bank_deg(state.true_airspeed_kt());
                (heading_turn_deg * BANK_PER_DEG).clamp(-most, most)
            }
            (Lateral::Gps, _) => {
                let most = self.plan_limit_deg((situation, state), settled);
                follow_plan(situation, state, most).unwrap_or(0.0)
            }
            (mode @ (Lateral::Vor | Lateral::VorApproach), Some(radial)) => {
                let is_approach = mode == Lateral::VorApproach;
                let share = if is_approach { CLOSER_ON_APPROACH } else { 1.0 };
                let course = (radial.course_deg, radial.across_nm.unwrap_or(0.0) * share);
                let most = self.course_limit_deg((situation, state), course, settled);
                course_bank(state, course.0, course.1).clamp(-most, most)
            }
            (Lateral::Localizer, Some(front)) => {
                let course = (front.course_deg, front.across_nm.unwrap_or(0.0));
                let most = self.course_limit_deg((situation, state), course, settled);
                self.laws.along_beam(state, front, known, most, dt_s)
            }
            (Lateral::BackCourse, Some(front)) => {
                let back = Line {
                    course_deg: wrap_360(front.course_deg + 180.0),
                    across_nm: front.across_nm.map(|across| -across),
                    ..front
                };
                let course = (back.course_deg, back.across_nm.unwrap_or(0.0));
                let most = self.course_limit_deg((situation, state), course, settled);
                self.laws.along_beam(state, back, known, most, dt_s)
            }
            // The wings are level in the other modes, and where there is no course to follow.
            _ => 0.0,
        }
    }

    fn pitch(&self, situation: &Situation<'_>, state: &State) -> f64 {
        let reference = &self.reference;
        let go_around_deg = situation.of.rules.go_around.pitch_deg;
        let Some(air) = &state.air else {
            return match self.vertical {
                Vertical::Takeoff | Vertical::GoAround => go_around_deg,
                _ => reference.pitch_deg,
            };
        };
        let climb = |vs_fpm: f64| self.laws.pitch_for_climb(air, vs_fpm);
        let toward_height = |target_ft: f64, limit_fpm: f64| {
            let wanted = (target_ft - air.altitude_ft) * 60.0 / HEIGHT_TAU_S;
            climb(wanted.clamp(-limit_fpm, limit_fpm))
        };
        match self.vertical {
            Vertical::Pitch => reference.pitch_deg,
            Vertical::Altitude => toward_height(reference.altitude_ft, HOLD_LIMIT_FPM),
            Vertical::SelectedCapture | Vertical::DescentCapture => {
                toward_height(reference.altitude_ft, air.vs_fpm.abs().max(HOLD_LIMIT_FPM))
            }
            Vertical::VerticalSpeed => climb(reference.vs_fpm),
            Vertical::Airspeed => {
                let pitch = self.laws.pitch_for_speed(air, reference.ias_kt);
                self.not_away(pitch, situation, air)
            }
            Vertical::Glide => self.laws.pitch_for_speed(air, reference.ias_kt),
            Vertical::Descent => situation
                .descent_path()
                .map_or(reference.pitch_deg, |path| {
                    let above = path.above_ft.unwrap_or(0.0);
                    // The path is rejoined by descending more or less steeply, never by
                    // climbing.
                    climb(about_path(path.path_fpm, -above).min(0.0))
                }),
            Vertical::Glidepath => situation
                .plan
                .glidepath
                .map_or(reference.pitch_deg, |path| {
                    climb(about_path(path.path_fpm, path.up_ft))
                }),
            Vertical::Glideslope => {
                slope_climb(situation, state).map_or(reference.pitch_deg, climb)
            }
            Vertical::Level => climb(0.0),
            Vertical::Takeoff | Vertical::GoAround => go_around_deg,
        }
    }
}

/// Bank of up to `limit_deg` that follows the plan while it gives guidance.
fn follow_plan(situation: &Situation<'_>, state: &State, limit_deg: f64) -> Option<f64> {
    let plan = &situation.plan;
    let (course_deg, beside_nm, bend_nm) = match plan.steering? {
        Steering::Line {
            course_deg,
            beside_nm,
            bend_nm,
        } => (course_deg, beside_nm, bend_nm),
        Steering::Heading { heading_deg, side } => {
            let to_deg = situation.magnetic_deg(heading_deg)?;
            let turn = state.heading_deg.map(|now| turn_deg(now, to_deg, side));
            let most = situation.of.banks.onto_course;
            let most = most.bank_deg(state.true_airspeed_kt());
            return Some((turn.unwrap_or(0.0) * BANK_PER_DEG).clamp(-most, most));
        }
    };
    // The bank of its bend, and what brings the aircraft back to it.
    let round = bend_nm.map_or(0.0, |radius_nm| turn_bank_deg(state.speed_kt(), radius_nm));
    let line = situation.magnetic_deg(course_deg)?;
    let bank = round + course_bank(state, line, beside_nm);
    Some(bank.clamp(-limit_deg, limit_deg))
}

/// How far to turn from the heading `now` to the heading `to_deg`, degrees, positive to the
/// right: on the way that is published, unless only a little is left the other way.
fn turn_deg(now: f64, to_deg: f64, side: Option<Side>) -> f64 {
    let nearest = wrap_180(to_deg - now);
    match side {
        Some(Side::Right) if nearest < -NEARLY_ROUND_DEG => nearest + 360.0,
        Some(Side::Left) if nearest > NEARLY_ROUND_DEG => nearest - 360.0,
        _ => nearest,
    }
}

/// The error in heading, degrees, that asks an autopilot which flies a heading for the bank that
/// follows the plan. None while there is none to follow.
#[must_use]
pub fn plan_turn_deg(given: &Given<'_>, of: &CheckedInstallation) -> Option<f64> {
    let controller = given.inputs.units.autopilot;
    let situation = Situation::read(given.inputs, given.now, controller, of.get());
    let state = situation.state()?;
    let steers_by_bank = situation.plan.steers_by_bank;
    let most_deg = plan_bank_deg(state.true_airspeed_kt(), steers_by_bank, &of.get().banks);
    let bank_deg = follow_plan(&situation, &state, most_deg)?;
    Some(bank_deg / BANK_PER_DEG)
}

/// Bank that closes on and then follows a magnetic course the aircraft is `across_nm` to
/// the right of.
pub(super) fn course_bank(state: &State, course_deg: f64, across_nm: f64) -> f64 {
    let Some(track) = state.track_deg.or(state.heading_deg) else {
        return 0.0;
    };
    wrap_180(course_deg - intercept_deg(state, across_nm) - track) * BANK_PER_DEG
}

/// Angle at which a line `across_nm` to the left is closed on, degrees.
fn intercept_deg(state: &State, across_nm: f64) -> f64 {
    let closing_deg = across_nm * closing_deg_per_nm(state);
    closing_deg.clamp(-MAX_INTERCEPT_DEG, MAX_INTERCEPT_DEG)
}

/// What that angle grows by with each nautical mile beside it, degrees.
fn closing_deg_per_nm(state: &State) -> f64 {
    1.0_f64.to_degrees() / (COURSE_TAU_S * state.speed_kt() / 3_600.0)
}

/// Vertical speed that rejoins a path `up_ft` above the aircraft descending at `path_fpm`.
fn about_path(path_fpm: f64, up_ft: f64) -> f64 {
    path_fpm + (up_ft * 60.0 / HEIGHT_TAU_S).clamp(-PATH_LIMIT_FPM, PATH_LIMIT_FPM)
}

/// Vertical speed that follows the glide slope being received, feet per minute.
fn slope_climb(situation: &Situation<'_>, state: &State) -> Option<f64> {
    let slope = situation.glide_slope()?;
    let up_deg = slope.up * GLIDE_SLOPE_FULL_DEG;
    let distance = slope.runway_nm.unwrap_or(ASSUMED_SLOPE_NM).max(0.2);
    let angle = slope.angle_deg.unwrap_or(ASSUMED_SLOPE_DEG);
    let speed = state.speed_kt();
    let path_fpm = -speed * FPM_PER_KT * tan(angle.to_radians());
    let up_ft = tan(up_deg.to_radians()) * distance * FEET_PER_NM;
    Some(about_path(path_fpm, up_ft))
}
