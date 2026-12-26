// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the crew can ask of a plan that is flown.

use avionics_base::command::{Decide, Decided};
use avionics_base::earth::LatLon;
use avionics_base::navdata::{AltitudeLimit, NavPoint};

use super::{ActiveLeg, Direct, Here, Navigation};
use crate::leg::{Part, PlanLeg};
use crate::numbers::LegId;
use crate::plan::{Plan, Removal, Slot};
use crate::refusal::PlanRefusal;

/// What the crew can ask of a plan that is flown.
#[derive(Debug, Clone, PartialEq)]
pub enum PlanCommand {
    /// Flies this leg of the plan, whichever is flown now.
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
    /// otherwise the plan does not go on from there.
    DirectToPoint {
        /// To what.
        point: NavPoint,
        /// On which course and to which altitude.
        direct: Direct,
    },
    /// Leaves a direct course and flies the leg of the plan that is closest. Those of the missed
    /// approach count only when one of them was flown to. Without a position it is the leg that
    /// was flown direct to, or the first one of the plan after a point outside it.
    CancelDirect,
    /// Puts a point into the plan: see [`Plan::insert`].
    Insert {
        /// The point.
        point: NavPoint,
        /// The leg it comes before. None: at the end of the enroute part.
        before: Option<LegId>,
    },
    /// Takes a leg out: see [`Plan::remove`].
    Remove(LegId),
    /// Takes a part out: see [`Plan::remove_part`].
    RemovePart(Part),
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
    /// This point is.
    DirectToPoint(&'a NavPoint, Direct),
    Insert(Slot, &'a NavPoint),
    Remove(Removal),
}

/// What a command has done. Whoever else shows the plan has to be told of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[must_use]
pub struct PlanOutcome {
    /// The plan has other legs.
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
                Change::Fly(place)
            }
            PlanCommand::DirectTo { leg, direct } => {
                let place = self.plan.place_of(*leg).ok_or(PlanRefusal::NoSuchLeg)?;
                let leg = self.plan.legs().get(place);
                let end = leg.and_then(PlanLeg::ends_at);
                end.ok_or(PlanRefusal::NoPoint)?;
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
            PlanCommand::Remove(id) => Change::Remove(self.plan.removal(*id)?),
            PlanCommand::RemovePart(part) => Change::Remove(self.plan.removal_of(*part)?),
        };
        Ok(PlanChange {
            change,
            here: *given,
        })
    }

    fn make(&mut self, change: Decided<PlanChange<'_>>) -> PlanOutcome {
        let PlanChange { change, here } = change.into_change();
        let active = self.active.clone();
        let plan_changed = match change {
            Change::Fly(place) => {
                self.fly(place, here.at);
                false
            }
            Change::Stop => {
                self.active = None;
                false
            }
            Change::DirectToLeg(place, direct) => {
                if let Some(leg) = self.plan.legs().get(place) {
                    let leg = leg.flown(Some(direct));
                    self.fly_direct(leg, direct, here.at);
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
                self.change(here, fill).is_ok()
            }
            Change::Remove(removal) => self.change(here, |plan, _| plan.take_out(removal)).is_ok(),
        };
        PlanOutcome {
            plan_changed,
            active_changed: active != self.active,
        }
    }
}

impl<const LEGS: usize> Navigation<LEGS> {
    fn fly_direct(&mut self, leg: PlanLeg, direct: Direct, here: Option<LatLon>) {
        self.active = Some(ActiveLeg {
            leg,
            // A course of the crew leads to the point from both sides of the aircraft.
            from: here.filter(|_| direct.course_deg.is_none()),
            direct: Some(direct),
        });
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
            Some(place) => Ok(Change::DirectToLeg(place, direct)),
            None if self.numbers.has(1) => Ok(Change::DirectToPoint(point, direct)),
            None => Err(PlanRefusal::NoNumber),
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
        let is_missed = now.is_some_and(|now| now >= landing);
        let end = if is_missed { legs.len() } else { landing };
        let pairs = legs.iter().zip(legs.iter().enumerate().skip(1)).take(end);
        let away = pairs.filter_map(|(before, (place, leg))| {
            let (from, to) = (before.known_end()?, leg.known_end()?);
            let is_flown = place < end && !leg.is_hold();
            is_flown.then(|| (place, away_nm(at, [from, to])))
        });
        let nearest = away.min_by(|(_, a), (_, b)| a.total_cmp(b));
        nearest.map(|(place, _)| place)
    }
}

fn check_direct(direct: &Direct, here: &Here) -> Result<(), PlanRefusal> {
    let is_course = direct.course_deg.is_none_or(f64::is_finite);
    if !is_course || !direct.altitude.is_none_or(is_known) {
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

fn is_known(limit: AltitudeLimit) -> bool {
    match limit {
        AltitudeLimit::At(ft) | AltitudeLimit::AtOrAbove(ft) | AltitudeLimit::AtOrBelow(ft) => {
            ft.is_finite()
        }
        AltitudeLimit::Between(low, high) => low.is_finite() && high.is_finite(),
    }
}
