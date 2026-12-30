// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The airports a plan begins and ends at.

use avionics_base::earth::LatLon;
use avionics_base::memory::{Full, Ident};
use avionics_base::navdata::{NavPoint, PointKind, RunwayEnd};
use serde::{Deserialize, Serialize};

/// The runway chosen at one end of a plan.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EndRunway {
    /// Its designator.
    pub ident: Ident,
    /// Its landing threshold.
    pub threshold: LatLon,
    /// Its true course, degrees.
    pub course_deg: f64,
    /// Elevation of the threshold above mean sea level, feet.
    pub elevation_ft: f64,
}

impl TryFrom<&RunwayEnd<'_>> for EndRunway {
    type Error = Full;

    fn try_from(end: &RunwayEnd<'_>) -> Result<Self, Full> {
        Ok(Self {
            ident: Ident::new(end.ident)?,
            threshold: end.threshold,
            course_deg: end.course_deg,
            elevation_ft: end.elevation_ft,
        })
    }
}

/// Where a plan begins or ends.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanEnd {
    /// The airport, or another point where the crew says so.
    pub airport: NavPoint,
    /// The runway, where one is chosen.
    pub runway: Option<EndRunway>,
}

impl PlanEnd {
    /// At `airport`, without a runway.
    #[must_use]
    pub const fn at(airport: NavPoint) -> Self {
        Self {
            airport,
            runway: None,
        }
    }

    /// The point the plan is flown from or to: the runway, or the airport without one.
    #[must_use]
    pub fn point(&self) -> NavPoint {
        let Some(runway) = &self.runway else {
            return self.airport.clone();
        };
        NavPoint {
            region: self.airport.region,
            elevation_ft: Some(runway.elevation_ft),
            ..NavPoint::new(runway.ident, PointKind::Runway, runway.threshold)
        }
    }

    pub(crate) fn is_sound(&self) -> bool {
        let is_there = |runway: &EndRunway| {
            let is_known = runway.course_deg.is_finite() && runway.elevation_ft.is_finite();
            is_known && runway.threshold.is_on_earth()
        };
        self.airport.at.is_on_earth() && self.runway.as_ref().is_none_or(is_there)
    }
}
