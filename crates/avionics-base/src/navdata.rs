// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the avionics ask of a navigation database.
//!
//! The database belongs to the host: the avionics hold only the points of the flight
//! plan, copied out of it, so a plan stays flyable when the database changes under it.
//! What the database has is lent while it answers. Only what a plan copies has a greatest
//! size here; an entry of the database that does not fit is left out and counted.

mod airspace;
mod answers;
mod chart;
mod directory;
mod edition;
mod facts;
mod procedures;
mod questions;
mod stations;
mod surface;
mod terminal;
#[cfg(test)]
mod tests;
mod time_zone;

pub use facts::{
    AirportCriteria, COMMON_TRAFFIC, FrequencyUse, FuelKind, RunwayLights, RunwaySurface, Site,
    Traffic, Usage, UserSymbol, WantedSurface,
};
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::memory::{Ident, Name};

pub use airspace::{Airspace, AirspaceClass, AirspaceId, Beside, Limit, PublishedLimit};
pub use answers::{Count, Ended, Found, NavDbError, give_whole};
pub use chart::{
    AirportMark, AirportSize, AirwayLeg, AirwayLevel, NavaidKind, NavaidMark, Surface,
};
pub use directory::{AirportService, DirectoryEntry};
pub use edition::{Database, Edition, Holds};
pub use procedures::{
    Aid, AltitudeLimit, ApproachGuidance, FixRole, PathPoint, ProcedureHead, ProcedureKind,
    ProcedureLeg, final_course,
};
pub use questions::{
    EmptyNavDb, MOST_AIRWAY_POINTS, MOST_PROCEDURE_LEGS, MagneticField, NEAREST_NM, NavDb,
};
pub use stations::{FinalStation, FinalStationKind, StationClass, StationFacts, Voice};
pub use surface::{SurfaceKind, SurfacePart};
pub use terminal::{ChartScale, TerminalChart, TerminalChartKind};
pub use time_zone::{TimeZone, WrittenOffset};

/// The name of a point. Basis: the longest of an airport in the public data of the world that the
/// simulator carries has 95 bytes; the room above it is assumed.
pub type PlaceName = Name<128>;

/// The state or country of a point. Basis: assumed; those in the tests of a deck have 2 bytes.
pub type Region = Name<16>;

/// What kind of point a waypoint is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PointKind {
    /// An airport.
    Airport,
    /// A VHF omnidirectional range, with or without distance measuring.
    Vor,
    /// A non-directional beacon.
    Ndb,
    /// A named intersection or area navigation fix.
    Fix,
    /// A visual reporting point.
    VisualPoint,
    /// A waypoint the pilot stored.
    User,
    /// A runway threshold.
    Runway,
    /// A city.
    City,
    /// An en route control centre's radio site; its frequency is the centre's.
    Centre,
    /// A flight service station's radio site.
    FlightService,
}

/// A point the database knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavPoint {
    /// The identifier.
    pub ident: Ident,
    /// The name, empty when it has none beyond the identifier.
    pub name: PlaceName,
    /// The region: state or country.
    pub region: Region,
    /// What it is.
    pub kind: PointKind,
    /// Where it is.
    pub at: LatLon,
    /// Elevation above mean sea level, feet, where the database has one.
    pub elevation_ft: Option<f64>,
    /// The frequency of a navaid or a radio site, kilohertz.
    pub khz: Option<u32>,
    /// The longest runway of an airport, feet.
    pub longest_runway_ft: Option<f64>,
    /// An airport with a control tower.
    pub towered: bool,
    /// The symbol the pilot gave a stored waypoint.
    pub symbol: UserSymbol,
}

impl NavPoint {
    /// A place of which nothing but its identifier is known.
    #[must_use]
    pub const fn new(ident: Ident, kind: PointKind, at: LatLon) -> Self {
        Self {
            ident,
            name: PlaceName::EMPTY,
            region: Region::EMPTY,
            kind,
            at,
            elevation_ft: None,
            khz: None,
            longest_runway_ft: None,
            towered: false,
            symbol: UserSymbol::Waypoint,
        }
    }

    /// Whether aircraft land there: an airport of the database, or a stored waypoint the
    /// pilot gave the symbol of one.
    #[must_use]
    pub fn is_airport(&self) -> bool {
        match self.kind {
            PointKind::Airport => true,
            PointKind::User => self.symbol == UserSymbol::Airport,
            _ => false,
        }
    }
}

/// What a frequency of an airport is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirportFrequency<'a> {
    /// The service: `Tower`, `Ground`, `ATIS` and so on, or a landing aid with its runway,
    /// `ILS 09`.
    pub service: &'a str,
    /// The frequency, kilohertz.
    pub khz: u32,
    /// What a pilot can do on it.
    pub usable: FrequencyUse,
    /// The service works for part of the day.
    pub part_time: bool,
    /// What else is published: its call sign, its sector, its hours, remarks.
    pub notes: &'a [&'a str],
}

impl AirportFrequency<'_> {
    /// Whether it is a broadcast that a machine reads out all the time.
    #[must_use]
    pub fn is_automatic(&self) -> bool {
        let mut names = ["ATIS", "D-ATIS", "ASOS", "AWOS"].iter();
        names.any(|name| self.service.starts_with(name))
    }

    /// Whether a tower adds to it what the crew needs to land.
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        self.service.starts_with("ATIS") || self.service.starts_with("D-ATIS")
    }
}

/// One end of a runway.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunwayEnd<'a> {
    /// The designator, `09L`.
    pub ident: &'a str,
    /// The landing threshold.
    pub threshold: LatLon,
    /// True landing course, degrees.
    pub course_deg: f64,
    /// Threshold elevation above mean sea level, feet.
    pub elevation_ft: f64,
    /// Displaced threshold, feet.
    pub displaced_ft: f64,
    /// Which way the traffic pattern to it turns, where the database says.
    pub traffic: Option<Traffic>,
}

/// A runway.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Runway<'a> {
    /// Length, feet.
    pub length_ft: f64,
    /// Width, feet.
    pub width_ft: f64,
    /// What it is made of.
    pub surface: RunwaySurface,
    /// Its edge lights.
    pub lights: RunwayLights,
    /// The two ends.
    pub ends: [RunwayEnd<'a>; 2],
}

/// Everything the database has on an airport.
#[derive(Debug, Clone, PartialEq)]
pub struct Airport<'a> {
    /// The airport as a point.
    pub point: NavPoint,
    /// The city it serves.
    pub city: &'a str,
    /// Who may use it.
    pub usage: Usage,
    /// What lands there.
    pub site: Site,
    /// Whether fuel is sold there, where the database says.
    pub fuel: Option<bool>,
    /// The kinds of fuel, where the database tells them.
    pub fuels: &'a [FuelKind],
    /// Its runways, longest first.
    pub runways: &'a [Runway<'a>],
    /// Its frequencies, those of its landing aids last.
    pub frequencies: &'a [AirportFrequency<'a>],
    /// The time its clocks show, where the database says.
    pub time_zone: Option<TimeZone>,
}

/// An obstacle on the ground.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Obstacle {
    /// Where it stands.
    pub at: LatLon,
    /// Height of its top above mean sea level, feet.
    pub top_msl_ft: f64,
    /// Its height above the ground, feet.
    pub height_ft: f64,
    /// It is lighted.
    pub lighted: bool,
}
