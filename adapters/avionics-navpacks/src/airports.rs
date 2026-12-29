// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The airports of a pack, and the questions they answer.

#[cfg(test)]
pub(crate) mod tests;
mod told;

use alloc::vec::Vec;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{
    Airport, AirportMark, Count, Database, Edition, Found, NavDb, NavDbError, NavPoint, PointKind,
    Surface,
};
use flightbag_core::airport::AirportRecord;
use flightbag_core::{AirportDatabase, AuthoritySource};

use crate::dates::{self, Dates};
use crate::search::{Wanted, between, give, has_in_it, nearest_first};

const COVERAGE: &str = "Airports";

/// The airports, runways and radio frequencies of a pack.
#[derive(Debug, Clone)]
pub struct Airports {
    pack: AirportDatabase,
    dates: Option<Dates>,
    /// The places of the records in the order of their identifiers. A deck asks for an airport by its
    /// identifier for each of those that a search has found.
    by_ident: Vec<usize>,
}

impl Airports {
    /// Those that the program carries within itself, for a host that has nothing newer. **A deck
    /// should prefer a pack that was fetched**, with [`Self::read`].
    ///
    /// They grow old with the program. The American ones of the revision of Flightbag that this
    /// workspace pins are of 26 November 2026, and their edition ended on 24 December 2026. What
    /// [`NavDb::editions`] gives has these dates, so a deck can say that they are out of date.
    ///
    /// # Errors
    ///
    /// [`NavDbError::Unreadable`] if they cannot be read.
    pub fn built_in() -> Result<Self, NavDbError> {
        flightbag_airports::decode_builtin().map_or(Err(NavDbError::Unreadable), Self::of)
    }

    /// Those of a pack that the host has read.
    ///
    /// # Errors
    ///
    /// [`NavDbError::Unreadable`] if it is damaged, of another kind, or empty.
    pub fn read(pack: &[u8]) -> Result<Self, NavDbError> {
        // Flightbag's own reader adds an airport that the pack may not have.
        AirportDatabase::decode_pack(pack).map_or(Err(NavDbError::Unreadable), Self::of)
    }

    fn of(pack: AirportDatabase) -> Result<Self, NavDbError> {
        if pack.is_empty() {
            return Err(NavDbError::Unreadable);
        }
        // Those elsewhere have dates too, but none that ends.
        let american = pack.records().iter();
        let american = american.filter(|record| record.authority == AuthoritySource::FaaNasr);
        let oldest = american.map(|record| record.effective_ymd).min();
        let dates = oldest.and_then(Dates::beginning);
        let mut by_ident: Vec<_> = (0..pack.records().len()).collect();
        // Of several with one identifier the first in the pack stays the first.
        by_ident.sort_by_key(|at| pack.records().get(*at).map(ident_of));
        Ok(Self {
            pack,
            dates,
            by_ident,
        })
    }

    /// The one shown as `ident`. Its other codes are not looked at: another airport may have
    /// the same as its first.
    fn one(&self, ident: &str) -> Result<&AirportRecord, NavDbError> {
        let record = |at: &usize| self.pack.records().get(*at);
        let before = |at: &usize| record(at).is_some_and(|record| ident_of(record) < ident);
        let from = self.by_ident.partition_point(before);
        let found = self.by_ident.get(from).and_then(record);
        let found = found.filter(|record| ident_of(record) == ident);
        found.ok_or(NavDbError::NotCovered)
    }

    /// Whether `record` is one of those `wanted`.
    fn is_wanted(record: &AirportRecord, wanted: Wanted<'_>) -> bool {
        match wanted {
            Wanted::Named(ident) => ident_of(record) == ident,
            Wanted::StartingWith(prefix) => ident_of(record).starts_with(prefix),
            Wanted::Called(text) => has_in_it(&record.name, text),
            Wanted::InCity(text) => has_in_it(&record.municipality, text),
            Wanted::Of(kind) => kind == PointKind::Airport,
        }
    }

    /// Those `wanted`, the nearest to `near` first, and how far away each is. None for one that
    /// cannot be told.
    pub(crate) fn nearest_of(
        &self,
        near: LatLon,
        wanted: Wanted<'_>,
    ) -> Result<impl Iterator<Item = (f64, Option<NavPoint>)>, NavDbError> {
        let all = self.pack.records().iter();
        let all = all.filter(move |record| Self::is_wanted(record, wanted));
        let found = nearest_first(all, near, |record| told::place(record))?;
        Ok(found.map(|(nm, record)| (nm, told::point(record))))
    }

    fn give_nearest(
        &self,
        near: LatLon,
        wanted: Wanted<'_>,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let found = self.nearest_of(near, wanted)?;
        Ok(give(found, |(_, point)| point, most, each).found())
    }
}

/// The identifier under which `record` is shown.
fn ident_of(record: &AirportRecord) -> &str {
    record.ids.primary.as_str()
}

impl NavDb for Airports {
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

    fn airport(&self, ident: &str, take: &mut dyn FnMut(&Airport<'_>)) -> Result<bool, NavDbError> {
        told::airport(self.one(ident)?, take)?;
        Ok(true)
    }

    fn surface(&self, ident: &str) -> Result<Option<Surface>, NavDbError> {
        let mut surface = None;
        self.airport(ident, &mut |airport| {
            surface = Some(AirportMark::of(airport, None).surface);
        })?;
        Ok(surface)
    }

    fn named(
        &self,
        ident: &str,
        near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        self.give_nearest(near, Wanted::Named(ident), most, each)
    }

    fn starting_with(
        &self,
        prefix: &str,
        near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        self.give_nearest(near, Wanted::StartingWith(prefix), most, each)
    }

    fn searching(
        &self,
        text: &str,
        city: bool,
        near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let wanted = if city {
            Wanted::InCity(text)
        } else {
            Wanted::Called(text)
        };
        self.give_nearest(near, wanted, most, each)
    }

    fn nearest(
        &self,
        kind: PointKind,
        near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        if kind != PointKind::Airport {
            return Err(NavDbError::Missing);
        }
        self.give_nearest(near, Wanted::Of(kind), most, each)
    }

    fn within(
        &self,
        corners: [LatLon; 2],
        kinds: &[PointKind],
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        if !kinds.contains(&PointKind::Airport) {
            return Err(NavDbError::Missing);
        }
        let all = self.pack.records().iter();
        let mut found: Vec<_> = all
            .filter(|record| between(told::place(record), corners))
            .collect();
        found.sort_by(|one, other| {
            let tier = (one.tier as u8).cmp(&(other.tier as u8));
            tier.then(other.longest_runway_m.total_cmp(&one.longest_runway_m))
        });
        Ok(give(found.into_iter(), told::point, most, each).found())
    }
}
