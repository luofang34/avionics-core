// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the avionics ask of a navigation database.
//!
//! - Of one thing: whether it is there, and the thing itself is given while the question lasts.
//!   A small one is the answer itself.
//! - Of many, a search: each is given in turn, up to `most` of them or until whoever asks breaks
//!   off. An entry that cannot be read is passed over and counted.
//! - Of a sequence, a procedure or an airway, which is right only as a whole: it is checked to
//!   its end before the first piece of it is given, or none is.
//!
//! What is called may ask the database again, so a database holds no lock while it calls. A
//! question that a database does not know is answered with [`NavDbError::Missing`].

use core::ops::ControlFlow;

use crate::earth::LatLon;

use super::{
    Airport, AirportCriteria, AirportFrequency, AirportMark, Airspace, AirspaceId, AirwayLeg,
    AirwayLevel, Count, Database, DirectoryEntry, Edition, Ended, FinalStation, Found, NavDbError,
    NavPoint, NavaidMark, Obstacle, PathPoint, PointKind, ProcedureHead, ProcedureKind,
    ProcedureLeg, StationFacts, Surface, SurfacePart, TerminalChart,
};

/// How far away the nearest airports may be, nautical miles.
pub const NEAREST_NM: f64 = 200.0;
/// The most legs of a procedure. A longer one is [`NavDbError::TooLong`]. Basis: assumed.
pub const MOST_PROCEDURE_LEGS: usize = 100;
/// The most points of an airway. A longer one is [`NavDbError::TooLong`]. Basis: assumed.
pub const MOST_AIRWAY_POINTS: usize = 300;

/// The magnetic field of the earth. It has a model and an edition of its own, apart from the
/// navigation data.
pub trait MagneticField {
    /// Magnetic variation, degrees, east positive.
    fn variation_deg(&self, at: LatLon) -> Result<f64, NavDbError>;
}

/// A navigation database.
pub trait NavDb {
    /// Whether there is data of this kind.
    fn has(&self, _database: Database) -> bool {
        false
    }
    /// The editions, one for each kind of data.
    fn editions(
        &self,
        _each: &mut dyn FnMut(&Edition<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }

    /// The airport `ident`. False: the database covers this and has no airport of that name.
    fn airport(
        &self,
        _ident: &str,
        _take: &mut dyn FnMut(&Airport<'_>),
    ) -> Result<bool, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// What the runways of the airport `ident` are made of, also where the database has not
    /// the runways themselves. None: it has no airport of that name.
    fn surface(&self, _ident: &str) -> Result<Option<Surface>, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The points called exactly `ident`, nearest to `near` first.
    fn named(
        &self,
        _ident: &str,
        _near: LatLon,
        _most: usize,
        _each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The points whose identifier starts with `prefix`, nearest first.
    fn starting_with(
        &self,
        _prefix: &str,
        _near: LatLon,
        _most: usize,
        _each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The points whose name contains `text`, or whose city where `city` is asked for, nearest
    /// first.
    fn searching(
        &self,
        _text: &str,
        _city: bool,
        _near: LatLon,
        _most: usize,
        _each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The points of `kind`, nearest first.
    fn nearest(
        &self,
        _kind: PointKind,
        _near: LatLon,
        _most: usize,
        _each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The airports within `radius_nm` of a place that have a known runway, nearest first.
    fn airports_within(
        &self,
        near: LatLon,
        radius_nm: f64,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(most);
        let searched = self.nearest(PointKind::Airport, near, usize::MAX, &mut |point| {
            if point.at.distance_nm(near) > radius_nm {
                return ControlFlow::Break(());
            }
            count.give(|| each(point))
        })?;
        count.after(searched);
        Ok(count.found())
    }
    /// The airports within `radius_nm` of a place where an aeroplane might be put down,
    /// nearest first: also those of which no more is known than how long their longest
    /// runway is.
    fn landings_within(
        &self,
        near: LatLon,
        radius_nm: f64,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        self.airports_within(near, radius_nm, most, each)
    }
    /// The airports within [`NEAREST_NM`] that `criteria` admit, nearest first, however many
    /// nearer ones they do not.
    fn nearest_airports(
        &self,
        near: LatLon,
        criteria: &AirportCriteria,
        most: usize,
        each: &mut dyn FnMut(&Airport<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(most);
        let searched = self.airports_within(near, NEAREST_NM, usize::MAX, &mut |point| {
            let mut flow = ControlFlow::Continue(());
            let known = self.airport(&point.ident, &mut |airport| {
                if criteria.admit(airport) {
                    flow = count.give(|| each(airport));
                }
            });
            if known != Ok(true) {
                count.leave_out();
            }
            flow
        })?;
        count.after(searched);
        Ok(count.found())
    }
    /// The points of `kinds` between the south-west and north-east corners, the more
    /// important first.
    fn within(
        &self,
        _corners: [LatLon; 2],
        _kinds: &[PointKind],
        _most: usize,
        _each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The airports between the south-west and north-east corners as a chart marks them,
    /// heliports and seaplane bases among them, the more important first.
    fn airport_marks(
        &self,
        corners: [LatLon; 2],
        most: usize,
        each: &mut dyn FnMut(&AirportMark) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(most);
        let searched = self.within(corners, &[PointKind::Airport], usize::MAX, &mut |point| {
            let instrument = has_approach(self, &point.ident);
            let mut flow = ControlFlow::Continue(());
            let known = self.airport(&point.ident, &mut |airport| {
                flow = count.give(|| each(&AirportMark::of(airport, instrument)));
            });
            if known != Ok(true) {
                count.leave_out();
            }
            flow
        })?;
        count.after(searched);
        Ok(count.found())
    }
    /// The navaids between two corners as a chart marks them, the more important first.
    fn navaid_marks(
        &self,
        corners: [LatLon; 2],
        most: usize,
        each: &mut dyn FnMut(&NavaidMark) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let kinds = [PointKind::Vor, PointKind::Ndb];
        self.within(corners, &kinds, most, &mut |point| {
            each(&NavaidMark::of(point.clone()))
        })
    }
    /// What is known of the navaid or radio site `point` beyond the point itself. False: the
    /// database covers this and knows no more.
    fn station(
        &self,
        _point: &NavPoint,
        _take: &mut dyn FnMut(&StationFacts<'_>),
    ) -> Result<bool, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// Where the antenna of the localizer `ident` stands, of several that nearest to `near`.
    /// None: the database covers this and has no localizer of that name.
    fn localizer(&self, _ident: &str, _near: LatLon) -> Result<Option<LatLon>, NavDbError> {
        Err(NavDbError::Missing)
    }

    /// Whether there is a directory of airports.
    fn has_directory(&self) -> bool {
        false
    }
    /// What the directory says of the airport `ident`. False: it has nothing on that airport.
    fn directory(
        &self,
        _ident: &str,
        _take: &mut dyn FnMut(&DirectoryEntry<'_>),
    ) -> Result<bool, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The terminal charts of the airport `ident`, in the order a list has them.
    fn terminal_charts(
        &self,
        _ident: &str,
        _most: usize,
        _each: &mut dyn FnMut(&TerminalChart<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The taxiways, ramps, buildings, hot spots and hold lines between two corners.
    fn airport_surface(
        &self,
        _corners: [LatLon; 2],
        _most: usize,
        _each: &mut dyn FnMut(&SurfacePart<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }

    /// The procedures of the airport `ident`.
    fn procedures(
        &self,
        _ident: &str,
        _most: usize,
        _each: &mut dyn FnMut(&ProcedureHead<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The legs of the procedure `key` at `ident` flown from `transition`; without one, from
    /// vectors to its final course. A sequence of up to [`MOST_PROCEDURE_LEGS`]. False: the
    /// database covers this and has no such procedure or transition.
    fn procedure(
        &self,
        _ident: &str,
        _key: &str,
        _transition: Option<&str>,
        _each: &mut dyn FnMut(&ProcedureLeg),
    ) -> Result<bool, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The path point of the approach `key` at `ident`. None: the database covers this and has
    /// none for that approach.
    fn path_point(&self, _ident: &str, _key: &str) -> Result<Option<PathPoint>, NavDbError> {
        Err(NavDbError::Missing)
    }

    /// The radio station that the database names for the final course of the approach `key` at
    /// `ident`. The legs do not name it, and [`ProcedureHead::aid`] can tell only one that they lead
    /// over. None: the database covers this and names none, as for an approach that satellites
    /// guide. [`NavDbError::Missing`]: it does not tell, so there can be one.
    fn final_station(&self, _ident: &str, _key: &str) -> Result<Option<FinalStation>, NavDbError> {
        Err(NavDbError::Missing)
    }

    /// Every point of the airway `route` that passes `through`, in order along it. A sequence
    /// of up to [`MOST_AIRWAY_POINTS`]. False: the database covers this and has no such airway.
    fn airway_through(
        &self,
        _route: &str,
        _through: &str,
        _each: &mut dyn FnMut(&NavPoint),
    ) -> Result<bool, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The points of the airway `route` from `from` to `to`, both included. A sequence of up to
    /// [`MOST_AIRWAY_POINTS`]. False: the database covers this and no such airway joins them.
    fn airway(
        &self,
        _route: &str,
        _from: &str,
        _to: &str,
        _each: &mut dyn FnMut(&NavPoint),
    ) -> Result<bool, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The legs of the airways of `level` with an end within `radius_nm` of a place.
    fn airway_legs(
        &self,
        _near: LatLon,
        _radius_nm: f64,
        _level: AirwayLevel,
        _most: usize,
        _each: &mut dyn FnMut(&AirwayLeg<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }

    /// The airspaces that a place is in, and those with an edge within `radius_nm` of it, the ones
    /// that hold the place first and then those with the nearest edge.
    fn airspaces(
        &self,
        _near: LatLon,
        _radius_nm: f64,
        _most: usize,
        _each: &mut dyn FnMut(&Airspace<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// How far ahead on the true course `course_deg` the airspace `id` begins, nautical miles,
    /// answered from the whole outline. None: not within `most_nm`, or the place `from` is inside.
    /// One of another edition is [`NavDbError::OtherEdition`].
    fn airspace_ahead_nm(
        &self,
        _id: AirspaceId,
        _from: LatLon,
        _course_deg: f64,
        _most_nm: f64,
    ) -> Result<Option<f64>, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The outline of the airspace `id` to draw it, one closed ring after another, those of its
    /// holes among them. The last point of a ring is not its first again, and the airspace is at
    /// the left of the way along each ring. No place on a ring is farther than `coarse_nm` from the
    /// true edge, so that whoever draws at a long range has fewer points: a decision whether a
    /// place is inside belongs to [`airspaces`](Self::airspaces). One of another edition is
    /// [`NavDbError::OtherEdition`].
    fn airspace_outline(
        &self,
        _id: AirspaceId,
        _coarse_nm: f64,
        _each: &mut dyn FnMut(&[LatLon]) -> ControlFlow<()>,
    ) -> Result<(), NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The frequencies of whoever controls the airspace `id`, those most likely to be of use
    /// first. One of another edition is [`NavDbError::OtherEdition`].
    fn airspace_frequencies(
        &self,
        _id: AirspaceId,
        _most: usize,
        _each: &mut dyn FnMut(&AirportFrequency<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }

    /// The obstacles within `radius_nm` of a place.
    fn obstacles(
        &self,
        _near: LatLon,
        _radius_nm: f64,
        _most: usize,
        _each: &mut dyn FnMut(&Obstacle) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// Terrain height above mean sea level, feet. None: the data covers the place and gives no
    /// height for it.
    fn terrain_ft(&self, _at: LatLon) -> Result<Option<f64>, NavDbError> {
        Err(NavDbError::Missing)
    }
    /// The altitude above mean sea level, feet, that is published to clear the square of one
    /// degree with this south-west corner, whole degrees of latitude and longitude. None: the
    /// data covers the square and none is published.
    fn grid_altitude_ft(&self, _corner: [i16; 2]) -> Result<Option<f64>, NavDbError> {
        Err(NavDbError::Missing)
    }
}

/// Whether the airport `ident` has an instrument approach. None where nobody can tell.
fn has_approach(db: &(impl NavDb + ?Sized), ident: &str) -> Option<bool> {
    let searched = db.procedures(ident, usize::MAX, &mut |procedure| match procedure.kind {
        ProcedureKind::Approach => ControlFlow::Break(()),
        _ => ControlFlow::Continue(()),
    });
    match searched.ok()? {
        found if found.ended == Ended::Enough => Some(true),
        // One that cannot be read may be an approach.
        found => (found.left_out == 0).then_some(false),
    }
}

/// A database with nothing in it, not even of the magnetic field.
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyNavDb;

impl NavDb for EmptyNavDb {}

impl MagneticField for EmptyNavDb {
    fn variation_deg(&self, _at: LatLon) -> Result<f64, NavDbError> {
        Err(NavDbError::Missing)
    }
}
