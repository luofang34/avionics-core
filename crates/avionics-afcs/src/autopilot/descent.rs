// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The descent of the plan: when there is one to fly, and what its key does.

use super::capture::HOLD_WITHIN_FT;
use super::laws::{AirState, State};
use super::{
    Afcs, ArmedDescent, DescentBar, DescentPath, Guide, Lateral, Refusal, Situation, Vertical,
};

/// The selected altitude must be this far below for a descent to be captured, feet.
const ROOM_FT: f64 = 75.0;
/// Above the path a descent is captured from this far, feet: full scale of its deviation.
const FULL_SCALE_FT: f64 = 500.0;
/// A descent is given up this far from its path while the aircraft is too fast, feet.
const LOST_FT: f64 = 200.0;

/// What there is no vertical navigation with, by the note in the autopilot's supplement
/// (section 4, "Vertical navigation"). A descent is neither armed nor captured nor flown
/// with any of these.
///
/// Three more lines of the note are asked for where they matter: a descent needs a waypoint
/// with an altitude ahead ([`is_ahead`]), it is not armed on the path of an approach, and it
/// waits for a selected altitude below the aircraft.
fn barred(situation: &Situation<'_>) -> Option<Refusal> {
    let (course, plan) = (&situation.course, &situation.plan);
    let of_navigator = situation.descent.and_then(|descent| descent.barred);
    let of_navigator = of_navigator.filter(|bar| *bar != DescentBar::NoPath);
    let lines = [
        (situation.on_ground, Refusal::OnGround),
        (course.guide != Guide::Gps, Refusal::DescentWithReceiver),
        (plan.is_course_held, Refusal::DescentWithHeldCourse),
        (plan.is_past_final_fix, Refusal::DescentPastFinalFix),
    ];
    let line = lines.into_iter().find(|(holds, _)| *holds);
    line.map(|(_, why)| why)
        .or(of_navigator.map(Refusal::Descent))
}

/// The descent may be armed: there is one ahead, and nothing says that its end has been
/// passed. The navigator's path comes back once the aircraft is within its limits again.
pub(super) fn is_ahead(situation: &Situation<'_>) -> bool {
    let ahead = situation.descent.is_some_and(|descent| {
        let comes_back = descent.barred == Some(DescentBar::NoPath);
        descent.path.is_some() || comes_back || situation.plan.steering.is_none()
    });
    ahead && barred(situation).is_none()
}

/// The lateral mode the descent is flown with, where it needs one: that of the external
/// navigator's plan follows its course, one of the display's own plan goes with any.
pub(super) fn course(situation: &Situation<'_>) -> Option<Lateral> {
    let is_along_it = situation.plan.is_descent_along_it;
    is_along_it.then_some(Lateral::Gps)
}

impl Afcs {
    /// Arms the descent, which is captured where it begins.
    pub(super) fn descend(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
        if self.vertical == Vertical::Profile {
            self.select_vertical(Vertical::Pitch, state);
            return Ok(());
        }
        if self.descent_armed.take().is_some() {
            return Ok(());
        }
        if self.vertical.is_approach_path() {
            return Err(Refusal::DescentOnApproachPath);
        }
        let planned = situation.descent.ok_or(Refusal::NoDescent)?;
        if let Some(why) = barred(situation).or(planned.barred.map(Refusal::Descent)) {
            return Err(why);
        }
        planned.path.ok_or(Refusal::NoDescent)?;
        // A course that is only armed does not lead along the descent yet.
        if course(situation).is_some_and(|course| self.lateral != course) {
            return Err(Refusal::DescentNotAlongPlan);
        }
        self.turn_on(state);
        self.descent_armed = Some(ArmedDescent::InScale);
        self.flashing.lost_vertical = None;
        Ok(())
    }

    /// The descent being flown can still be followed. The selected altitude is where it ends
    /// at the latest, so one that is not below the aircraft any more ends it.
    pub(super) fn follows_descent(&self, situation: &Situation<'_>, air: &AirState) -> bool {
        let above_ft = situation.descent_path().and_then(|path| path.above_ft);
        let strays = above_ft.is_some_and(|above| above.abs() > LOST_FT);
        let hurried = self.is_too_fast(situation, Some(air));
        // With no altitude selected nothing would level it off.
        let ends_above = situation
            .selected_ft
            .is_none_or(|selected| selected >= air.altitude_ft);
        above_ft.is_some() && barred(situation).is_none() && !ends_above && !(hurried && strays)
    }

    /// The aircraft may begin to follow the armed descent.
    pub(super) fn meets_descent(&mut self, situation: &Situation<'_>, air: &AirState) -> bool {
        let along = course(situation).is_none_or(|course| self.lateral == course);
        // Near its end the deviation is no longer shown, and there is nothing to follow.
        let above_ft = situation
            .descent_path()
            .and_then(DescentPath::captured_above_ft);
        let (Some(armed), Some(above), true) = (self.descent_armed, above_ft, along) else {
            return false;
        };
        let on_path = above.abs() < HOLD_WITHIN_FT;
        let met = match armed {
            ArmedDescent::InScale => on_path || (0.0..=FULL_SCALE_FT).contains(&above),
            ArmedDescent::Crossing => on_path,
            ArmedDescent::Interrupted => {
                if !on_path {
                    self.descent_armed = Some(ArmedDescent::Crossing);
                }
                false
            }
        };
        met && has_room(situation, air)
    }

    /// The armed descent begins within a minute or has begun, and cannot be captured before
    /// the crew selects a lower altitude.
    pub fn waits_for_lower_altitude(&self, situation: &Situation<'_>) -> bool {
        let Some((air, path)) = situation.air_state().zip(situation.descent_path()) else {
            return false;
        };
        let leads_down = path.above_ft.is_some() && path.target_ft < air.altitude_ft;
        self.descent_armed.is_some() && leads_down && !has_room(situation, &air)
    }
}

/// The selected altitude is far enough below for a descent to be captured.
fn has_room(situation: &Situation<'_>, air: &AirState) -> bool {
    situation
        .selected_ft
        .is_some_and(|selected| air.altitude_ft - selected >= ROOM_FT)
}
