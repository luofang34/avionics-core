// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Points put into a plan by hand, and legs taken out of it.
//!
//! What is asked is first looked at, which gives a [`Slot`] or a [`Removal`] or a refusal, and
//! then done.

use avionics_base::navdata::{FixRole, NavPoint, ProcedureKind};

use super::Plan;
use crate::hold::HoldSpec;
use crate::leg::{Part, PlanLeg};
use crate::numbers::{LegId, Numbers};
use crate::refusal::PlanRefusal;
use crate::source::LegSource;

/// Where a crew hold is placed or updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoldTarget {
    /// Replaces an existing crew hold at this place.
    Replace(usize),
    /// Inserts a new crew hold at `slot` using the fix of the leg at `parent`.
    Insert { parent: usize, slot: Slot },
}

/// Where a new leg goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub(super) place: usize,
    pub(super) part: Part,
}

impl Slot {
    /// The place of the new leg.
    pub(crate) const fn place(self) -> usize {
        self.place
    }
}

/// What goes out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Removal {
    /// Some legs of a part.
    Legs {
        /// The place of the first.
        first: usize,
        /// The place behind the last.
        end: usize,
        /// Their part.
        part: Part,
    },
    /// A part with all that belongs to it.
    Part(Part),
    /// A part together with an attached crew hold immediately behind it.
    PartAndHold(Part),
}

impl<const LEGS: usize> Plan<LEGS> {
    /// Puts `point` before the leg `before`, or at the end of the enroute part.
    ///
    /// Before the first leg of a departure it comes into the part before that, and before what
    /// follows the enroute part to the end of that part. Within a departure or an arrival, and
    /// behind an arrival, it becomes a leg of the procedure, which is a changed one then.
    ///
    /// # Errors
    ///
    /// The plan has no such leg or begins with it, it is within an approach or before one that
    /// follows the destination, the point would stand beside itself, it is not on the Earth, or
    /// there is no room or no number for its leg.
    pub fn insert(
        &mut self,
        point: NavPoint,
        before: Option<LegId>,
        numbers: &mut Numbers,
    ) -> Result<(), PlanRefusal> {
        let slot = self.slot(&point, before, numbers)?;
        self.fill(slot, point, numbers)
    }

    /// Puts `point` behind the leg `after`. Within a departure, and anywhere behind a leg of an
    /// arrival, it becomes a leg of the procedure, which is a changed one then. Behind the last
    /// leg of a departure it begins the enroute part.
    ///
    /// # Errors
    ///
    /// The plan has no such leg or its destination is there, it is a leg of an approach, the point
    /// would stand beside itself, it is not on the Earth, or there is no room or no number for its
    /// leg.
    pub fn insert_after(
        &mut self,
        point: NavPoint,
        after: LegId,
        numbers: &mut Numbers,
    ) -> Result<(), PlanRefusal> {
        let slot = self.slot_after(&point, after, numbers)?;
        self.fill(slot, point, numbers)
    }

    /// Takes the leg `id` out. The last leg of a procedure takes the procedure along, and the leg
    /// at an end of the plan that end.
    ///
    /// It can leave a point beside itself. The leg between them has no length.
    ///
    /// # Errors
    ///
    /// The plan has no such leg, it is one of the final course of an approach, or a procedure
    /// belongs to that end of the plan. That those of the final course stay is assumed.
    pub fn remove(&mut self, id: LegId) -> Result<(), PlanRefusal> {
        let removal = self.removal(id)?;
        self.take_out(removal)
    }

    /// Takes out all of `part`: its procedure, its end or the points of the crew. Points that
    /// stood before a departure then begin the enroute part.
    ///
    /// # Errors
    ///
    /// It is empty, or a procedure belongs to that end of the plan.
    pub fn remove_part(&mut self, part: Part) -> Result<(), PlanRefusal> {
        let removal = self.removal_of(part)?;
        self.take_out(removal)
    }

    /// Where `point` would go.
    pub(crate) fn slot(
        &self,
        point: &NavPoint,
        before: Option<LegId>,
        numbers: &Numbers,
    ) -> Result<Slot, PlanRefusal> {
        let slot = match before {
            Some(id) => self.slot_before(id)?,
            None => self.slot_behind(Part::Enroute),
        };
        self.check_slot(slot, point, numbers)?;
        Ok(slot)
    }

    /// Where `point` would go behind the leg `after`.
    pub(crate) fn slot_after(
        &self,
        point: &NavPoint,
        after: LegId,
        numbers: &Numbers,
    ) -> Result<Slot, PlanRefusal> {
        let slot = self.place_after(after)?;
        self.check_slot(slot, point, numbers)?;
        Ok(slot)
    }

    /// Where any leg would go behind the leg `after`.
    pub(super) fn place_after(&self, after: LegId) -> Result<Slot, PlanRefusal> {
        let place = self.place_of(after).ok_or(PlanRefusal::NoSuchLeg)?;
        let leg = self.legs.get(place).ok_or(PlanRefusal::NoSuchLeg)?;
        let place = place.saturating_add(1);
        let is_last = self.places(leg.part()).end == place;
        let part = match leg.part() {
            Part::Origin if self.departure.is_some() => Part::BeforeDeparture,
            Part::Origin => Part::Enroute,
            Part::Departure if is_last => Part::Enroute,
            Part::Destination if self.destination.is_some() => return Err(PlanRefusal::EndsThere),
            Part::Approach => return Err(PlanRefusal::PartOfApproach),
            part => part,
        };
        Ok(Slot { place, part })
    }

    /// At the end of `part`.
    pub(super) fn slot_behind(&self, part: Part) -> Slot {
        let place = self.places(part).end;
        Slot { place, part }
    }

    pub(super) fn check_slot(
        &self,
        slot: Slot,
        point: &NavPoint,
        numbers: &Numbers,
    ) -> Result<(), PlanRefusal> {
        if !point.at.is_on_earth() {
            return Err(PlanRefusal::NotSound);
        }
        let is_beside = |place: Option<usize>| {
            let leg = place.and_then(|place| self.legs.get(place));
            // Procedures stay whole, so the crew may well begin at the point where one ends.
            let leg = leg.filter(|leg| leg.part() == slot.part || is_loose(leg.part()));
            let there = leg.and_then(PlanLeg::point);
            there.is_some_and(|there| there.ident == point.ident && there.at == point.at)
        };
        if is_beside(slot.place.checked_sub(1)) || is_beside(Some(slot.place)) {
            return Err(PlanRefusal::SamePoint);
        }
        if self.legs.len() >= LEGS {
            return Err(PlanRefusal::Full);
        }
        if !numbers.has(1) {
            return Err(PlanRefusal::NoNumber);
        }
        Ok(())
    }

    pub(super) fn slot_before(&self, id: LegId) -> Result<Slot, PlanRefusal> {
        let place = self.place_of(id).ok_or(PlanRefusal::NoSuchLeg)?;
        let leg = self.legs.get(place).ok_or(PlanRefusal::NoSuchLeg)?;
        let is_first = self.places(leg.part()).start == place;
        let behind = place
            .checked_sub(1)
            .and_then(|before| self.legs.get(before));
        let part = match leg.part() {
            Part::Origin => return Err(PlanRefusal::BeginsThere),
            Part::BeforeDeparture | Part::Enroute => leg.part(),
            Part::Departure | Part::Arrival if !is_first => leg.part(),
            Part::Departure => Part::BeforeDeparture,
            Part::Approach if !is_first => return Err(PlanRefusal::PartOfApproach),
            Part::Arrival | Part::Destination | Part::Approach => match behind.map(PlanLeg::part) {
                Some(Part::Arrival) => Part::Arrival,
                Some(Part::Destination) if self.has_airport_behind() => Part::Destination,
                Some(Part::Destination) => return Err(PlanRefusal::PartOfApproach),
                _ => Part::Enroute,
            },
        };
        Ok(Slot { place, part })
    }

    pub(crate) fn fill(
        &mut self,
        slot: Slot,
        point: NavPoint,
        numbers: &mut Numbers,
    ) -> Result<(), PlanRefusal> {
        self.fill_from(slot, point, LegSource::Own, numbers)
    }

    pub(super) fn fill_from(
        &mut self,
        slot: Slot,
        point: NavPoint,
        source: LegSource,
        numbers: &mut Numbers,
    ) -> Result<(), PlanRefusal> {
        let id = numbers.next().ok_or(PlanRefusal::NoNumber)?;
        let leg = PlanLeg::to(id, slot.part, point).from(source);
        let done = self.legs.insert(slot.place, leg);
        self.mark_changed(slot.part);
        done.map_err(|_| PlanRefusal::Full)
    }

    /// Where a crew hold for `id` should be inserted or updated.
    pub(crate) fn hold_target(
        &self,
        id: LegId,
        hold: &HoldSpec,
        numbers: &Numbers,
    ) -> Result<HoldTarget, PlanRefusal> {
        if !hold.is_sound() {
            return Err(PlanRefusal::NotSound);
        }
        let place = self.place_of(id).ok_or(PlanRefusal::NoSuchLeg)?;
        let leg = self.legs.get(place).ok_or(PlanRefusal::NoSuchLeg)?;
        if leg.is_crew_hold() {
            return Ok(HoldTarget::Replace(place));
        }
        let point = leg.ends_at().ok_or(PlanRefusal::NoPoint)?;
        if !point.at.is_on_earth() {
            return Err(PlanRefusal::NotSound);
        }
        let next_place = place.saturating_add(1);
        let has_hold = self
            .legs
            .get(next_place)
            .is_some_and(|next| next.is_crew_hold() && next.is_at(leg));
        if has_hold {
            return Ok(HoldTarget::Replace(next_place));
        }
        let part = match leg.part() {
            Part::Origin if self.departure.is_some() => Part::BeforeDeparture,
            Part::Origin => Part::Enroute,
            Part::Destination if self.destination.is_some() => return Err(PlanRefusal::EndsThere),
            Part::Approach => return Err(PlanRefusal::PartOfApproach),
            part => part,
        };
        if self.legs.len() >= LEGS {
            return Err(PlanRefusal::Full);
        }
        if !numbers.has(1) {
            return Err(PlanRefusal::NoNumber);
        }
        let slot = Slot {
            place: next_place,
            part,
        };
        Ok(HoldTarget::Insert {
            parent: place,
            slot,
        })
    }

    /// Inserts or replaces a crew hold according to `target`, returning the hold leg's id.
    pub(crate) fn apply_crew_hold(
        &mut self,
        target: HoldTarget,
        hold: &HoldSpec,
        numbers: &mut Numbers,
    ) -> Result<LegId, PlanRefusal> {
        match target {
            HoldTarget::Replace(place) => {
                let leg = self.legs.get_mut(place).ok_or(PlanRefusal::NoSuchLeg)?;
                let id = leg.id();
                let part = leg.part();
                leg.update_hold(hold);
                self.mark_changed(part);
                Ok(id)
            }
            HoldTarget::Insert { parent, slot } => {
                let point = self
                    .legs
                    .get(parent)
                    .and_then(PlanLeg::ends_at)
                    .cloned()
                    .ok_or(PlanRefusal::NoPoint)?;
                let id = numbers.next().ok_or(PlanRefusal::NoNumber)?;
                let hold_leg = PlanLeg::crew_hold(id, slot.part, point, hold);
                let done = self.legs.insert(slot.place, hold_leg);
                self.mark_changed(slot.part);
                done.map(|()| id).map_err(|_| PlanRefusal::Full)
            }
        }
    }

    /// What goes out with the leg `id`.
    pub(crate) fn removal(&self, id: LegId) -> Result<Removal, PlanRefusal> {
        let place = self.place_of(id).ok_or(PlanRefusal::NoSuchLeg)?;
        let leg = self.legs.get(place).ok_or(PlanRefusal::NoSuchLeg)?;
        let part = leg.part();
        if part == Part::Approach && self.is_on_final_course(place) {
            return Err(PlanRefusal::PartOfApproach);
        }
        let next = self.legs.get(place.saturating_add(1));
        let has_hold =
            !leg.is_crew_hold() && next.is_some_and(|next| next.is_crew_hold() && next.is_at(leg));
        let span = if has_hold { 2 } else { 1 };
        let same_part = has_hold && next.is_some_and(|next| next.part() == part);
        if self.places(part).len() > span && (!has_hold || same_part) {
            Ok(Removal::Legs {
                first: place,
                end: place.saturating_add(span),
                part,
            })
        } else if has_hold && !same_part {
            match self.removal_of(part)? {
                Removal::Part(part) => Ok(Removal::PartAndHold(part)),
                other => Ok(other),
            }
        } else {
            self.removal_of(part)
        }
    }

    /// What goes out with `part`.
    pub(crate) fn removal_of(&self, part: Part) -> Result<Removal, PlanRefusal> {
        let is_bound = match part {
            Part::Origin => self.departure.is_some(),
            Part::Destination => self.arrival.is_some() || self.approach.is_some(),
            _ => false,
        };
        if is_bound && self.ends_are_bound() {
            return Err(PlanRefusal::HasProcedure);
        }
        if self.places(part).is_empty() && !self.has_points_about(part) {
            return Err(PlanRefusal::NothingThere);
        }
        Ok(Removal::Part(part))
    }

    pub(crate) fn take_out(&mut self, removal: Removal) -> Result<(), PlanRefusal> {
        let part = match removal {
            Removal::Legs { first, end, part } => {
                let gone = self.legs.splice(first..end, &[]);
                self.mark_changed(part);
                return gone.map_err(|_| PlanRefusal::NoSuchLeg);
            }
            Removal::Part(part) => part,
            Removal::PartAndHold(part) => {
                let end = self.places(part).end;
                if self.legs.get(end).is_some_and(PlanLeg::is_crew_hold) {
                    let hold_part = self.legs.get(end).map(PlanLeg::part);
                    let _gone = self.legs.splice(end..end.saturating_add(1), &[]);
                    if let Some(hold_part) = hold_part {
                        self.mark_changed(hold_part);
                    }
                }
                part
            }
        };
        self.legs.retain(|leg| leg.part() != part);
        match part {
            Part::Origin => self.origin = None,
            Part::Destination => self.destination = None,
            Part::BeforeDeparture | Part::Enroute => {}
            Part::Departure => {
                self.departure = None;
                let places = self.places(Part::BeforeDeparture);
                let legs = self.legs.get_mut(places).unwrap_or_default();
                legs.iter_mut().for_each(PlanLeg::join_enroute);
            }
            Part::Arrival => {
                self.arrival = None;
                self.put_airport_back();
            }
            Part::Approach => {
                self.approach = None;
                self.give_airport_back();
            }
        }
        // The leg to the destination may come back. The legs that went have left room for it.
        self.put_end(Part::Destination)
    }

    /// Points stand about a procedure that is not there: a plan that was kept has them so until
    /// that is loaded.
    fn has_points_about(&self, part: Part) -> bool {
        match part {
            Part::Departure => !self.places(Part::BeforeDeparture).is_empty(),
            Part::Arrival => self.has_airport_behind(),
            _ => false,
        }
    }

    /// The leg at `place` is one from the final fix to the missed approach point.
    fn is_on_final_course(&self, place: usize) -> bool {
        let of = |role| self.legs.iter().position(|leg| leg.role() == role);
        match (of(FixRole::Final), of(FixRole::MissedApproachPoint)) {
            (Some(first), Some(last)) => (first..=last).contains(&place),
            (Some(only), None) | (None, Some(only)) => only == place,
            (None, None) => false,
        }
    }

    pub(super) const fn mark_changed(&mut self, part: Part) {
        let procedure = match part {
            Part::Departure => self.loaded(ProcedureKind::Departure),
            Part::Arrival => self.loaded(ProcedureKind::Arrival),
            Part::Approach => self.loaded(ProcedureKind::Approach),
            _ => return,
        };
        if let Some(procedure) = procedure {
            procedure.is_changed = true;
        }
    }
}

/// Legs of `part` stand alone, and none of a procedure.
pub(super) const fn is_loose(part: Part) -> bool {
    matches!(
        part,
        Part::Origin | Part::BeforeDeparture | Part::Enroute | Part::Destination
    )
}
