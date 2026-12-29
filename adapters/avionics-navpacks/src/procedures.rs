// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Departures, arrivals and approaches, out of the text file of the American aviation authority in
//! which every leg is a record.
//!
//! Not here yet: which procedures an airport has.

mod error;
mod legs;

use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{NavDb, NavDbError, NavPoint, PathPoint, ProcedureKind, ProcedureLeg};

pub use error::ProcedureError;
pub use legs::LegProblem;
use legs::{PublishedLeg, PublishedLegs, Route};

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

/// The procedures of a text file.
#[derive(Debug, Clone)]
pub struct Procedures {
    published: PublishedLegs,
}

impl Procedures {
    /// Those of `text`, a file that the host has read.
    ///
    /// # Errors
    ///
    /// It has no procedure, or the record of a leg is cut short.
    pub fn read(text: &[u8]) -> Result<Self, ProcedureError> {
        let published = PublishedLegs::read(text)?;
        Ok(Self { published })
    }

    /// The legs of the procedure `ident` of `airport` by its branches for `runway` and
    /// `transition`, all named as in the file. None at all where it has no such procedure.
    ///
    /// # Errors
    ///
    /// One of the legs cannot be made out.
    pub fn legs(
        &self,
        airport: &str,
        kind: ProcedureKind,
        ident: &str,
        [runway, transition]: [Option<&str>; 2],
    ) -> Result<Vec<ProcedureLeg>, ProcedureError> {
        let route = Route { runway, transition };
        let legs = self.published.of(airport, kind, ident, route)?;
        Ok(legs.into_iter().map(with_point).collect())
    }

    /// The channel of the approach `ident` of `airport`, where the file has one.
    #[must_use]
    pub fn satellite_channel(&self, airport: &str, ident: &str) -> Option<SatelliteChannel> {
        self.published.satellite_channel(airport, ident)
    }
}

fn with_point(PublishedLeg { leg, kind, .. }: PublishedLeg) -> ProcedureLeg {
    let point = leg.fix().map(|fix| NavPoint::new(fix.ident, kind, fix.at));
    ProcedureLeg { leg, point }
}

impl NavDb for Procedures {
    fn localizer(&self, ident: &str, near: LatLon) -> Result<Option<LatLon>, NavDbError> {
        if !near.is_on_earth() {
            return Err(NavDbError::NotCovered);
        }
        let antennas = self.published.localizers(ident).iter().copied();
        Ok(antennas.min_by(|a, b| a.distance_nm(near).total_cmp(&b.distance_nm(near))))
    }

    fn path_point(&self, ident: &str, key: &str) -> Result<Option<PathPoint>, NavDbError> {
        Ok(self.published.path_point(ident, key))
    }
}
