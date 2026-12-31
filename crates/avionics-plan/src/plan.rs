// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The plan itself.

mod airway;
mod along;
mod altitude;
mod edit;
mod fill;
mod keep;
mod look_up;
mod row;
#[cfg(test)]
pub(crate) mod tests;
mod turn;

use core::ops::Range;

use avionics_base::memory::List;
use avionics_base::navdata::ProcedureKind;

use super::altitude::CrewAltitude;
use super::ends::PlanEnd;
use super::figures::{Before, Distance, LegFigures, along_row};
use super::leg::{Part, PlanLeg};
use super::numbers::LegId;
use super::procedure::LoadedProcedure;

pub use airway::PlanAirway;
pub(crate) use along::{Along, WayBack};
pub(crate) use edit::{HoldTarget, Removal, Slot};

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

/// What the procedures of a plan do when it is turned round. They lead one way only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Inverting {
    /// With any of them in it the plan is not turned round.
    NoProcedure,
    /// With an approach in it the plan is not turned round. The others are left out.
    NoApproach,
    /// They are left out.
    LeavesThemOut,
}

/// What becomes of the airways of a plan that is turned round. Whether they may be flown that way
/// only the database knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TurnedAirway {
    /// Its points stand for themselves.
    BecomesPoints,
    /// It stays one, and is entered where it was left, which is assumed. Not all of it does
    /// where it was entered at the origin or in a procedure.
    StaysTogether,
}

/// To what the airport of a procedure belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProcedureAirport {
    /// To that end of the plan. A procedure of another airport is refused, and so is a change of
    /// the airport while the procedure is there.
    AtTheEnd,
    /// To the procedure alone, for a deck whose plan is a row of points without ends. An airport
    /// in the row is a point like any other: it can go, and the procedure stays. A departure
    /// comes behind its airport, where the row has it, and an arrival and an approach behind the
    /// whole row. Only where the row ends with the airport of the arrival, that comes behind it:
    /// nobody flies to the airport first and then back to where the arrival begins. That it does
    /// so is assumed.
    ItsOwn,
    /// The same row, in which an approach stands for the airport the row ends with, whichever
    /// airport the approach leads to. That one is not flown to meanwhile. It comes back to the end
    /// of the row when the approach goes. An arrival comes before its airport also where that
    /// stands between other points. While there is an approach, it comes behind the whole row.
    ApproachStandsForLast,
}

/// What becomes of the missed approach that is flown when another approach is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MissedApproach {
    /// It goes with its approach.
    GoesWithIt,
    /// It stays before the new approach, and the flight goes on from it to that. So do those that
    /// stayed before it already. While none is flown, all of them go. This is so for
    /// [`Navigation::load`](crate::Navigation::load), which knows what is flown.
    StaysWhileFlown,
}

/// The rules in which decks differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlanRules {
    /// What becomes of the leg to the destination when an approach is loaded.
    pub destination: DestinationLeg,
    /// What is flown when a change of the plan takes the active leg out.
    pub active_removed: ActiveRemoved,
    /// What the procedures of a plan do when it is turned round.
    pub inverting: Inverting,
    /// What becomes of the airways of a plan that is turned round.
    pub turned_airway: TurnedAirway,
    /// To what the airport of a procedure belongs.
    pub procedure_airport: ProcedureAirport,
    /// What becomes of the missed approach that is flown when another approach is loaded.
    pub missed_approach: MissedApproach,
}

/// An end of the plan, with the number of its leg. The number stays while an approach stands in
/// the place of that leg.
#[derive(Debug, Clone, PartialEq)]
struct Placed {
    end: PlanEnd,
    id: LegId,
    /// Of its leg.
    altitude: CrewAltitude,
    /// Its airport was not found when it was looked up.
    is_locked: bool,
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
    /// The leg to the airport that the approach stands for.
    stood_for: Option<PlanLeg>,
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
            stood_for: None,
        }
    }

    /// The rules it is worked by.
    #[must_use]
    pub const fn rules(&self) -> &PlanRules {
        &self.rules
    }

    /// Takes over all of `other` but its rules, without a second plan on the stack.
    pub(crate) fn copy_from(&mut self, other: &Self) {
        self.legs.clone_from(&other.legs);
        self.origin.clone_from(&other.origin);
        self.destination.clone_from(&other.destination);
        self.departure = other.departure;
        self.arrival = other.arrival;
        self.approach = other.approach;
        self.stood_for.clone_from(&other.stood_for);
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

    /// The leg to the airport that the approach stands for, by the rule
    /// [`ProcedureAirport::ApproachStandsForLast`]. It is not in the plan while that is so, and
    /// comes back with the number it has.
    #[must_use]
    pub const fn stood_for(&self) -> Option<&PlanLeg> {
        self.stood_for.as_ref()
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

    /// The places of the legs to the landing: all but those of the missed approach behind it.
    #[must_use]
    pub fn to_landing(&self) -> Range<usize> {
        let last = self.legs.iter().rposition(|leg| !leg.is_missed());
        0..last.map_or(0, |last| last.saturating_add(1))
    }

    /// Where the missed approach ends in which the leg `id` lies. None: it is no such leg.
    pub(crate) fn missed_until(&self, id: LegId) -> Option<usize> {
        let place = self.place_of(id)?;
        let mut legs = self.legs.iter().skip(place);
        legs.next().filter(|leg| leg.is_missed())?;
        let more = legs.take_while(|leg| leg.is_missed()).count();
        Some(place.saturating_add(more).saturating_add(1))
    }
}
