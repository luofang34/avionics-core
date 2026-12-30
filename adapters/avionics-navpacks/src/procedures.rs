// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Departures, arrivals and approaches, out of the text file of the American aviation authority in
//! which every leg is a record.

mod error;
mod header;
mod heads;
mod legs;
mod levels;
mod localizers;
#[cfg(test)]
pub(crate) mod tests;
mod title;

use alloc::string::String;
use alloc::vec::Vec;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{
    AirportFrequency, Count, Database, Edition, FinalStation, Found, MOST_PROCEDURE_LEGS, NavDb,
    NavDbError, NavPoint, PathPoint, PlaceName, ProcedureHead, ProcedureLeg,
};

use crate::dates::{self, Dates};
use crate::sums::is_listed;

pub use error::ProcedureError;
pub use legs::LegProblem;
use legs::{PublishedLeg, PublishedLegs, Route};
use localizers::Localizers;
pub use title::ApproachName;

const COVERAGE: &str = "Procedures, US";

/// What a stretch of a procedure is.
const RUNWAY_PHASE: u8 = 0;
const COMMON_PHASE: u8 = 1;
const ENROUTE_PHASE: u8 = 2;

/// The channel by which a crew finds an approach that satellites guide as finely as a localizer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SatelliteChannel {
    /// Its number, of five figures.
    pub number: u32,
    /// What the chart calls the path, `W01A`.
    pub ident: String,
}

/// The procedures of the United States, from the text file `FAACIFP18`.
///
/// - Each runway that has legs of its own in a departure or an arrival is a procedure of its own.
///   All of one departure have the same title, and none has a runway where it serves every one.
/// - A leg is made of its record when it is asked for. One that cannot be made out is an error of
///   the ways through its procedure that it is on, and of no other: see [`Self::legs`].
/// - What the avionics have no words for is told here only: [`Self::satellite_channel`].
#[derive(Debug, Clone)]
pub struct Procedures {
    published: PublishedLegs,
    localizers: Localizers,
    dates: Option<Dates>,
}

impl Procedures {
    /// Those of `text`, a file that the host has read. The text itself is not kept. `sha256_hex` is
    /// what a list says of the file, in 64 hexadecimal digits, where there is one.
    ///
    /// # Errors
    ///
    /// It is not the listed file, of another kind, not as long as its first line says, or has no
    /// procedure.
    pub fn read(text: &[u8], sha256_hex: Option<&str>) -> Result<Self, ProcedureError> {
        if !is_listed(text, sha256_hex) {
            return Err(ProcedureError::Sum);
        }
        let cycle = header::cycle_of_whole(text)?;
        Ok(Self {
            published: PublishedLegs::read(text)?,
            localizers: Localizers::of(header::lines(text)),
            dates: Dates::of_cycle(cycle),
        })
    }

    /// From when until when a file is in force that begins with `head`, its first line, in seconds
    /// from 1970. None where it is of another kind, or of a cycle that there is not.
    #[must_use]
    pub fn window_utc_s(head: &[u8]) -> Option<[i64; 2]> {
        let dates = header::cycle_of(head).and_then(Dates::of_cycle)?;
        Some(dates.window_utc_s())
    }

    /// The legs of the procedure `key` of `airport` from or to `transition`, as
    /// [`NavDb::procedure`] gives them, or what is wrong with one of them. None: there is no such
    /// procedure or transition, or no way through it without a transition.
    ///
    /// # Errors
    ///
    /// One of the legs cannot be made out, or there are more than [`MOST_PROCEDURE_LEGS`].
    pub fn legs(
        &self,
        airport: &str,
        key: &str,
        transition: Option<&str>,
    ) -> Result<Option<Vec<ProcedureLeg>>, ProcedureError> {
        let chosen = heads::chosen(&self.published, airport, key)
            .filter(|chosen| transition.is_none_or(|ident| chosen.has_transition(ident)));
        let Some(chosen) = chosen else {
            return Ok(None);
        };
        let route = Route {
            runway: chosen.runway,
            transition,
        };
        let name = chosen.name;
        let legs = self
            .published
            .of(airport, name.kind(), name.ident(), route)?;
        if legs.len() > MOST_PROCEDURE_LEGS {
            return Err(name.too_long());
        }
        let legs: Vec<_> = legs.into_iter().map(with_point).collect();
        Ok(Some(legs).filter(|legs| !legs.is_empty()))
    }

    /// Lends the localizers of `airport` as its frequencies have them: `ILS 04R`, by runway. Where
    /// two lead to one runway, each has its identifier behind it. One that nobody can read is left
    /// out, and the others that could be taken for it have theirs too. None at all where the file
    /// has none for that airport.
    pub fn localizers<T>(
        &self,
        airport: &str,
        take: impl FnOnce(&[AirportFrequency<'_>]) -> T,
    ) -> T {
        self.localizers.lend(airport, take)
    }

    /// The channel of the approach `key` of `airport`, where the file has one.
    #[must_use]
    pub fn satellite_channel(&self, airport: &str, key: &str) -> Option<SatelliteChannel> {
        self.published.satellite_channel(airport, key)
    }

    /// Whether the file tells of `airport`: it has one that has no procedure as well.
    fn covers(&self, airport: &str) -> Result<(), NavDbError> {
        if self.published.has_airport(airport) {
            Ok(())
        } else {
            Err(NavDbError::NotCovered)
        }
    }
}

fn with_point(published: PublishedLeg) -> ProcedureLeg {
    let PublishedLeg {
        leg, kind, facts, ..
    } = published;
    let facts = facts.unwrap_or_default();
    let point = leg.fix().map(|fix| NavPoint {
        name: PlaceName::new(&facts.name).unwrap_or_default(),
        khz: facts.khz,
        elevation_ft: facts.elevation_ft,
        ..NavPoint::new(fix.ident, kind, fix.at)
    });
    ProcedureLeg { leg, point }
}

impl NavDb for Procedures {
    fn has(&self, database: Database) -> bool {
        database == Database::Navigation
    }

    fn editions(
        &self,
        each: &mut dyn FnMut(&Edition<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(usize::MAX);
        let edition = match &self.dates {
            Some(dates) => dates.edition(COVERAGE),
            None => dates::undated(COVERAGE),
        };
        // Whoever asked for more than one gets no more either way.
        let _enough = count.give(|| each(&edition));
        Ok(count.found())
    }

    /// Departures, arrivals, then approaches, each by title and runway.
    fn procedures(
        &self,
        ident: &str,
        most: usize,
        each: &mut dyn FnMut(&ProcedureHead<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(most);
        if self.covers(ident).is_err() {
            count.uncovered();
        }
        let (heads, lost) = heads::of_airport(&self.published, ident);
        for _ in 0..lost {
            count.leave_out();
        }
        for head in &heads {
            if count.give(|| head.lend(&mut *each)).is_break() {
                break;
            }
        }
        Ok(count.found())
    }

    fn procedure(
        &self,
        ident: &str,
        key: &str,
        transition: Option<&str>,
        each: &mut dyn FnMut(&ProcedureLeg),
    ) -> Result<bool, NavDbError> {
        self.covers(ident)?;
        let legs = self.legs(ident, key, transition);
        let legs = legs.map_err(|error| match error {
            ProcedureError::TooLong { .. } => NavDbError::TooLong,
            _ => NavDbError::Unreadable,
        });
        let Some(legs) = legs? else {
            return Ok(false);
        };
        legs.iter().for_each(each);
        Ok(true)
    }

    fn path_point(&self, ident: &str, key: &str) -> Result<Option<PathPoint>, NavDbError> {
        self.covers(ident)?;
        let point = self.published.path_point(ident, key);
        point.map_err(|_| NavDbError::Unreadable)
    }

    fn final_station(&self, ident: &str, key: &str) -> Result<Option<FinalStation>, NavDbError> {
        self.covers(ident)?;
        let station = self.published.final_station(ident, key);
        station.map_err(|_| NavDbError::Unreadable)
    }

    fn localizer(&self, ident: &str, near: LatLon) -> Result<Option<LatLon>, NavDbError> {
        if !near.is_on_earth() {
            return Err(NavDbError::NotCovered);
        }
        let mut nearest: Option<LatLon> = None;
        for antenna in self.published.localizers(ident) {
            // The damaged one can be the one that is asked for.
            let at = antenna.map_err(|_| NavDbError::Unreadable)?;
            let is_nearer = |other: LatLon| at.distance_nm(near) < other.distance_nm(near);
            if nearest.is_none_or(is_nearer) {
                nearest = Some(at);
            }
        }
        Ok(nearest)
    }
}
