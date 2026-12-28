// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The packs that a host has, as one database.

#[cfg(test)]
mod tests;

use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{
    Airport, Count, Database, Edition, Ended, Found, NavDb, NavDbError, NavPoint, NavaidMark,
    PointKind, Surface,
};

use crate::search::{Wanted, give, nearer_first};
use crate::{Airports, Waypoints};

/// The airports of one pack and the navaids and fixes of another, for a deck that asks one
/// database.
///
/// Each pack has an edition of its own, and they need not be of the same cycle: see
/// [`NavDb::editions`]. No airport comes twice, for [`Waypoints`] tells of none.
#[derive(Debug, Clone)]
pub struct Packs {
    airports: Airports,
    /// None where the host has no such pack; the program carries none within itself.
    waypoints: Option<Waypoints>,
}

impl Packs {
    /// The database out of these packs.
    #[must_use]
    pub const fn new(airports: Airports, waypoints: Option<Waypoints>) -> Self {
        Self {
            airports,
            waypoints,
        }
    }

    fn waypoints(&self) -> Result<&Waypoints, NavDbError> {
        self.waypoints.as_ref().ok_or(NavDbError::Missing)
    }

    /// Gives those `wanted` of both packs, the nearest to `near` first.
    fn give_nearest(
        &self,
        near: LatLon,
        wanted: Wanted<'_>,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let airports = self.airports.nearest_of(near, wanted)?;
        let Some(waypoints) = &self.waypoints else {
            return Ok(give(airports, |(_, point)| point, most, each).found());
        };
        let both = nearer_first(airports, waypoints.nearest_of(near, wanted)?);
        Ok(waypoints.found(give(both, |(_, point)| point, most, each)))
    }

    /// Both packs, the airports first.
    fn each(&self) -> impl Iterator<Item = &dyn NavDb> {
        let waypoints = self.waypoints.iter().map(|pack| pack as &dyn NavDb);
        core::iter::once(&self.airports as &dyn NavDb).chain(waypoints)
    }
}

impl NavDb for Packs {
    fn has(&self, database: Database) -> bool {
        self.each().any(|pack| pack.has(database))
    }

    fn editions(
        &self,
        each: &mut dyn FnMut(&Edition<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(usize::MAX);
        for pack in self.each() {
            let told = pack.editions(&mut |edition| count.give(|| each(edition)))?;
            count.after(told);
            if count.found().ended != Ended::All {
                break;
            }
        }
        Ok(count.found())
    }

    fn airport(&self, ident: &str, take: &mut dyn FnMut(&Airport<'_>)) -> Result<bool, NavDbError> {
        self.airports.airport(ident, take)
    }

    fn surface(&self, ident: &str) -> Result<Option<Surface>, NavDbError> {
        self.airports.surface(ident)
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
        if city {
            return self.airports.searching(text, city, near, most, each);
        }
        self.give_nearest(near, Wanted::Called(text), most, each)
    }

    fn nearest(
        &self,
        kind: PointKind,
        near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        match kind {
            PointKind::Airport => self.airports.nearest(kind, near, most, each),
            _ => self.waypoints()?.nearest(kind, near, most, each),
        }
    }

    /// The airports come before the others.
    fn within(
        &self,
        corners: [LatLon; 2],
        kinds: &[PointKind],
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(most);
        let mut is_answered = false;
        for pack in self.each() {
            let give = &mut |point: &NavPoint| count.give(|| each(point));
            match pack.within(corners, kinds, usize::MAX, give) {
                Ok(told) => count.after(told),
                // It has none of these kinds, and the other may.
                Err(NavDbError::Missing) => continue,
                Err(error) => return Err(error),
            }
            is_answered = true;
            if count.found().ended != Ended::All {
                break;
            }
        }
        if is_answered {
            Ok(count.found())
        } else {
            Err(NavDbError::Missing)
        }
    }

    fn navaid_marks(
        &self,
        corners: [LatLon; 2],
        most: usize,
        each: &mut dyn FnMut(&NavaidMark) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        self.waypoints()?.navaid_marks(corners, most, each)
    }
}
