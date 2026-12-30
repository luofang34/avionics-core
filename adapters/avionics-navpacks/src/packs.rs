// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The packs that a host has, as one database.

#[cfg(test)]
mod tests;

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{
    Airport, AirportFrequency, Airspace, AirspaceId, Count, Database, Edition, Ended, FinalStation,
    Found, NavDb, NavDbError, NavPoint, NavaidMark, Obstacle, PathPoint, PointKind, ProcedureHead,
    ProcedureLeg, Surface,
};

use crate::search::{Wanted, give, nearer_first};
use crate::{Airports, Airspaces, Obstacles, Procedures, TerrainHeights, Waypoints};

/// The airports of one pack, the navaids and fixes of another, the procedures of a text file, and
/// optionally airspaces, obstacles and terrain heights, for a deck that asks one database.
///
/// Each pack has an edition of its own, and they need not be of the same cycle: see
/// [`NavDb::editions`]. No airport comes twice, for [`Waypoints`] tells of none.
#[derive(Clone)]
pub struct Packs {
    airports: Airports,
    /// None where the host has no such pack; the program carries none within itself.
    waypoints: Option<Waypoints>,
    /// None where the host has no such file.
    procedures: Option<Procedures>,
    /// None where the host has no airspace archive.
    airspaces: Option<Airspaces>,
    /// None where the host has no obstacle file.
    obstacles: Option<Obstacles>,
    /// None where the host provides no terrain heights.
    terrain: Option<Arc<dyn TerrainHeights>>,
}

impl fmt::Debug for Packs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Packs")
            .field("airports", &self.airports)
            .field("waypoints", &self.waypoints)
            .field("procedures", &self.procedures)
            .field("airspaces", &self.airspaces)
            .field("obstacles", &self.obstacles)
            .field("has_terrain", &self.terrain.is_some())
            .finish()
    }
}

impl Packs {
    /// The database out of these packs.
    #[must_use]
    pub const fn new(airports: Airports, waypoints: Option<Waypoints>) -> Self {
        Self {
            airports,
            waypoints,
            procedures: None,
            airspaces: None,
            obstacles: None,
            terrain: None,
        }
    }

    /// The same with these procedures. The frequencies of an airport then have its localizers behind
    /// the others.
    #[must_use]
    pub fn with_procedures(self, procedures: Option<Procedures>) -> Self {
        Self { procedures, ..self }
    }

    /// The same with these airspaces.
    #[must_use]
    pub fn with_airspaces(self, airspaces: Option<Airspaces>) -> Self {
        Self { airspaces, ..self }
    }

    /// The same with these obstacles.
    #[must_use]
    pub fn with_obstacles(self, obstacles: Option<Obstacles>) -> Self {
        Self { obstacles, ..self }
    }

    /// The same with these terrain heights.
    #[must_use]
    pub fn with_terrain(self, terrain: Option<Arc<dyn TerrainHeights>>) -> Self {
        Self { terrain, ..self }
    }

    /// What the procedures were read into, for what a deck has no question for, such as a
    /// [channel](Procedures::satellite_channel).
    ///
    /// # Errors
    ///
    /// [`NavDbError::Missing`] without them.
    pub fn published(&self) -> Result<&Procedures, NavDbError> {
        self.procedures.as_ref().ok_or(NavDbError::Missing)
    }

    fn waypoints(&self) -> Result<&Waypoints, NavDbError> {
        self.waypoints.as_ref().ok_or(NavDbError::Missing)
    }

    fn airspaces_ref(&self) -> Result<&Airspaces, NavDbError> {
        self.airspaces.as_ref().ok_or(NavDbError::Missing)
    }

    fn obstacles_ref(&self) -> Result<&Obstacles, NavDbError> {
        self.obstacles.as_ref().ok_or(NavDbError::Missing)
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

    /// All that there are, the airports first.
    fn each(&self) -> impl Iterator<Item = &dyn NavDb> {
        let waypoints = self.waypoints.iter().map(|pack| pack as &dyn NavDb);
        let procedures = self.procedures.iter().map(|read| read as &dyn NavDb);
        let airspaces = self.airspaces.iter().map(|read| read as &dyn NavDb);
        let obstacles = self.obstacles.iter().map(|read| read as &dyn NavDb);
        let airports = core::iter::once(&self.airports as &dyn NavDb);
        airports
            .chain(waypoints)
            .chain(procedures)
            .chain(airspaces)
            .chain(obstacles)
    }
}

impl NavDb for Packs {
    fn has(&self, database: Database) -> bool {
        (database == Database::Terrain && self.terrain.is_some())
            || self.each().any(|pack| pack.has(database))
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
        let Some(procedures) = &self.procedures else {
            return self.airports.airport(ident, take);
        };
        procedures.localizers(ident, |localizers| {
            self.airports.airport(ident, &mut |airport| {
                let all = airport.frequencies.iter().chain(localizers);
                let frequencies: Vec<_> = all.copied().collect();
                take(&Airport {
                    frequencies: &frequencies,
                    ..airport.clone()
                });
            })
        })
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

    fn localizer(&self, ident: &str, near: LatLon) -> Result<Option<LatLon>, NavDbError> {
        self.published()?.localizer(ident, near)
    }

    fn procedures(
        &self,
        ident: &str,
        most: usize,
        each: &mut dyn FnMut(&ProcedureHead<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        self.published()?.procedures(ident, most, each)
    }

    fn procedure(
        &self,
        ident: &str,
        key: &str,
        transition: Option<&str>,
        each: &mut dyn FnMut(&ProcedureLeg),
    ) -> Result<bool, NavDbError> {
        self.published()?.procedure(ident, key, transition, each)
    }

    fn path_point(&self, ident: &str, key: &str) -> Result<Option<PathPoint>, NavDbError> {
        self.published()?.path_point(ident, key)
    }

    fn final_station(&self, ident: &str, key: &str) -> Result<Option<FinalStation>, NavDbError> {
        self.published()?.final_station(ident, key)
    }

    fn airspaces(
        &self,
        near: LatLon,
        radius_nm: f64,
        most: usize,
        each: &mut dyn FnMut(&Airspace<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let terrain = self.terrain.as_deref();
        self.airspaces_ref()?.airspaces_near(
            near,
            radius_nm,
            |at| terrain.and_then(|t| t.height_msl_ft(at)),
            most,
            each,
        )
    }

    fn airspace_ahead_nm(
        &self,
        id: AirspaceId,
        from: LatLon,
        course_deg: f64,
        most_nm: f64,
    ) -> Result<Option<f64>, NavDbError> {
        self.airspaces_ref()?
            .airspace_ahead_nm(id, from, course_deg, most_nm)
    }

    fn airspace_outline(
        &self,
        id: AirspaceId,
        coarse_nm: f64,
        each: &mut dyn FnMut(&[LatLon]) -> ControlFlow<()>,
    ) -> Result<(), NavDbError> {
        self.airspaces_ref()?.airspace_outline(id, coarse_nm, each)
    }

    fn airspace_frequencies(
        &self,
        id: AirspaceId,
        most: usize,
        each: &mut dyn FnMut(&AirportFrequency<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        self.airspaces_ref()?.airspace_frequencies(id, most, each)
    }

    fn obstacles(
        &self,
        near: LatLon,
        radius_nm: f64,
        most: usize,
        each: &mut dyn FnMut(&Obstacle) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        self.obstacles_ref()?.obstacles(near, radius_nm, most, each)
    }

    fn terrain_ft(&self, at: LatLon) -> Result<Option<f64>, NavDbError> {
        let terrain = self.terrain.as_deref().ok_or(NavDbError::Missing)?;
        Ok(terrain.height_msl_ft(at).filter(|ft| crate::is_ground(*ft)))
    }
}
