// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The laws that turn the active modes into a pitch and a bank.

use libm::{asin, atan, tan};
use serde::{Deserialize, Serialize};

use super::limits::{AutopilotLimits, blend};
use avionics_base::earth::{FEET_PER_NM, wrap_180, wrap_360};
use avionics_base::legs::{Side, turn_bank_deg};

use super::{Afcs, Commands, Lateral, Situation, Steering, Vertical};

/// Bank per degree of heading or track error.
pub(super) const BANK_PER_DEG: f64 = 1.2;
/// Steepest angle a course is intercepted at, degrees.
const MAX_INTERCEPT_DEG: f64 = 45.0;
/// A turn to a published side does not go round for a heading this near on the other,
/// degrees.
const NEARLY_ROUND_DEG: f64 = 45.0;
/// Time constant of closing on a course, seconds.
const COURSE_TAU_S: f64 = 22.0;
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
    pub(super) const fn is_within(&self, limits: &AutopilotLimits) -> bool {
        let [pitch, bank] = limits.attitude_deg;
        self.pitch_deg.abs() <= pitch && self.roll_deg.abs() <= bank
    }

    /// Bank of a standard-rate turn, degrees.
    pub(super) fn standard_rate_deg(&self) -> f64 {
        standard_rate_deg(self.air.map_or(self.speed_kt(), |air| air.tas_kt))
    }
}

/// Bank of a standard-rate turn at the true airspeed `tas_kt`, degrees.
fn standard_rate_deg(tas_kt: f64) -> f64 {
    atan(0.002_746 * tas_kt.max(SLOWEST_KT)).to_degrees()
}

/// Whose plan is followed, and how fast: what the bank along it depends on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Followed {
    /// Its navigator steers by bank itself.
    pub steers_by_bank: bool,
    /// True airspeed, knots.
    pub tas_kt: f64,
}

/// The steepest bank the external navigator steers with, on an approach as well, degrees. The
/// guide of an older navigator of the same family tells pilots to expect 15 degrees as a rule
/// and 25 at most (190-00140-00, appendix D, p. 186).
const NAVIGATOR_BANK_DEG: f64 = 25.0;

/// The steepest bank a plan is followed at, degrees. The director goes no farther, and the
/// turns of the plan are planned from it.
pub fn plan_bank_deg(followed: Followed, limits: &AutopilotLimits) -> f64 {
    // A navigator steers by bank and is held to the director's own limit; about the plan of
    // the display every turn is a standard-rate one.
    let most_deg = if followed.steers_by_bank {
        NAVIGATOR_BANK_DEG
    } else {
        standard_rate_deg(followed.tas_kt)
    };
    most_deg.min(limits.bank_deg)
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
    fn pitch_for_climb(&self, air: &AirState, vs_fpm: f64) -> f64 {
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

impl Afcs {
    pub(super) fn fly(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
        heading_turn_deg: f64,
        dt_s: f64,
    ) -> Commands {
        self.laws.follow(state, dt_s);
        let limits = situation.limits;
        let roll = self.roll(situation, state, heading_turn_deg, dt_s);
        let pitch = self.pitch(situation, state);
        let pitch = self.within_speeds(pitch, situation, state.air.as_ref());
        let asked = Commands {
            roll_deg: roll.clamp(-limits.bank_deg, limits.bank_deg),
            pitch_deg: pitch.clamp(limits.pitch_deg[0], limits.pitch_deg[1]),
        };
        self.laws.limited(asked, state, dt_s)
    }

    fn roll(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
        heading_turn_deg: f64,
        dt_s: f64,
    ) -> f64 {
        let standard = state.standard_rate_deg();
        let course = &situation.course;
        let front = Line {
            course_deg: course.deg,
            across_nm: course.beside_nm,
            antenna_nm: course.station_nm,
        };
        // Forgotten unless a localizer is still followed.
        let known = self.laws.beam.take();
        match self.lateral {
            Lateral::Roll => self.reference.roll_deg,
            Lateral::Heading | Lateral::Track => {
                (heading_turn_deg * BANK_PER_DEG).clamp(-standard, standard)
            }
            Lateral::Gps => {
                // Height is lost with every second on the way round to the airport.
                let gliding = self.vertical == Vertical::Glide;
                follow_plan(situation, state, gliding).unwrap_or(0.0)
            }
            Lateral::Vor => course_bank(state, course.deg, course.beside_nm.unwrap_or(0.0))
                .clamp(-standard, standard),
            Lateral::Localizer => self.laws.along_beam(state, front, known, standard, dt_s),
            Lateral::BackCourse => {
                let back = Line {
                    course_deg: wrap_360(front.course_deg + 180.0),
                    across_nm: front.across_nm.map(|across| -across),
                    ..front
                };
                self.laws.along_beam(state, back, known, standard, dt_s)
            }
            Lateral::Level | Lateral::Takeoff | Lateral::GoAround => 0.0,
        }
    }

    fn pitch(&self, situation: &Situation<'_>, state: &State) -> f64 {
        let reference = &self.reference;
        let Some(air) = &state.air else {
            return match self.vertical {
                Vertical::Takeoff | Vertical::GoAround => situation.limits.takeoff_pitch_deg,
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
            Vertical::SelectedCapture | Vertical::ProfileCapture => {
                toward_height(reference.altitude_ft, air.vs_fpm.abs().max(HOLD_LIMIT_FPM))
            }
            Vertical::VerticalSpeed => climb(reference.vs_fpm),
            Vertical::Airspeed | Vertical::Glide => {
                self.laws.pitch_for_speed(air, reference.ias_kt)
            }
            Vertical::Profile => situation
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
            Vertical::Takeoff | Vertical::GoAround => situation.limits.takeoff_pitch_deg,
        }
    }
}

/// Bank that follows the plan while it gives guidance, as steep as the aircraft may when
/// `hurried`.
fn follow_plan(situation: &Situation<'_>, state: &State, hurried: bool) -> Option<f64> {
    let plan = &situation.plan;
    let (course_deg, beside_nm, bend_nm) = match plan.steering? {
        Steering::Line {
            course_deg,
            beside_nm,
            bend_nm,
        } => (course_deg, beside_nm, bend_nm),
        Steering::Heading { deg, turn } => {
            let to_deg = wrap_360(deg - situation.variation_deg);
            let turn = state.heading_deg.map(|now| turn_deg(now, to_deg, turn));
            let standard = state.standard_rate_deg();
            return Some((turn.unwrap_or(0.0) * BANK_PER_DEG).clamp(-standard, standard));
        }
    };
    let followed = Followed {
        steers_by_bank: plan.steers_by_bank,
        tas_kt: state.air.map_or(state.speed_kt(), |air| air.tas_kt),
    };
    let limit = if hurried {
        situation.limits.bank_deg
    } else {
        plan_bank_deg(followed, situation.limits)
    };
    // The bank of its bend, and what brings the aircraft back to it.
    let round = bend_nm.map_or(0.0, |radius_nm| turn_bank_deg(state.speed_kt(), radius_nm));
    let line = wrap_360(course_deg - situation.variation_deg);
    let bank = round + course_bank(state, line, beside_nm);
    Some(bank.clamp(-limit, limit))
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

/// The error in heading, degrees, that asks an autopilot flying a heading for the bank that
/// follows the plan.
pub fn plan_turn_deg(situation: &Situation<'_>) -> Option<f64> {
    let state = situation.state()?;
    follow_plan(situation, &state, false).map(|bank_deg| bank_deg / BANK_PER_DEG)
}

/// Bank that closes on and then follows a magnetic course the aircraft is `across_nm` to
/// the right of.
fn course_bank(state: &State, course_deg: f64, across_nm: f64) -> f64 {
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
    let slope = situation.course.glide_slope?;
    let up_deg = slope.up * GLIDE_SLOPE_FULL_DEG;
    let distance = slope.runway_nm.unwrap_or(ASSUMED_SLOPE_NM).max(0.2);
    let angle = slope.angle_deg.unwrap_or(ASSUMED_SLOPE_DEG);
    let speed = state.speed_kt();
    let path_fpm = -speed * FPM_PER_KT * tan(angle.to_radians());
    let up_ft = tan(up_deg.to_radians()) * distance * FEET_PER_NM;
    Some(about_path(path_fpm, up_ft))
}
