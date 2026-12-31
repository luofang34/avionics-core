// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! From a plan to the way it is kept, and back.

use avionics_base::navdata::ProcedureKind;

use super::{Placed, Plan};
use crate::altitude::{CrewAltitude, StoredAltitude};
use crate::ends::PlanEnd;
use crate::leg::{Part, PlanLeg};
use crate::numbers::{LegId, Numbers};
use crate::refusal::PlanRefusal;
use crate::source::{AlongWay, LegSource, OnAirway};
use crate::stored::{StoredEnd, StoredLeg, StoredPlace, StoredPlan, StoredPoint, StoredSource};

const KINDS: [ProcedureKind; 3] = [
    ProcedureKind::Departure,
    ProcedureKind::Arrival,
    ProcedureKind::Approach,
];

impl<const LEGS: usize> Plan<LEGS> {
    /// Writes the plan into `stored`, in the place of all that is there but its name.
    pub fn store(&self, stored: &mut StoredPlan<LEGS>) {
        stored.clear();
        stored.origin = self.origin.as_ref().map(Placed::stored);
        stored.destination = self.destination.as_ref().map(Placed::stored);
        for procedure in KINDS.into_iter().filter_map(|kind| self.procedure(kind)) {
            stored.set_procedure(*procedure);
        }
        let mut airway = None;
        // An approach that is loaded again will stand for that airport again.
        let airport = self.airport_to_come();
        for leg in self.legs.iter().chain(&airport) {
            let leg = self.stored_leg(leg, &mut airway);
            // It has as many places as the plan.
            let _full = leg.map(|leg| stored.push(leg));
        }
    }

    /// Makes this the plan that `stored` tells of, by the rules it has. Every leg gets a new
    /// number.
    ///
    /// The procedures are named there and not loaded: load each with its legs from the database.
    /// Until then, points stand before a departure or behind an arrival that is not there. For one
    /// that is not found any more take its part out, and they stand in the enroute part.
    ///
    /// Points and airways are as they were when it was kept: see [`Self::look_up`] and
    /// [`Self::renew_airway`].
    ///
    /// # Errors
    ///
    /// One of its points is not on the Earth or is farther along the way than any leg is long, an
    /// altitude is none that a crew can give, or there is no room or there are no numbers for all of
    /// them.
    pub fn restore(
        &mut self,
        stored: &StoredPlan<LEGS>,
        numbers: &mut Numbers,
    ) -> Result<(), PlanRefusal> {
        let ends = [&stored.origin, &stored.destination];
        let ends = ends.map(|end| end.as_ref().map(StoredEnd::end));
        let is_sound = |end: &Option<PlanEnd>| end.as_ref().is_none_or(PlanEnd::is_sound);
        let legs = stored.legs.items();
        let is_there = |leg: &StoredLeg| leg.point.at.is_on_earth() && leg.source.is_sound();
        let are_there = legs.iter().all(is_there);
        let altitudes = legs.iter().map(|leg| leg.altitude);
        let of_ends = [&stored.origin, &stored.destination];
        let of_ends = of_ends.map(|end| end.as_ref().map(|end| end.altitude));
        let are_known = altitudes
            .chain(of_ends.into_iter().flatten())
            .all(StoredAltitude::is_sound);
        if !are_there || !are_known || !ends.iter().all(is_sound) {
            return Err(PlanRefusal::NotSound);
        }
        let count = legs.len().saturating_add(ends.iter().flatten().count());
        if count > LEGS {
            return Err(PlanRefusal::Full);
        }
        if !numbers.has(count) {
            return Err(PlanRefusal::NoNumber);
        }
        self.clear();
        let mut airway = None;
        for place in [
            StoredPlace::BeforeDeparture,
            StoredPlace::Enroute,
            StoredPlace::BehindArrival,
        ] {
            for leg in legs.iter().filter(|leg| leg.place == place) {
                let id = numbers.next().ok_or(PlanRefusal::NoNumber)?;
                let leg = leg.leg(id, &mut airway);
                self.legs.push(leg).map_err(|_| PlanRefusal::Full)?;
            }
        }
        let [origin, destination] = ends;
        self.origin = placed(origin, stored.origin.as_ref(), numbers)?;
        self.destination = placed(destination, stored.destination.as_ref(), numbers)?;
        self.put_end(Part::Origin)?;
        self.put_end(Part::Destination)
    }

    /// How a leg is kept. None: it is one of a procedure, or leads to an end of the plan.
    fn stored_leg(&self, leg: &PlanLeg, last: &mut Option<OnAirway>) -> Option<StoredLeg> {
        let place = match leg.part() {
            Part::BeforeDeparture => StoredPlace::BeforeDeparture,
            Part::Enroute => StoredPlace::Enroute,
            Part::Destination if self.destination.is_none() => StoredPlace::BehindArrival,
            _ => return None,
        };
        let source = match *leg.source() {
            LegSource::Own => StoredSource::Own,
            LegSource::Along(way) => StoredSource::Along { nm: way.nm },
            LegSource::Airway(on) => StoredSource::Airway {
                route: on.route,
                goes_on: last.replace(on) == Some(on),
            },
            LegSource::CrewHold { .. } => return None,
        };
        let altitude = match leg.crew_altitude() {
            CrewAltitude::Published => leg.altitude().into(),
            crew => crew,
        };
        Some(StoredLeg {
            point: StoredPoint {
                is_locked: leg.is_locked(),
                ..StoredPoint::of(leg.point()?)
            },
            place,
            source,
            altitude: altitude.into(),
        })
    }
}

impl StoredLeg {
    fn leg(&self, id: LegId, last: &mut Option<OnAirway>) -> PlanLeg {
        let part = match self.place {
            StoredPlace::BeforeDeparture => Part::BeforeDeparture,
            StoredPlace::Enroute => Part::Enroute,
            StoredPlace::BehindArrival => Part::Destination,
        };
        let source = match self.source {
            StoredSource::Own => LegSource::Own,
            StoredSource::Along { nm } => LegSource::Along(AlongWay {
                of: self.point.ident,
                nm,
            }),
            StoredSource::Airway { route, goes_on } => {
                let same = last.filter(|on| goes_on && on.route == route);
                let on = same.unwrap_or(OnAirway { route, loaded: id });
                *last = Some(on);
                LegSource::Airway(on)
            }
        };
        let mut leg = PlanLeg::to(id, part, self.point.point()).from(source);
        leg.set_locked(self.point.is_locked);
        leg.set_altitude(self.altitude.crew());
        leg
    }
}

impl Placed {
    fn stored(&self) -> StoredEnd {
        StoredEnd {
            airport: StoredPoint {
                is_locked: self.is_locked,
                ..StoredPoint::of(&self.end.airport)
            },
            runway: self.end.runway,
            altitude: self.altitude.into(),
        }
    }
}

impl StoredEnd {
    fn end(&self) -> PlanEnd {
        PlanEnd {
            airport: self.airport.point(),
            runway: self.runway,
        }
    }
}

fn placed(
    end: Option<PlanEnd>,
    stored: Option<&StoredEnd>,
    numbers: &mut Numbers,
) -> Result<Option<Placed>, PlanRefusal> {
    let Some((end, stored)) = end.zip(stored) else {
        return Ok(None);
    };
    let id = numbers.next().ok_or(PlanRefusal::NoNumber)?;
    let is_locked = stored.airport.is_locked;
    Ok(Some(Placed {
        end,
        id,
        altitude: stored.altitude.crew(),
        is_locked,
    }))
}
