// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The plan itself.

mod edit;
mod fill;
#[cfg(test)]
pub(crate) mod tests;

use core::ops::Range;

use avionics_base::memory::List;
use avionics_base::navdata::ProcedureKind;

use super::ends::PlanEnd;
use super::figures::{Before, Distance, LegFigures, along_row};
use super::leg::{Part, PlanLeg};
use super::numbers::LegId;
use super::procedure::LoadedProcedure;

pub(crate) use edit::{Removal, Slot};

/// What becomes of the leg to the destination when an approach is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DestinationLeg {
    /// The approach stands in its place.
    GivesWay,
    /// It is flown over, and the approach follows it. With an arrival in the plan, which leads to
    /// the approach, it gives way all the same.
    StaysBeforeApproach,
}

/// What is flown when a change of the plan takes the active leg out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActiveRemoved {
    /// Direct to the point where it ended, which is not in the plan any more. That goes on until
    /// the crew chooses something else. A leg without a point is left for the one that follows.
    DirectToIt,
    /// The leg that follows it in the plan. Nothing, if none does.
    NextLeg,
}

/// The rules in which decks differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlanRules {
    /// What becomes of the leg to the destination when an approach is loaded.
    pub destination: DestinationLeg,
    /// What is flown when a change of the plan takes the active leg out.
    pub active_removed: ActiveRemoved,
}

/// An end of the plan, with the number of its leg. The number stays while an approach stands in
/// the place of that leg.
#[derive(Debug, Clone, PartialEq)]
struct Placed {
    end: PlanEnd,
    id: LegId,
}

/// A flight plan of up to `LEGS` legs, those to its two ends among them.
///
/// Its legs lie in one row, in the order they are flown and so in that of their [`Part`]s. A part
/// without legs is still there to be shown.
///
/// A change is made whole or refused with its reason, and then nothing has changed. A leg that is
/// new gets a new number, and one that stays keeps its own.
///
/// It is large, half a kilobyte for each leg it has room for. Make it in a static, or behind a
/// pointer, and hand it on by reference.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan<const LEGS: usize> {
    rules: PlanRules,
    legs: List<PlanLeg, LEGS>,
    origin: Option<Placed>,
    destination: Option<Placed>,
    departure: Option<LoadedProcedure>,
    arrival: Option<LoadedProcedure>,
    approach: Option<LoadedProcedure>,
}

impl<const LEGS: usize> Plan<LEGS> {
    /// A plan with nothing in it that is worked by `rules`, and room for all its legs from the
    /// start.
    #[must_use]
    pub const fn new(rules: PlanRules) -> Self {
        Self {
            rules,
            legs: List::with_places([const { PlanLeg::SPARE }; LEGS]),
            origin: None,
            destination: None,
            departure: None,
            arrival: None,
            approach: None,
        }
    }

    /// The rules it is worked by.
    #[must_use]
    pub const fn rules(&self) -> &PlanRules {
        &self.rules
    }

    /// Its legs in the order they are flown.
    #[must_use]
    pub fn legs(&self) -> &[PlanLeg] {
        self.legs.items()
    }

    /// The legs of `part`, which may be none.
    #[must_use]
    pub fn part(&self, part: Part) -> &[PlanLeg] {
        self.legs.get(self.places(part)).unwrap_or_default()
    }

    /// The places of the legs of `part`. Those of an empty part lie where a leg of it would come.
    #[must_use]
    pub fn places(&self, part: Part) -> Range<usize> {
        let first = self.legs.partition_point(|leg| leg.part() < part);
        let end = self.legs.partition_point(|leg| leg.part() <= part);
        first..end
    }

    /// The place of the leg `id`. None: it is not in the plan, or not any more.
    #[must_use]
    pub fn place_of(&self, id: LegId) -> Option<usize> {
        self.legs.iter().position(|leg| leg.id() == id)
    }

    /// Where it begins.
    #[must_use]
    pub fn origin(&self) -> Option<&PlanEnd> {
        self.origin.as_ref().map(|placed| &placed.end)
    }

    /// Where it ends, also while an approach leads there.
    #[must_use]
    pub fn destination(&self) -> Option<&PlanEnd> {
        self.destination.as_ref().map(|placed| &placed.end)
    }

    /// The procedure of `kind` in it.
    #[must_use]
    pub const fn procedure(&self, kind: ProcedureKind) -> Option<&LoadedProcedure> {
        match kind {
            ProcedureKind::Departure => self.departure.as_ref(),
            ProcedureKind::Arrival => self.arrival.as_ref(),
            ProcedureKind::Approach => self.approach.as_ref(),
        }
    }

    /// Course and distance of every leg, in their order.
    pub fn figures(&self) -> impl Iterator<Item = LegFigures> {
        along_row(&self.legs, Before::Nothing)
    }

    /// The way along the legs at `places`, each from the end of the one before it. Places the
    /// plan does not have add nothing.
    #[must_use]
    pub fn distance(&self, places: Range<usize>) -> Distance {
        let legs = self.figures().take(places.end).skip(places.start);
        Distance::along(legs)
    }

    /// The places of the legs to the landing: all but those of the missed approach.
    #[must_use]
    pub fn to_landing(&self) -> Range<usize> {
        let missed = |leg: &PlanLeg| leg.part() == Part::Approach && leg.role().is_missed();
        let first = self.legs.iter().position(missed);
        0..first.unwrap_or(self.legs.len())
    }
}
