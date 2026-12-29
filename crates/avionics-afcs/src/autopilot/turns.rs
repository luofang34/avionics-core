// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How steeply the aircraft turns: onto a course as steeply as it may, and along it no more than
//! it has to.

use avionics_base::earth::wrap_180;
use libm::{atan, tan};
use serde::{Deserialize, Serialize};

use super::capture::within_a_dot;
use super::laws::{SLOWEST_KT, State, course_bank, plan_bank_deg};
use super::{Autopilot, Situation};
use crate::inputs::{Guide, Steering};
use crate::installation::TurnBank;
use crate::modes::{Lateral, Vertical};

/// A turn at the standard rate goes round in two minutes, degrees a second.
const STANDARD_RATE_DPS: f64 = 3.0;
/// The tangent of the bank of such a turn at one knot.
const STANDARD_TAN_PER_KT: f64 = 0.002_746;
/// A course that has moved by no more than this is the same one, degrees. Along a leg it changes
/// slowly with the place.
const SAME_COURSE_DEG: f64 = 1.0;

/// Bank of a standard-rate turn at the true airspeed `true_airspeed_kt`, degrees.
pub(super) fn standard_rate_deg(true_airspeed_kt: f64) -> f64 {
    atan(STANDARD_TAN_PER_KT * true_airspeed_kt.max(SLOWEST_KT)).to_degrees()
}

impl TurnBank {
    /// The bank at the true airspeed `true_airspeed_kt`, degrees.
    pub(super) fn bank_deg(self, true_airspeed_kt: f64) -> f64 {
        match self {
            Self::StandardRate => standard_rate_deg(true_airspeed_kt),
            Self::Most(deg) => deg,
        }
    }

    /// How fast the aircraft turns with it, degrees a second.
    pub(super) fn rate_dps(self, true_airspeed_kt: f64) -> f64 {
        match self {
            Self::StandardRate => STANDARD_RATE_DPS,
            Self::Most(deg) => {
                let standard = STANDARD_TAN_PER_KT * true_airspeed_kt.max(SLOWEST_KT);
                STANDARD_RATE_DPS * tan(deg.to_radians()) / standard
            }
        }
    }
}

/// The course that the aircraft has come onto.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Settled {
    /// The mode that follows it.
    mode: Lateral,
    /// The course, degrees magnetic.
    course_deg: f64,
}

impl Autopilot {
    /// The steepest bank by which the magnetic course `course_deg`, which the aircraft is
    /// `across_nm` to the right of, is followed, degrees. It is that onto a course until the
    /// aircraft has come onto this one, and that along a course from then on, however far a gust
    /// carries it. `was` is the course that it had come onto before.
    pub(super) fn course_limit_deg(
        &mut self,
        (situation, state): (&Situation<'_>, &State),
        (course_deg, across_nm): (f64, f64),
        was: Option<Settled>,
    ) -> f64 {
        let banks = &situation.of.banks;
        let true_airspeed_kt = state.true_airspeed_kt();
        let onto_deg = banks.onto_course.bank_deg(true_airspeed_kt);
        let along_deg = banks.along_course.bank_deg(true_airspeed_kt);
        let was = was.filter(|was| {
            let moved_deg = wrap_180(course_deg - was.course_deg).abs();
            was.mode == self.lateral && moved_deg <= SAME_COURSE_DEG
        });
        // Near the course an aircraft that comes at an angle has its turn still before it.
        let is_turned = [0.0, across_nm]
            .iter()
            .all(|across_nm| course_bank(state, course_deg, *across_nm).abs() <= along_deg);
        let is_on = is_turned && self.is_shown(situation) && within_a_dot(situation);
        let now = is_on.then_some(Settled {
            mode: self.lateral,
            course_deg,
        });
        self.laws.settled = was.or(now);
        if self.laws.settled.is_some() {
            along_deg
        } else {
            onto_deg
        }
    }

    /// The steepest bank by which the plan is followed, degrees. `was` is the course that the
    /// aircraft had come onto before.
    pub(super) fn plan_limit_deg(
        &mut self,
        (situation, state): (&Situation<'_>, &State),
        was: Option<Settled>,
    ) -> f64 {
        let (plan, banks) = (&situation.plan, &situation.of.banks);
        if self.vertical == Vertical::Glide {
            // Height is lost with every second on the way round to the airport.
            return banks.greatest_deg;
        }
        let by_navigator = plan.steers_by_bank && banks.by_navigator_deg.is_some();
        // A bend leads onto what comes behind it, and is turned as steeply as it takes.
        if let Some(Steering::Line {
            course_deg,
            beside_nm,
            bend_nm: None,
        }) = plan.steering.filter(|_| !by_navigator)
            && let Some(course_deg) = situation.magnetic_deg(course_deg)
        {
            return self.course_limit_deg((situation, state), (course_deg, beside_nm), was);
        }
        plan_bank_deg(state.true_airspeed_kt(), plan.steers_by_bank, banks)
    }

    /// The needle shows the course that is flown.
    fn is_shown(&self, situation: &Situation<'_>) -> bool {
        situation.guide().is_some_and(|guide| match guide {
            Guide::Gps => self.lateral == Lateral::Gps,
            Guide::Vor => matches!(self.lateral, Lateral::Vor | Lateral::VorApproach),
            Guide::Localizer => self.lateral.follows_localizer(),
        })
    }
}
