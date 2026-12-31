// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A plan flown the other way, and whether two plans are the same way.

use super::{Inverting, Placed, Plan, TurnedAirway};
use crate::altitude::CrewAltitude;
use crate::ends::PlanEnd;
use crate::leg::Part;
use crate::refusal::PlanRefusal;

impl<const LEGS: usize> Plan<LEGS> {
    /// Turns the plan round: it begins where it ended, and its points follow in the other order.
    /// Each keeps the number of its leg, and each airport its runway. Procedures lead one way
    /// only: [`PlanRules::inverting`](crate::PlanRules::inverting) says what becomes of them.
    ///
    /// # Errors
    ///
    /// It is empty, or a procedure in it is in the way.
    pub fn invert(&mut self) -> Result<(), PlanRefusal> {
        self.check_invert()?;
        self.turn_round()
    }

    pub(crate) fn check_invert(&self) -> Result<(), PlanRefusal> {
        if self.legs.is_empty() {
            return Err(PlanRefusal::NothingThere);
        }
        let approaches = self.approach.is_some();
        let has_procedure = approaches || self.arrival.is_some() || self.departure.is_some();
        let is_in_the_way = match self.rules.inverting {
            Inverting::NoProcedure => has_procedure,
            Inverting::NoApproach => approaches,
            Inverting::LeavesThemOut => false,
        };
        if is_in_the_way {
            return Err(PlanRefusal::HasProcedure);
        }
        Ok(())
    }

    pub(crate) fn turn_round(&mut self) -> Result<(), PlanRefusal> {
        self.legs.retain(|leg| leg.part() != Part::Approach);
        self.give_airport_back();
        self.put_airport_back();
        // The legs of both ends go first, so that there is room for them in their new places.
        self.legs.retain(|leg| {
            matches!(leg.part(), Part::BeforeDeparture | Part::Enroute) && !leg.is_crew_hold()
        });
        self.departure = None;
        self.arrival = None;
        self.approach = None;
        let places = 0..self.legs.len();
        let legs = self.legs.get_mut(places).unwrap_or_default();
        let keeps_airways = self.rules.turned_airway == TurnedAirway::StaysTogether;
        for leg in legs.iter_mut() {
            leg.join_enroute();
            leg.turn_source(keeps_airways);
            leg.set_altitude(CrewAltitude::Published);
        }
        legs.reverse();
        if keeps_airways {
            self.turn_airways();
        }
        core::mem::swap(&mut self.origin, &mut self.destination);
        for end in self.origin.iter_mut().chain(&mut self.destination) {
            end.altitude = CrewAltitude::Published;
        }
        self.put_end(Part::Origin)?;
        self.put_end(Part::Destination)
    }

    /// Whether `other` is the same way: the same ends and procedures, and legs that are flown
    /// alike to the same points. The numbers of the legs do not count, nor do the rules, nor what
    /// else is known of a point.
    #[must_use]
    pub fn is_same_way<const OTHERS: usize>(&self, other: &Plan<OTHERS>) -> bool {
        // The legs tell of the origin as well. That to the destination can be hidden by an approach.
        let legs = self.legs.iter().zip(other.legs.iter());
        self.legs.len() == other.legs.len()
            && legs.into_iter().all(|(a, b)| a.is_same_way(b))
            && is_same_end(self.destination.as_ref(), other.destination.as_ref())
            && match (&self.stood_for, &other.stood_for) {
                (Some(a), Some(b)) => a.is_same_way(b),
                (a, b) => a.is_none() && b.is_none(),
            }
            && self.departure == other.departure
            && self.arrival == other.arrival
            && self.approach == other.approach
    }
}

/// The same airport with the same runway, or none at both.
fn is_same_end(a: Option<&Placed>, b: Option<&Placed>) -> bool {
    let of = |end: &PlanEnd| {
        let runway = end.runway.map(|runway| (runway.ident, runway.threshold));
        (end.airport.ident, end.airport.at, runway)
    };
    a.map(|a| of(&a.end)) == b.map(|b| of(&b.end))
}
