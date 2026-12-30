// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Converts decoded MVT airspace features into joined volumes.

use alloc::borrow::ToOwned;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::PI;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{AirspaceClass, Limit, PublishedLimit};
use flightbag_core::{
    AirspaceClassification, AltitudeDatum, ControlledAirspaceClass, SuaKind, VerticalLimit,
};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::float::simplify::SimplifyShape;
use libm::{asinh, atan, sinh, tan};

use super::outline;
use super::{CRUMB_NM2, Volume};
use crate::grid::Bounds;
use crate::mvt::DecodedFeature;

/// A height as it is published.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RawLimit {
    /// Feet above mean sea level.
    Msl(f64),
    /// Feet above the ground.
    Agl(f64),
    /// Flight level (hundreds of feet at standard pressure).
    FlightLevel(u16),
    /// The ground surface itself.
    Surface,
    /// No upper limit.
    Unlimited,
}

impl RawLimit {
    pub(super) fn to_limit(self, ground_ft: impl FnOnce() -> Option<f64>) -> Limit {
        match self {
            Self::Msl(feet) => Limit::above_sea(feet),
            Self::FlightLevel(fl) => Limit {
                published: PublishedLimit::FlightLevel(fl),
                above_sea_ft: Some(f64::from(fl) * 100.0),
            },
            Self::Surface => Limit {
                published: PublishedLimit::Surface,
                above_sea_ft: ground_ft(),
            },
            Self::Agl(feet) => Limit {
                published: PublishedLimit::AboveGround(feet),
                above_sea_ft: ground_ft().map(|ground| ground + feet),
            },
            Self::Unlimited => Limit {
                published: PublishedLimit::Unlimited,
                above_sea_ft: None,
            },
        }
    }

    fn rank_ft(self) -> f64 {
        match self {
            Self::Msl(feet) | Self::Agl(feet) => feet,
            Self::FlightLevel(fl) => f64::from(fl) * 100.0,
            Self::Surface => 0.0,
            Self::Unlimited => f64::INFINITY,
        }
    }
}

/// What the clipped pieces of one volume share.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Shelf {
    pub(super) key: String,
    pub(super) name: String,
    pub(super) class: &'static str,
    pub(super) floor: (i32, &'static str),
    /// The ceiling, where the archive says it apart from the slab above the floor.
    pub(super) ceiling: Option<(i32, &'static str)>,
}

#[derive(Debug, Default)]
pub(super) struct Pieces {
    limits: Option<(AirspaceClass, RawLimit, RawLimit)>,
    rings: Vec<Vec<[f64; 2]>>,
    ident: Option<String>,
    agency: Option<String>,
    hours: Option<String>,
    published: String,
}

fn class(classification: AirspaceClassification, lower: VerticalLimit) -> Option<AirspaceClass> {
    Some(match classification {
        AirspaceClassification::Controlled { class, .. } => match class {
            ControlledAirspaceClass::ClassB => AirspaceClass::B,
            ControlledAirspaceClass::ClassC => AirspaceClass::C,
            ControlledAirspaceClass::ClassD => AirspaceClass::D,
            ControlledAirspaceClass::ClassE if lower.value_ft == 0 => AirspaceClass::E,
            ControlledAirspaceClass::ClassE => return None,
        },
        AirspaceClassification::SpecialUse(kind) => match kind {
            SuaKind::Prohibited => AirspaceClass::Prohibited,
            SuaKind::Restricted => AirspaceClass::Restricted,
            SuaKind::Moa => AirspaceClass::Military,
            SuaKind::Warning => AirspaceClass::Warning,
            SuaKind::Alert => AirspaceClass::Alert,
            SuaKind::NationalSecurityArea => AirspaceClass::Other,
        },
    })
}

fn limit(published: VerticalLimit) -> RawLimit {
    match published.datum {
        AltitudeDatum::Surface => RawLimit::Surface,
        AltitudeDatum::Agl => RawLimit::Agl(f64::from(published.value_ft)),
        AltitudeDatum::Msl => RawLimit::Msl(f64::from(published.value_ft)),
        AltitudeDatum::FlightLevel => {
            let fl = u16::try_from((published.value_ft / 100).max(0)).unwrap_or(u16::MAX);
            RawLimit::FlightLevel(fl)
        }
        AltitudeDatum::Unlimited => RawLimit::Unlimited,
    }
}

pub(super) fn raise_top(tops: &mut BTreeMap<String, RawLimit>, feature: &DecodedFeature) {
    if class(feature.classification, feature.lower).is_none() {
        return;
    }
    let upper = limit(feature.upper);
    let top = tops
        .entry(feature.raw_airspace_key.clone())
        .or_insert(upper);
    if upper.rank_ft() > top.rank_ft() {
        *top = upper;
    }
}

pub(super) fn collect(shelves: &mut BTreeMap<Shelf, Pieces>, feature: &DecodedFeature) {
    let Some(class) = class(feature.classification, feature.lower) else {
        return;
    };
    let is_floor = match feature.part.as_str() {
        "floor" | "full" => true,
        "walls" => feature.lower.value_ft == 0,
        _ => false,
    };
    if !is_floor {
        return;
    }
    let said = feature.part == "full" || feature.sector_upper_ft.is_some();
    let ceiling = feature.sector_ceiling();
    let shelf = Shelf {
        key: feature.raw_airspace_key.clone(),
        name: feature.name.clone(),
        class: feature.classification.class_code(),
        floor: (feature.lower.value_ft, feature.lower.datum.tag()),
        ceiling: said.then(|| (ceiling.value_ft, ceiling.datum.tag())),
    };
    let pieces = shelves.entry(shelf).or_default();
    let ident = feature.ident.trim();
    if !ident.is_empty() && pieces.ident.is_none() {
        pieces.ident = Some(ident.to_owned());
    }
    if let Some(agency) = feature.agency.as_ref().filter(|a| !a.trim().is_empty()) {
        pieces.agency = Some(agency.trim().to_owned());
    }
    if let Some(hours) = feature.hours.as_ref().filter(|h| !h.trim().is_empty()) {
        pieces.hours = Some(hours.trim().to_owned());
    }
    if !feature.freqs_raw.is_empty() {
        pieces.published.clone_from(&feature.freqs_raw);
    }
    pieces.limits = Some((class, limit(feature.lower), limit(ceiling)));
    let rings = feature
        .polygons
        .iter()
        .flat_map(|polygon| core::iter::once(&polygon.exterior).chain(&polygon.interiors));
    pieces.rings.extend(rings.map(|ring| project(ring)));
}

pub(super) fn volumes(shelf: &Shelf, pieces: Pieces, top: Option<RawLimit>) -> Vec<Volume> {
    let Some((class, floor, ceiling)) = pieces.limits else {
        return Vec::new();
    };
    let joined = pieces.rings.simplify_shape(FillRule::NonZero);
    joined
        .into_iter()
        .filter_map(|shape| {
            let mut rings_iter = shape.into_iter();
            let mut outer: Vec<LatLon> = rings_iter.next()?.into_iter().map(place).collect();
            if outline::area_nm2(&outer) < CRUMB_NM2 {
                return None;
            }
            outline::orient_ring(&mut outer, false);
            let mut rings = vec![outer];
            for hole in rings_iter {
                let mut ring: Vec<LatLon> = hole.into_iter().map(place).collect();
                if outline::area_nm2(&ring) < CRUMB_NM2 {
                    continue;
                }
                outline::orient_ring(&mut ring, true);
                rings.push(ring);
            }
            let bounds = Bounds::of_rings(&rings)?;
            Some(Volume {
                name: shelf.name.clone(),
                ident: pieces.ident.clone(),
                class,
                floor,
                ceiling: top.unwrap_or(ceiling),
                bounds,
                agency: pieces.agency.clone(),
                hours: pieces.hours.clone(),
                published: pieces.published.clone(),
                rings,
            })
        })
        .collect()
}

fn project(ring: &[LatLon]) -> Vec<[f64; 2]> {
    ring.iter()
        .map(|at| {
            let x = (at.lon_deg + 180.0) / 360.0;
            let y = asinh(tan(at.lat_deg.to_radians())) / PI;
            [x, (1.0 - y) / 2.0]
        })
        .collect()
}

fn place([x, y]: [f64; 2]) -> LatLon {
    let lat = atan(sinh((1.0 - 2.0 * y) * PI));
    LatLon::new(lat.to_degrees(), x * 360.0 - 180.0)
}
