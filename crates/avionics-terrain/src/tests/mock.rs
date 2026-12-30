// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo

use core::ops::ControlFlow;
use std::vec::Vec;

use avionics_base::earth::{FEET_PER_NM, LatLon};
use avionics_base::memory::Ident;
use avionics_base::navdata::{
    Airport, Count, Found, NavDb, NavDbError, NavPoint, Obstacle, PointKind, Runway, RunwayEnd,
    RunwayLights, RunwaySurface, Site, Usage,
};

pub(super) const FIELD: LatLon = LatLon::new(40.0, -75.0);
pub(super) const FIELD_FT: f64 = 100.0;

pub(super) struct TestDb {
    pub(super) obstacles: Vec<Obstacle>,
    pub(super) relief: fn(LatLon) -> Option<f64>,
    pub(super) has_airport: bool,
    pub(super) airport_has_runways: bool,
    pub(super) threshold_west_nm: f64,
}

impl Default for TestDb {
    fn default() -> Self {
        Self {
            obstacles: Vec::new(),
            relief: |_| Some(FIELD_FT),
            has_airport: true,
            airport_has_runways: true,
            threshold_west_nm: 0.5,
        }
    }
}

impl NavDb for TestDb {
    fn nearest(
        &self,
        kind: PointKind,
        _near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(most);
        if self.has_airport && kind == PointKind::Airport {
            let pt = NavPoint::new(
                Ident::new("KTST").expect("ident"),
                PointKind::Airport,
                FIELD,
            );
            if count.give(|| each(&pt)).is_break() {
                return Ok(count.found());
            }
        }
        Ok(count.found())
    }

    fn airport(&self, ident: &str, take: &mut dyn FnMut(&Airport<'_>)) -> Result<bool, NavDbError> {
        if !self.has_airport || ident != "KTST" {
            return Ok(false);
        }
        let west = FIELD.moved(270.0, self.threshold_west_nm);
        let east = FIELD.moved(90.0, self.threshold_west_nm);
        let runway = Runway {
            length_ft: self.threshold_west_nm * 2.0 * FEET_PER_NM,
            width_ft: 100.0,
            surface: RunwaySurface::Hard,
            lights: RunwayLights::Unknown,
            ends: [
                RunwayEnd {
                    ident: "09",
                    threshold: west,
                    course_deg: 90.0,
                    elevation_ft: FIELD_FT,
                    displaced_ft: 0.0,
                    traffic: None,
                },
                RunwayEnd {
                    ident: "27",
                    threshold: east,
                    course_deg: 270.0,
                    elevation_ft: FIELD_FT,
                    displaced_ft: 0.0,
                    traffic: None,
                },
            ],
        };
        let runways = if self.airport_has_runways {
            &[runway][..]
        } else {
            &[][..]
        };
        let pt = NavPoint::new(
            Ident::new("KTST").expect("ident"),
            PointKind::Airport,
            FIELD,
        );
        take(&Airport {
            point: pt,
            city: "TEST",
            usage: Usage::Public,
            site: Site::Land,
            fuel: None,
            fuels: &[],
            runways,
            frequencies: &[],
            time_zone: None,
        });
        Ok(true)
    }

    fn obstacles(
        &self,
        near: LatLon,
        radius_nm: f64,
        most: usize,
        each: &mut dyn FnMut(&Obstacle) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(most);
        for obstacle in &self.obstacles {
            if obstacle.at.distance_nm(near) <= radius_nm
                && count.give(|| each(obstacle)).is_break()
            {
                break;
            }
        }
        Ok(count.found())
    }

    fn terrain_ft(&self, at: LatLon) -> Result<Option<f64>, NavDbError> {
        Ok((self.relief)(at))
    }
}
