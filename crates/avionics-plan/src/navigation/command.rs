// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the crew can ask of a plan that is flown.

use avionics_base::command::{Decide, Decided};
use avionics_base::earth::LatLon;
use avionics_base::navdata::NavPoint;

use super::underway::Sequence;
use super::{ActiveLeg, Direct, Here, Navigation, Waits};
use crate::altitude::CrewAltitude;
use crate::leg::{Part, PlanLeg};
use crate::numbers::LegId;
use crate::plan::{Along, Plan, Removal, Slot};
use crate::refusal::PlanRefusal;

/// What the crew can ask of a plan that is flown.
#[derive(Debug, Clone, PartialEq)]
pub enum PlanCommand {
    /// Flies this leg of the plan, whichever is flown now. In a plan without an origin the first
    /// point counts as a leg too, which is flown to from where the aircraft is. That is assumed.
    Activate(LegId),
    /// Flies direct from where the aircraft is to the end of this leg of the plan, which goes on
    /// from there. Asked for again, it begins again from the present place.
    DirectTo {
        /// To the end of which leg.
        leg: LegId,
        /// On which course and to which altitude.
        direct: Direct,
    },
    /// Flies direct to a point. If a leg of the plan ends there, that is the leg flown to, and
    /// otherwise the plan does not go on from there. Nor does it while a point of it is
    /// [locked](Plan::is_locked), which is assumed.
    DirectToPoint {
        /// To what.
        point: NavPoint,
        /// On which course and to which altitude.
        direct: Direct,
    },
    /// Leaves a direct course and flies the leg of the plan that is closest. Those of the missed
    /// approach count only when one of them was flown to. Without a position it is the leg that
    /// was flown direct to, or the first one of the plan after a point outside it, where that is
    /// assumed for a plan without an origin.
    ///
    /// With [`ProcedureAirport::ItsOwn`](crate::ProcedureAirport::ItsOwn) nothing is flown any
    /// more when the plan has no leg between two points: a single point is nothing to come back to.
    CancelDirect,
    /// Puts a point into the plan: see [`Plan::insert`].
    Insert {
        /// The point.
        point: NavPoint,
        /// The leg it comes before. None: at the end of the enroute part.
        before: Option<LegId>,
    },
    /// Puts a point into the plan behind a leg: see [`Plan::insert_after`].
    InsertAfter {
        /// The point.
        point: NavPoint,
        /// The leg it comes behind.
        after: LegId,
    },
    /// Puts a point on the way of the plan: see [`Plan::insert_along`]. On the leg that is flown it
    /// has to lie ahead of the aircraft, and then it is flown to first, along the same line. An
    /// altitude that was given with a direct course stays with the point behind it, where it is then
    /// to be reached, and not before it any more.
    InsertAlong {
        /// The leg at whose end it is measured.
        of: LegId,
        /// How far behind that it comes, nautical miles; below zero before it.
        nm: f64,
    },
    /// Sets, takes away or gives back the altitude at a leg: see [`Plan::set_altitude`]. On the
    /// leg that is flown it takes the place of one that was given with a direct course. A point
    /// outside the plan that is flown to can have one too, and so can the point where the plan
    /// begins while a direct course leads back there: it belongs to that course alone.
    SetAltitude {
        /// At which leg.
        leg: LegId,
        /// Which altitude counts there.
        altitude: CrewAltitude,
    },
    /// Takes a leg out: see [`Plan::remove`].
    Remove(LegId),
    /// Takes a part out: see [`Plan::remove_part`].
    RemovePart(Part),
    /// Takes the airway of a leg out: see [`Plan::remove_airway`].
    RemoveAirway(LegId),
    /// Turns the plan round: see [`Plan::invert`]. The point that is flown to stays the goal, and
    /// from there the flight goes on in the new order. That it stays is assumed. If it was in a
    /// procedure that is left out, [`ActiveRemoved`](crate::ActiveRemoved) decides, and the leg
    /// that follows is that to the point before it.
    Invert,
    /// Stops the plan on the active leg, which is flown on beyond its end.
    Stop,
    /// Lets the plan go on. From the missed approach point the leg behind it is flown, and so it
    /// is from a leg that ends at an altitude or that only the crew ends. A hold that waits for
    /// the crew is left. Otherwise a plan that was stopped goes on by itself again: with the next
    /// leg, if the end of the one that is flown is behind already.
    GoOn,
    /// Chooses the missed approach while the approach is flown. The final course is flown to the
    /// missed approach point all the same, and from there the plan goes on by itself. At that
    /// point it is as [`Self::GoOn`], and so it is with the point behind, as when its leg was made
    /// the active one from beyond it. A plan that was stopped goes on by itself again. Both are
    /// assumed.
    GoMissed,
    /// Takes everything out and flies no leg any more, not even direct to a point outside the
    /// plan or to one that was taken out. That those courses end too is assumed.
    Clear,
}

/// A change that was decided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanChange<'a> {
    change: Change<'a>,
    here: Here,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Change<'a> {
    /// The leg at this place becomes the active one.
    Fly(usize),
    /// No leg is flown any more.
    Stop,
    /// The leg at this place is flown direct to.
    DirectToLeg(usize, Direct),
    /// The missed approach follows the final course.
    GoMissed,
    /// This point is.
    DirectToPoint(&'a NavPoint, Direct),
    Insert(Slot, &'a NavPoint),
    InsertAlong(Along),
    /// At the leg at this place. None: at the end of the direct course alone, as the plan has none
    /// there.
    SetAltitude(Option<usize>, CrewAltitude),
    Remove(Removal),
    Invert,
    Halt,
    Run,
    LeaveHold,
    Clear,
}

/// What a command has done. Whoever else shows the plan has to be told of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[must_use]
pub struct PlanOutcome {
    /// The plan has other legs, or another altitude at one.
    pub plan_changed: bool,
    /// Another leg is flown, or the same from elsewhere.
    pub active_changed: bool,
}

impl<const LEGS: usize> Decide for Navigation<LEGS> {
    type Command = PlanCommand;
    type Given<'g> = Here;
    type Change<'a> = PlanChange<'a>;
    type Outcome = PlanOutcome;
    type Refusal = PlanRefusal;

    fn decide<'a>(
        &self,
        command: &'a PlanCommand,
        given: &'a Here,
    ) -> Result<PlanChange<'a>, PlanRefusal> {
        let change = match command {
            PlanCommand::Activate(id) => {
                let place = self.plan.place_of(*id).ok_or(PlanRefusal::NoSuchLeg)?;
                if self.plan.places(Part::Origin).contains(&place) {
                    return Err(PlanRefusal::BeginsThere);
                }
                self.check_found()?;
                Change::Fly(place)
            }
            PlanCommand::DirectTo { leg, direct } => {
                let place = self.plan.place_of(*leg).ok_or(PlanRefusal::NoSuchLeg)?;
                let leg = self.plan.legs().get(place);
                let end = leg.and_then(PlanLeg::ends_at);
                end.ok_or(PlanRefusal::NoPoint)?;
                self.check_found()?;
                check_direct(direct, given)?;
                Change::DirectToLeg(place, *direct)
            }
            PlanCommand::DirectToPoint { point, direct } => {
                self.decide_direct(point, *direct, given)?
            }
            PlanCommand::CancelDirect => self.decide_cancel(*given)?,
            PlanCommand::Insert { point, before } => {
                Change::Insert(self.plan.slot(point, *before, &self.numbers)?, point)
            }
            PlanCommand::InsertAfter { point, after } => {
                Change::Insert(self.plan.slot_after(point, *after, &self.numbers)?, point)
            }
            PlanCommand::InsertAlong { of, nm } => {
                Change::InsertAlong(self.decide_along(*of, *nm, given)?)
            }
            PlanCommand::SetAltitude { leg, altitude } => {
                Change::SetAltitude(self.decide_altitude(*leg, *altitude)?, *altitude)
            }
            PlanCommand::RemoveAirway(id) => Change::Remove(self.plan.removal_of_airway(*id)?),
            PlanCommand::Remove(id) => Change::Remove(self.plan.removal(*id)?),
            PlanCommand::RemovePart(part) => Change::Remove(self.plan.removal_of(*part)?),
            PlanCommand::Invert => {
                self.plan.check_invert()?;
                Change::Invert
            }
            PlanCommand::Stop => self.decide_stop()?,
            PlanCommand::GoOn => self.decide_go_on(given)?,
            PlanCommand::GoMissed => self.decide_go_missed(given)?,
            PlanCommand::Clear => {
                if self.plan.legs().is_empty() && self.active.is_none() {
                    return Err(PlanRefusal::NothingThere);
                }
                Change::Clear
            }
        };
        Ok(PlanChange {
            change,
            here: *given,
        })
    }

    fn make(&mut self, change: Decided<PlanChange<'_>>) -> PlanOutcome {
        let PlanChange { change, here } = change.into_change();
        let active = self.active.clone();
        let waited = (self.waits(), self.goes_missed);
        let plan_changed = match change {
            Change::Fly(place) => {
                self.fly(place, here.at);
                false
            }
            Change::Stop => {
                self.leave();
                false
            }
            Change::DirectToLeg(place, direct) => {
                if let Some(leg) = self.plan.flown(place, Some(direct)) {
                    self.fly_direct(leg, direct, here.at);
                    self.joined_inside = self.is_inside_final(place);
                    self.joined_direct = true;
                }
                false
            }
            Change::DirectToPoint(point, direct) => {
                if let Some(id) = self.numbers.next() {
                    let leg = PlanLeg::to(id, Part::Enroute, point.clone());
                    self.fly_direct(leg.flown(Some(direct)), direct, here.at);
                }
                false
            }
            Change::Insert(slot, point) => {
                let fill = |plan: &mut Plan<LEGS>, numbers: &mut _| {
                    plan.fill(slot, point.clone(), numbers)
                };
                self.alter(here, fill).is_ok()
            }
            Change::InsertAlong(along) => self.insert_along(along, here),
            Change::SetAltitude(place, altitude) => self.set_altitude(place, altitude, here),
            Change::Remove(removal) => self.alter(here, |plan, _| plan.take_out(removal)).is_ok(),
            Change::Invert => self.turn_round(here),
            Change::Halt => {
                self.set_sequence(Sequence::Stopped);
                false
            }
            Change::Run => {
                self.set_sequence(Sequence::Running);
                false
            }
            Change::GoMissed => {
                self.set_sequence(Sequence::Running);
                self.goes_missed = true;
                false
            }
            Change::LeaveHold => {
                self.set_sequence(Sequence::Running);
                self.leaves_hold = true;
                false
            }
            Change::Clear => {
                let had_legs = !self.plan.legs().is_empty();
                self.plan.clear();
                self.leave();
                had_legs
            }
        };
        let outcome = PlanOutcome {
            plan_changed,
            active_changed: active != self.active,
        };
        if outcome != PlanOutcome::default() || waited != (self.waits(), self.goes_missed) {
            self.revision = self.revision.next();
        }
        outcome
    }
}

impl<const LEGS: usize> Navigation<LEGS> {
    fn fly_direct(&mut self, leg: PlanLeg, direct: Direct, here: Option<LatLon>) {
        self.leave();
        self.active = Some(ActiveLeg {
            leg,
            // A course of the crew leads to the point from both sides of the aircraft.
            from: here.filter(|_| direct.course_deg.is_none()),
            from_leg: None,
            from_ident: None,
            direct: Some(direct),
        });
    }

    /// At which place of the plan this leg can have that altitude. None: the direct course that is
    /// flown can have it, and the plan cannot, as the course leads to a point outside the plan or
    /// back to where that begins.
    fn decide_altitude(
        &self,
        id: LegId,
        altitude: CrewAltitude,
    ) -> Result<Option<usize>, PlanRefusal> {
        let flown = self.active().filter(|active| active.leg.id() == id);
        let begins_at = |place| self.plan.places(Part::Origin).contains(&place);
        let is_alone = flown.is_some_and(|active| {
            let place = self.active_place();
            place.is_none_or(|place| active.direct.is_some() && begins_at(place))
        });
        if !is_alone {
            return self.plan.check_altitude(id, altitude).map(Some);
        }
        let is_sound = altitude.is_sound();
        is_sound.then_some(None).ok_or(PlanRefusal::NotSound)
    }

    /// Sets the altitude at a leg of the plan, also while that is flown, or without a place that of
    /// the direct course alone. Its line stays. Says whether the plan has changed.
    fn set_altitude(&mut self, place: Option<usize>, altitude: CrewAltitude, here: Here) -> bool {
        let there = self.active_place();
        let is_flown = place.is_none() || there == place;
        // Where the plan begins its leg is made anew with every change of the plan, and only the
        // course remembers there what the plan does not have.
        let is_kept = place.is_none() && there.is_some();
        if let Some(active) = self.active.as_mut().filter(|_| is_flown) {
            active.leg.set_altitude(altitude);
            if let Some(direct) = &mut active.direct {
                direct.altitude = if is_kept {
                    altitude
                } else {
                    CrewAltitude::Published
                };
                direct.before_nm = 0.0;
            }
        }
        let Some(place) = place else {
            return false;
        };
        let set = |plan: &mut Plan<LEGS>, _: &mut _| {
            plan.put_altitude(place, altitude);
            Ok(())
        };
        self.alter(here, set).is_ok()
    }

    /// Without its points a plan is not flown.
    fn check_found(&self) -> Result<(), PlanRefusal> {
        if self.plan.is_locked() {
            return Err(PlanRefusal::Locked);
        }
        Ok(())
    }

    fn decide_stop(&self) -> Result<Change<'static>, PlanRefusal> {
        let is_flown = self.active.is_some() && self.sequence == Sequence::Running;
        is_flown
            .then_some(Change::Halt)
            .ok_or(PlanRefusal::NothingToStop)
    }

    fn decide_go_on(&self, here: &Here) -> Result<Change<'static>, PlanRefusal> {
        let next = self.next_place().map(Change::Fly);
        let change = match self.waits() {
            Some(Waits::AtMissedPoint | Waits::ForAltitude | Waits::ForCrew) => next,
            // The end of the leg can lie so far behind that it would not be come past again.
            Some(Waits::Stopped) if self.is_beyond(here) => next.or(Some(Change::Run)),
            Some(Waits::Stopped) => Some(Change::Run),
            Some(Waits::Holding) => Some(Change::LeaveHold),
            None => None,
        };
        change.ok_or(PlanRefusal::NothingWaits)
    }

    fn decide_go_missed(&self, here: &Here) -> Result<Change<'static>, PlanRefusal> {
        if self.goes_missed || !self.has_missed_ahead() {
            return Err(PlanRefusal::NoMissedApproach);
        }
        let next = self.next_place().map(Change::Fly);
        // A leg that was taken up with its end behind is not over before that is crossed again.
        let is_behind = here.at.is_some_and(|at| self.is_beyond_missed_point(at));
        let is_there = is_behind || self.waits() == Some(Waits::AtMissedPoint);
        Ok(next.filter(|_| is_there).unwrap_or(Change::GoMissed))
    }

    /// The end of the active leg lies behind the aircraft.
    fn is_beyond(&self, here: &Here) -> bool {
        let goes_round = self
            .active
            .as_ref()
            .is_some_and(|active| active.leg.is_hold());
        let guidance = here.at.and_then(|at| self.guidance(at));
        !goes_round && guidance.is_some_and(|guidance| guidance.to_go_nm < 0.0)
    }

    fn decide_direct<'a>(
        &self,
        point: &'a NavPoint,
        direct: Direct,
        here: &Here,
    ) -> Result<Change<'a>, PlanRefusal> {
        if !point.at.is_on_earth() {
            return Err(PlanRefusal::NotSound);
        }
        check_direct(&direct, here)?;
        match self.place_ending_at(point) {
            Some(place) if !self.plan.is_locked() => Ok(Change::DirectToLeg(place, direct)),
            _ if self.numbers.has(1) => Ok(Change::DirectToPoint(point, direct)),
            _ => Err(PlanRefusal::NoNumber),
        }
    }

    /// The place of a leg that ends at `point`: the active one or the first ahead, else the first
    /// of all.
    fn place_ending_at(&self, point: &NavPoint) -> Option<usize> {
        let ends_there = |leg: &PlanLeg| {
            let end = leg.ends_at();
            end.is_some_and(|end| end.ident == point.ident && end.at == point.at)
        };
        let now = self.active_place();
        let legs = self.plan.legs();
        let ahead = legs.iter().skip(now.unwrap_or(0)).position(ends_there);
        let ahead = ahead.map(|place| place.saturating_add(now.unwrap_or(0)));
        ahead.or_else(|| legs.iter().position(ends_there))
    }

    fn decide_cancel(&self, here: Here) -> Result<Change<'static>, PlanRefusal> {
        let active = self.active.as_ref();
        let active = active.filter(|active| active.direct.is_some());
        active.ok_or(PlanRefusal::NoDirect)?;
        self.check_found()?;
        if !self.plan.ends_are_bound() && !self.plan.has_way() {
            return Ok(Change::Stop);
        }
        let now = self.active_place();
        let nearest = here.at.and_then(|at| self.nearest(at, now));
        let place = nearest.or(now).or_else(|| {
            let mut legs = self.plan.legs().iter();
            legs.position(|leg| leg.part() != Part::Origin)
        });
        Ok(place.map_or(Change::Stop, Change::Fly))
    }

    /// The place of the leg that is closest to `at`, when the one at `now` is flown to. An arc
    /// counts as the straight line between its ends.
    fn nearest(&self, at: LatLon, now: Option<usize>) -> Option<usize> {
        let legs = self.plan.legs();
        let landing = self.plan.to_landing().end;
        let is_missed = now
            .and_then(|now| legs.get(now))
            .is_some_and(PlanLeg::is_missed);
        let end = if is_missed { legs.len() } else { landing };
        let pairs = legs.iter().zip(legs.iter().enumerate().skip(1)).take(end);
        let away = pairs.filter_map(|(before, (place, leg))| {
            let (from, to) = (before.known_end()?, leg.known_end()?);
            // One that stays before another approach lies before the landing.
            let is_flown = place < end && !leg.is_hold() && (is_missed || !leg.is_missed());
            is_flown.then(|| (place, away_nm(at, [from, to])))
        });
        let nearest = away.min_by(|(_, a), (_, b)| a.total_cmp(b));
        nearest.map(|(place, _)| place)
    }
}

fn check_direct(direct: &Direct, here: &Here) -> Result<(), PlanRefusal> {
    let is_course = direct.course_deg.is_none_or(f64::is_finite);
    let is_before = direct.before_nm.is_finite() && direct.before_nm >= 0.0;
    if !is_course || !is_before || !direct.altitude.is_sound() {
        return Err(PlanRefusal::NotSound);
    }
    here.at.map(drop).ok_or(PlanRefusal::NoPosition)
}

/// How far `at` is from the line between two places, nautical miles.
fn away_nm(at: LatLon, [from, to]: [LatLon; 2]) -> f64 {
    let place = at.about(from, from.course_deg(to));
    if place.along_nm <= 0.0 {
        at.distance_nm(from)
    } else if place.along_nm >= from.distance_nm(to) {
        at.distance_nm(to)
    } else {
        place.across_nm.abs()
    }
}
