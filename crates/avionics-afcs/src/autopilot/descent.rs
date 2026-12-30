// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The descent of the plan: when there is one to fly, and what its key does.

use avionics_base::step::{Tick, Timer};
use serde::{Deserialize, Serialize};

use super::laws::{AirState, State};
use super::modes::ArmedDescent;
use super::{Autopilot, Situation};
use crate::inputs::{DescentBar, DescentPath, Guide};
use crate::keys::Refusal;
use crate::modes::{DESCENT_ROOM_FT, HOLDS_WITHIN_FT, Lateral, Vertical};

/// Above the path a descent is captured from this far, feet: full scale of its deviation.
const FULL_SCALE_FT: f64 = 500.0;

/// Two altitudes of the plan that are nearer to each other than this are the same, feet.
const SAME_ALTITUDE_FT: f64 = 1.0;

/// An aircraft has left the end of a descent once it is farther above it than this, feet, and out of
/// scale of the path to it as well. This is full scale too: where the path ends, both are the same
/// height.
const LEFT_END_FT: f64 = FULL_SCALE_FT;

/// What is remembered of the descent, beside that it is flown or armed.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub(super) struct WayDown {
    /// How long ago another mode has interrupted it. None where it was armed in another way.
    interrupted: Option<Timer>,
    /// How far the aircraft was above it a step ago, feet. None while it is not flown.
    above_ft: Option<f64>,
    /// The end that it has led to, from the capture of the altitude there until the aircraft has
    /// climbed away from it.
    reached: Option<DescentEnd>,
}

/// An end of a descent. A leg has an `End` too, and a check of all that a deck sends tells types
/// apart by their names.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct DescentEnd {
    /// Its number in the plan.
    number: u32,
    altitude_ft: f64,
}

impl WayDown {
    /// Counts on to `tick`.
    pub(super) fn go_on(&mut self, tick: &Tick) {
        if let Some(since) = &mut self.interrupted {
            since.step(tick, true);
        }
    }
}

impl DescentBar {
    /// It can pass by itself, and a descent that is armed waits for that.
    const fn can_pass(self) -> bool {
        match self {
            Self::NoGuidance
            | Self::NoPlace
            | Self::PlanWaits
            | Self::BesidePlan
            | Self::AcrossPlan
            | Self::LegWithoutPath
            | Self::NoAltitude
            | Self::EndsAbove
            | Self::TooSteep => true,
            Self::ParallelTrack | Self::DeadReckoning | Self::TurnedOff => false,
        }
    }
}

impl DescentPath {
    /// The height above the path where that can still be captured, feet.
    fn captured_above_ft(self) -> Option<f64> {
        self.above_ft.filter(|_| !self.is_near_end)
    }
}

/// What there is no vertical navigation with, by the note in the autopilot's supplement
/// (section 4, "Vertical navigation"). A descent is neither armed nor captured nor flown
/// with any of these.
///
/// Three more lines of the note are asked for where they matter: a descent needs a waypoint
/// with an altitude ahead ([`is_ahead`]), it is not armed on the path of an approach, and it
/// waits for a selected altitude below the aircraft.
///
/// What can pass by itself is not among them.
fn barred(situation: &Situation<'_>) -> Option<Refusal> {
    let plan = &situation.plan;
    let of_plan = situation.descent.and_then(|descent| descent.barred);
    let of_plan = of_plan.filter(|bar| !bar.can_pass());
    let is_received = situation.guide() != Some(Guide::Gps);
    let lines = [
        (situation.on_ground, Refusal::OnGround),
        (is_received, Refusal::DescentWithReceiver),
        (plan.is_course_held, Refusal::DescentWithHeldCourse),
        (plan.is_past_final_fix, Refusal::DescentPastFinalFix),
    ];
    let line = lines.into_iter().find(|(holds, _)| *holds);
    line.map(|(_, why)| why).or(of_plan.map(Refusal::Descent))
}

/// The descent may be armed: there is one ahead, and nothing says that its end has been
/// passed. Its path comes back once what bars it has passed.
pub(super) fn is_ahead(situation: &Situation<'_>) -> bool {
    let ahead = situation.descent.is_some_and(|descent| {
        let comes_back = descent.barred.is_some_and(DescentBar::can_pass);
        descent.path.is_some() || comes_back || !situation.has_steering()
    });
    ahead && barred(situation).is_none()
}

/// The lateral mode the descent is flown with, where it needs one. Another one goes with any.
pub(super) fn course(situation: &Situation<'_>) -> Option<Lateral> {
    let is_along_plan = situation.descent.is_some_and(|of| of.is_along_plan);
    is_along_plan.then_some(Lateral::Gps)
}

impl Autopilot {
    /// Arms the descent, which is captured where it begins.
    pub(super) fn descend(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
    ) -> Result<(), Refusal> {
        if self.vertical == Vertical::Descent {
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
        let waits = situation.of.rules.descent.is_armed_while_barred;
        let bar = planned.barred.filter(|bar| !(waits && bar.can_pass()));
        if let Some(why) = barred(situation).or(bar.map(Refusal::Descent)) {
            return Err(why);
        }
        // What bars it can keep its path from being told as well.
        if planned.barred.is_none() {
            planned.path.ok_or(Refusal::NoDescent)?;
        }
        // A course that is only armed does not lead along the descent yet.
        if !self.is_along_descent(situation) {
            return Err(Refusal::DescentNotAlongPlan);
        }
        let armed = if self.leads_to_next(situation) {
            self.has_next(situation).then_some(ArmedDescent::Next)
        } else {
            Some(ArmedDescent::InScale)
        };
        let armed = armed.ok_or(Refusal::NoDescent)?;
        self.turn_on(state);
        self.descent_armed = Some(armed);
        self.flashing.lost_vertical = None;
        Ok(())
    }

    /// Another mode takes the aircraft off the descent, which waits to be met again.
    pub(super) fn interrupt_descent(&mut self) {
        self.descent_armed = Some(ArmedDescent::Interrupted);
        self.way_down.interrupted = Some(Timer::new());
    }

    /// The descent was lost. It may be met again, but not where it was just given up.
    pub(super) fn arm_lost_descent(&mut self) {
        self.descent_armed = Some(ArmedDescent::Crossing);
        self.way_down.interrupted = None;
    }

    /// The capture of the altitude at the end of the descent begins, and the descent is over. The
    /// next one of the plan is armed where the installation says so.
    pub(super) fn reach_end(&mut self, situation: &Situation<'_>) {
        self.way_down.reached = situation.descent_path().map(|path| DescentEnd {
            number: path.end,
            altitude_ft: path.target_ft,
        });
        let may_wait = is_ahead(situation) && self.is_along_descent(situation);
        let is_armed = situation.of.rules.descent.arms_next && self.has_next(situation) && may_wait;
        self.descent_armed = is_armed.then_some(ArmedDescent::Next);
    }

    /// Forgets the end that was reached once the aircraft has climbed away from it: the descent to
    /// it is one to be flown again. A capture can begin higher than that, and what holds the
    /// altitude brings the aircraft back to it. The path can still be told and in scale, and would
    /// be met at once by a crew that climbs away from it.
    pub(super) fn forget_end_left(&mut self, situation: &Situation<'_>, air: &AirState) {
        let leads_there = self.vertical.captures() || self.vertical == Vertical::Altitude;
        let led_to_ft = leads_there.then_some(self.reference.altitude_ft);
        let path = situation.descent_path();
        self.way_down.reached = self.way_down.reached.filter(|end| {
            let is_kept =
                led_to_ft.is_some_and(|to| (to - end.altitude_ft).abs() < SAME_ALTITUDE_FT);
            let to_it = path.filter(|path| path.end == end.number);
            let off_ft = to_it.and_then(|path| path.above_ft);
            let is_in_scale = off_ft.is_some_and(|off_ft| off_ft.abs() <= FULL_SCALE_FT);
            is_kept || is_in_scale || air.altitude_ft - end.altitude_ft <= LEFT_END_FT
        });
    }

    /// The crew has changed the altitude that is captured.
    pub(super) fn has_end_changed(&self, situation: &Situation<'_>) -> bool {
        let ends = self.way_down.reached.zip(situation.descent_path());
        situation.of.rules.descent.ends_when_changed
            && ends.is_some_and(|(reached, path)| {
                let off_ft = path.target_ft - reached.altitude_ft;
                path.end == reached.number && off_ft.abs() >= SAME_ALTITUDE_FT
            })
    }

    /// The path leads to another end than the one that was reached, or to another altitude there.
    fn leads_elsewhere(&self, path: DescentPath) -> bool {
        self.way_down.reached.is_none_or(|reached| {
            let off_ft = path.target_ft - reached.altitude_ft;
            path.end != reached.number || off_ft.abs() > HOLDS_WITHIN_FT
        })
    }

    /// The plan has another descent behind the end that was reached. What bars a descent can keep
    /// that from being told.
    fn has_next(&self, situation: &Situation<'_>) -> bool {
        let path = situation.descent_path();
        path.is_none_or(|path| path.goes_on || self.leads_elsewhere(path))
    }

    /// The altitude at the end of a descent is being captured, and only the next one can be armed
    /// meanwhile.
    fn leads_to_next(&self, situation: &Situation<'_>) -> bool {
        self.vertical == Vertical::DescentCapture && situation.of.rules.descent.arms_next
    }

    /// A descent along `path` is waited for.
    pub(super) fn awaits(&self, path: DescentPath) -> bool {
        self.descent_armed.is_some_and(|armed| match armed {
            ArmedDescent::Next => self.leads_elsewhere(path),
            ArmedDescent::InScale | ArmedDescent::Interrupted | ArmedDescent::Crossing => true,
        })
    }

    /// Arms the descent to the altitude that is new there, where it may be flown.
    pub(super) fn arm_changed_descent(&mut self, situation: &Situation<'_>) {
        let may_be_flown = is_ahead(situation) && self.is_along_descent(situation);
        self.descent_armed = may_be_flown.then_some(ArmedDescent::InScale);
    }

    /// The course is flown that the descent goes along, if it goes along one.
    fn is_along_descent(&self, situation: &Situation<'_>) -> bool {
        course(situation).is_none_or(|course| self.lateral == course)
    }

    /// Remembers where the aircraft is about the descent that it flies.
    pub(super) fn remember_deviation(&mut self, situation: &Situation<'_>) {
        let is_flown = self.vertical == Vertical::Descent;
        let path = situation.descent_path().filter(|_| is_flown);
        self.way_down.above_ft = path.and_then(|path| path.above_ft);
    }

    /// The path has jumped away since the last step: the aircraft is `above_ft` over it now.
    fn has_jumped(&self, above_ft: f64, situation: &Situation<'_>) -> bool {
        let before = self.way_down.above_ft;
        let most = situation.of.rules.descent.jump_ft;
        before
            .zip(most)
            .is_some_and(|(before, most)| (above_ft - before).abs() > most && above_ft.abs() > most)
    }

    /// The descent being flown can still be followed. The selected altitude is where it ends
    /// at the latest, so one that is not below the aircraft any more ends it.
    pub(super) fn follows_descent(&self, situation: &Situation<'_>, air: &AirState) -> bool {
        let above_ft = situation.descent_path().and_then(|path| path.above_ft);
        let lost_ft = situation.of.rules.descent.lost_when_fast_ft;
        let strays = above_ft.zip(lost_ft);
        let strays = strays.is_some_and(|(above, lost)| above.abs() > lost);
        let has_jumped = above_ft.is_some_and(|above| self.has_jumped(above, situation));
        let hurried = self.is_too_fast(situation, Some(air));
        // With no altitude selected nothing would level it off.
        let selected_ft = situation.selected.altitude_ft;
        let ends_above = selected_ft.is_none_or(|selected| selected >= air.altitude_ft);
        let may_go_on = situation
            .descent
            .is_some_and(|descent| descent.barred.is_none());
        let may_go_on = may_go_on && !self.descent_ends_with_display(situation);
        let is_followed = above_ft.is_some() && may_go_on && barred(situation).is_none();
        is_followed && !ends_above && !has_jumped && !(hurried && strays)
    }

    /// The aircraft may begin to follow the armed descent.
    pub(super) fn meets_descent(&mut self, situation: &Situation<'_>, air: &AirState) -> bool {
        // The capture of the last altitude is flown to its end first. That is assumed.
        if self.leads_to_next(situation) {
            return false;
        }
        let along = self.is_along_descent(situation);
        let is_next = self.descent_armed == Some(ArmedDescent::Next);
        if is_next
            && situation
                .descent_path()
                .is_some_and(|path| self.awaits(path))
        {
            self.descent_armed = Some(ArmedDescent::InScale);
        }
        // Near its end the deviation is no longer shown, and there is nothing to follow. While
        // something bars the descent it would be lost at once.
        let above_ft = situation
            .descent
            .filter(|descent| descent.barred.is_none())
            .and_then(|descent| descent.path)
            .and_then(DescentPath::captured_above_ft);
        let (Some(armed), Some(above), true) = (self.descent_armed, above_ft, along) else {
            return false;
        };
        let again = situation.of.rules.descent.met_again;
        let since = self.way_down.interrupted.as_ref().map(Timer::elapsed);
        let has_waited = since.zip(again.after).is_none_or(|(is, after)| is >= after);
        let off_ft = above.abs();
        let met = match armed {
            ArmedDescent::InScale => {
                off_ft < HOLDS_WITHIN_FT || (0.0..=FULL_SCALE_FT).contains(&above)
            }
            ArmedDescent::Crossing => has_waited && off_ft < again.within_ft,
            ArmedDescent::Interrupted => {
                if off_ft >= again.beyond_ft {
                    self.descent_armed = Some(ArmedDescent::Crossing);
                }
                false
            }
            ArmedDescent::Next => false,
        };
        met && has_room(situation, air)
    }

    /// The armed descent begins within a minute or has begun, and cannot be captured before
    /// the crew selects a lower altitude.
    pub(super) fn waits_for_lower_altitude(&self, situation: &Situation<'_>) -> bool {
        let Some((air, path)) = situation.air_state().zip(situation.descent_path()) else {
            return false;
        };
        let leads_down = path.above_ft.is_some() && path.target_ft < air.altitude_ft;
        self.awaits(path) && leads_down && !has_room(situation, &air)
    }
}

/// The selected altitude is far enough below for a descent to be captured.
fn has_room(situation: &Situation<'_>, air: &AirState) -> bool {
    let selected_ft = situation.selected.altitude_ft;
    selected_ft.is_some_and(|selected| air.altitude_ft - selected >= DESCENT_ROOM_FT)
}
