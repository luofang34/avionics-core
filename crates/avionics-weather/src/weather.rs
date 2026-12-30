// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Gridded weather products, radar frame loops, and broadcast expiration management.

use alloc::vec::Vec;
use avionics_base::earth::LatLon;
use serde::{Deserialize, Serialize};

use crate::product::WeatherProduct;
use crate::report::{Advisory, Forecast, Metar, Notam, PilotReport};

/// Gridded scalar weather field indexed row-major from the south-west corner.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WeatherGrid {
    /// South-west corner of the grid.
    pub south_west: LatLon,
    /// Width of each cell in degrees longitude.
    pub cell_lon_deg: f64,
    /// Height of each cell in degrees latitude.
    pub cell_lat_deg: f64,
    /// Number of cells per row.
    pub columns: u16,
    /// Cell values, southern row first (`0` = none, `NOT_COVERED` = missing).
    pub levels: Vec<u8>,
    /// Age of the grid, minutes.
    pub age_min: f64,
}

impl WeatherGrid {
    /// Sentinel value marking an uncovered cell.
    pub const NOT_COVERED: u8 = u8::MAX;
    /// Highest precipitation radar reflectivity level.
    pub const HEAVIEST: u8 = 7;

    /// Maps radar reflectivity in dBZ onto broadcast intensity levels (`0..=7`).
    #[must_use]
    pub fn radar_level(dbz: f64) -> u8 {
        const LIMITS: [f64; 7] = [5.0, 20.0, 30.0, 40.0, 45.0, 50.0, 55.0];
        LIMITS.iter().filter(|limit| dbz >= **limit).count() as u8
    }

    /// Looks up the cell value at `at`, or `None` if outside the grid or invalid geometry.
    #[must_use]
    pub fn at(&self, at: LatLon) -> Option<u8> {
        if self.cell_lat_deg <= 0.0 || self.cell_lon_deg <= 0.0 || self.columns == 0 {
            return None;
        }
        let row = (at.lat_deg - self.south_west.lat_deg) / self.cell_lat_deg;
        let column = (at.lon_deg - self.south_west.lon_deg) / self.cell_lon_deg;
        let columns = f64::from(self.columns);
        if row < 0.0 || !(0.0..columns).contains(&column) {
            return None;
        }
        let row_idx = row as usize;
        let col_idx = column as usize;
        let index = row_idx
            .checked_mul(usize::from(self.columns))?
            .checked_add(col_idx)?;
        self.levels.get(index).copied()
    }
}

/// Rolling sequence of precipitation radar grids spaced at least 15 minutes apart.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RadarLoop {
    /// Most recent radar frame.
    pub newest: Option<WeatherGrid>,
    /// Historical radar frames, newest first.
    pub before: Vec<WeatherGrid>,
}

impl RadarLoop {
    /// Maximum historical frames retained besides [`Self::newest`].
    const KEPT: usize = 4;
    /// Minimum spacing between retained historical frames, minutes.
    const APART_MIN: f64 = 15.0;

    /// Inserts a new radar frame, retaining the replaced frame in [`Self::before`] when spaced
    /// at least 15 minutes from the most recent historical frame.
    pub fn receive(&mut self, picture: WeatherGrid) {
        let Some(last) = self.newest.replace(picture) else {
            return;
        };
        let apart = |kept: &WeatherGrid| kept.age_min - last.age_min >= Self::APART_MIN;
        if self.before.first().is_none_or(apart) {
            self.before.insert(0, last);
            self.before.truncate(Self::KEPT);
        }
    }

    /// Updates frame ages and drops any frames for which `keep` returns `false`.
    pub fn each_age(&mut self, mut keep: impl FnMut(&mut f64) -> bool) {
        self.before.retain_mut(|picture| keep(&mut picture.age_min));
        if self
            .newest
            .as_mut()
            .is_some_and(|picture| !keep(&mut picture.age_min))
        {
            self.newest = None;
        }
    }
}

/// Forecast severity grid for a single altitude level.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WeatherSlice {
    /// Forecast altitude, feet.
    pub altitude_ft: f64,
    /// Severity grid (`0` = none).
    pub severity: WeatherGrid,
    /// Positions where supercooled large drops are likely.
    pub large_drops: Vec<LatLon>,
}

/// Wind and temperature forecast at one altitude over a station.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Aloft {
    /// Altitude in feet (`0` = surface).
    pub altitude_ft: f64,
    /// True direction wind is blowing from, degrees.
    pub from_deg: f64,
    /// Wind speed, knots.
    pub speed_kt: f64,
    /// Temperature, Celsius.
    pub temperature_c: f64,
}

/// Winds and temperatures aloft for one reporting station, lowest altitude first.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AloftStation {
    /// Station position.
    pub at: LatLon,
    /// Forecast levels.
    pub levels: Vec<Aloft>,
}

/// Collection of weather observations sharing one age timestamp.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Observed<T> {
    /// Observation entries.
    pub of: Vec<T>,
    /// Age of the observation set, minutes.
    pub age_min: f64,
}

/// Complete snapshot of received data-link weather products.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Weather {
    /// Surface airport weather reports.
    pub metars: Vec<Metar>,
    /// Terminal aerodrome forecasts.
    pub forecasts: Vec<Forecast>,
    /// Airport/airspace notices.
    pub notams: Vec<Notam>,
    /// Weather advisories and temporary flight restrictions.
    pub advisories: Vec<Advisory>,
    /// Pilot reports.
    pub pilot_reports: Vec<PilotReport>,
    /// Regional precipitation radar loop.
    pub regional: RadarLoop,
    /// Continental precipitation radar loop.
    pub national: RadarLoop,
    /// Cloud top altitude grid in steps of [`Self::TOPS_STEP_FT`].
    pub cloud_tops: Option<WeatherGrid>,
    /// Turbulence forecast slices, lowest altitude first.
    pub turbulence: Observed<WeatherSlice>,
    /// Icing forecast slices, lowest altitude first.
    pub icing: Observed<WeatherSlice>,
    /// Recent lightning strike positions.
    pub lightning: Observed<LatLon>,
    /// Winds and temperatures aloft stations.
    pub aloft: Observed<AloftStation>,
}

impl Weather {
    /// Altitude step represented by one unit in [`Self::cloud_tops`], feet.
    pub const TOPS_STEP_FT: f64 = 500.0;

    /// Age in minutes of the newest stored entry for `product`, or `None` if absent.
    #[must_use]
    pub fn age_min(&self, product: WeatherProduct) -> Option<f64> {
        let newest = |ages: &mut dyn Iterator<Item = f64>| ages.min_by(f64::total_cmp);
        let grid_age = |grid: Option<&WeatherGrid>| grid.map(|g| g.age_min);
        fn seen_age<T>(observed: &Observed<T>) -> Option<f64> {
            (!observed.of.is_empty()).then_some(observed.age_min)
        }
        match product {
            WeatherProduct::RegionalRadar => grid_age(self.regional.newest.as_ref()),
            WeatherProduct::NationalRadar => grid_age(self.national.newest.as_ref()),
            WeatherProduct::CloudTops => grid_age(self.cloud_tops.as_ref()),
            WeatherProduct::Turbulence => seen_age(&self.turbulence),
            WeatherProduct::Icing => seen_age(&self.icing),
            WeatherProduct::Lightning => seen_age(&self.lightning),
            WeatherProduct::Aloft => seen_age(&self.aloft),
            WeatherProduct::Metar => newest(&mut self.metars.iter().map(|m| m.age_min)),
            WeatherProduct::Taf => newest(&mut self.forecasts.iter().map(|f| f.age_min)),
            WeatherProduct::Notam => newest(&mut self.notams.iter().map(|n| n.age_min)),
            WeatherProduct::PilotReport => {
                newest(&mut self.pilot_reports.iter().map(|r| r.age_min))
            }
            WeatherProduct::CentreAdvisory
            | WeatherProduct::Airmet
            | WeatherProduct::Sigmet
            | WeatherProduct::FlightRestriction => newest(
                &mut self
                    .advisories
                    .iter()
                    .filter(|a| a.kind.product() == product)
                    .map(|a| a.age_min),
            ),
        }
    }

    /// Advances the age of every stored weather item by `minutes`.
    pub fn grow_older(&mut self, minutes: f64) {
        self.each_age(|_, age| {
            *age += minutes;
            true
        });
    }

    /// Drops items whose age is negative, non-finite, or beyond their product's expiration window.
    pub fn discard_expired(&mut self) {
        self.each_age(|product, age| (0.0..=product.expires_min()).contains(age));
    }

    /// Visits every stored item's age with its product and retains entries where `keep` returns
    /// `true`.
    pub fn each_age(&mut self, mut keep: impl FnMut(WeatherProduct, &mut f64) -> bool) {
        self.metars
            .retain_mut(|m| keep(WeatherProduct::Metar, &mut m.age_min));
        self.forecasts
            .retain_mut(|f| keep(WeatherProduct::Taf, &mut f.age_min));
        self.notams
            .retain_mut(|n| keep(WeatherProduct::Notam, &mut n.age_min));
        self.advisories
            .retain_mut(|a| keep(a.kind.product(), &mut a.age_min));
        self.pilot_reports
            .retain_mut(|r| keep(WeatherProduct::PilotReport, &mut r.age_min));
        self.regional
            .each_age(|age| keep(WeatherProduct::RegionalRadar, age));
        self.national
            .each_age(|age| keep(WeatherProduct::NationalRadar, age));
        if self
            .cloud_tops
            .as_mut()
            .is_some_and(|tops| !keep(WeatherProduct::CloudTops, &mut tops.age_min))
        {
            self.cloud_tops = None;
        }
        if !keep(WeatherProduct::Turbulence, &mut self.turbulence.age_min) {
            self.turbulence.of.clear();
        }
        if !keep(WeatherProduct::Icing, &mut self.icing.age_min) {
            self.icing.of.clear();
        }
        if !keep(WeatherProduct::Lightning, &mut self.lightning.age_min) {
            self.lightning.of.clear();
        }
        if !keep(WeatherProduct::Aloft, &mut self.aloft.age_min) {
            self.aloft.of.clear();
        }
    }
}
