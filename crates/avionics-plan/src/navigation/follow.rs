// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The active leg after a change of the plan.

use avionics_base::memory::List;

use super::{ActiveLeg, Direct, Here, Navigation};
use crate::leg::{Part, PlanLeg};
use crate::numbers::LegId;
use crate::plan::ActiveRemoved;

/// Where the flight stands in a plan that is about to change.
pub(super) struct Stand<const LEGS: usize> {
    /// The leg of the plan that is flown.
    leg: PlanLeg,
    /// Its place.
    place: usize,
    /// The numbers of all legs, in their order.
    ids: List<LegId, LEGS>,
}

impl PlanLeg {
    /// As it is flown: `direct`, or as the plan has it.
    pub(super) fn flown(&self, direct: Option<Direct>) -> Self {
        let Some(direct) = direct else {
            return self.as_flown();
        };
        let mut leg = self.directly(direct.course_deg);
        if let Some(limit) = direct.altitude {
            leg.set_altitude(limit);
        }
        leg
    }
}

impl<const LEGS: usize> Navigation<LEGS> {
    /// None when no leg of the plan is flown.
    pub(super) fn stand(&self) -> Option<Stand<LEGS>> {
        let place = self.active_place()?;
        let leg = self.plan.legs().get(place)?.clone();
        let mut ids = List::new();
        for leg in self.plan.legs() {
            // It has as many places as the plan.
            ids.push(leg.id()).ok()?;
        }
        Some(Stand { leg, place, ids })
    }

    /// The plan has changed, in which the flight stood as `was`.
    pub(super) fn follow(&mut self, was: Option<Stand<LEGS>>, here: Here) {
        let Some(active) = self.active.take() else {
            return;
        };
        let there = self.plan.place_of(active.leg.id());
        if let Some(leg) = there.and_then(|there| self.plan.legs().get(there)) {
            // It began somewhere already: what stands before it now does not move its line.
            let leg = leg.flown(active.direct);
            self.active = Some(ActiveLeg { leg, ..active });
            return;
        }
        let Some(was) = was else {
            // A point outside the plan is flown to, whatever becomes of the plan.
            self.active = Some(active);
            return;
        };
        if let Some(leg) = self.loaded_again(&was) {
            let leg = leg.flown(active.direct);
            self.active = Some(ActiveLeg { leg, ..active });
            return;
        }
        let is_direct = self.plan.rules().active_removed == ActiveRemoved::DirectToIt;
        if is_direct && active.leg.ends_at().is_some() {
            let direct = active.direct.unwrap_or_default();
            self.active = Some(ActiveLeg {
                leg: active.leg.flown(Some(direct)),
                // One that was flown direct to already goes on along its line.
                from: active.direct.map_or(here.at, |_| active.from),
                direct: Some(direct),
            });
        } else if let Some(next) = self.next_after(&was) {
            self.fly(next, here.at);
        }
    }

    /// A new leg to the same point in the same part.
    fn loaded_again(&self, was: &Stand<LEGS>) -> Option<&PlanLeg> {
        let mut legs = self.plan.part(was.leg.part()).iter();
        legs.find(|leg| leg.ends_as(&was.leg) && !was.ids.contains(&leg.id()))
    }

    /// The place of the leg that follows the one that is gone: the first behind all those that lay
    /// behind already.
    fn next_after(&self, was: &Stand<LEGS>) -> Option<usize> {
        let behind = was.ids.get(..was.place)?;
        let mut legs = self.plan.legs().iter();
        let last = legs.rposition(|leg| behind.contains(&leg.id()));
        let from = last.map_or(0, |last| last.saturating_add(1));
        let mut legs = self.plan.legs().iter().enumerate().skip(from);
        let next = legs.find(|(_, leg)| leg.part() != Part::Origin);
        next.map(|(place, _)| place)
    }
}
