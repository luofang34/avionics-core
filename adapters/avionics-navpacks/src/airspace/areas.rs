// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The airspace the archive does not have: radar service areas, veils, identification zones
//! and special air traffic rules.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use avionics_base::earth::LatLon;
use avionics_base::navdata::AirspaceClass;
use serde::Deserialize;

use super::{AirspaceError, RawLimit, Volume};
use crate::grid::Bounds;

#[derive(Deserialize)]
struct File {
    /// The day the authority changed any of it last, `2026/12/23`.
    effective: String,
    areas: Vec<AreaEntry>,
}

/// Name, type, floor, ceiling and outline.
#[derive(Deserialize)]
struct AreaEntry(String, Kind, Published, Option<Published>, Vec<(f64, f64)>);

#[derive(Clone, Copy, Deserialize)]
enum Kind {
    #[serde(rename = "TRSA")]
    RadarService,
    #[serde(rename = "MODE-C")]
    Veil,
    #[serde(rename = "ADIZ")]
    Identification,
    #[serde(rename = "SATA")]
    SpecialRules,
    #[serde(other)]
    Other,
}

/// Feet, and what they are above.
#[derive(Clone, Copy, Deserialize)]
struct Published(f64, Datum);

#[derive(Clone, Copy, Deserialize)]
enum Datum {
    #[serde(rename = "MSL")]
    Sea,
    #[serde(rename = "SFC")]
    Surface,
}

impl From<Published> for RawLimit {
    fn from(Published(feet, datum): Published) -> Self {
        match datum {
            Datum::Sea => Self::Msl(feet),
            Datum::Surface => Self::Agl(feet),
        }
    }
}

impl AreaEntry {
    fn volume(self) -> Option<Volume> {
        let Self(name, kind, floor, ceiling, outline) = self;
        let mut outline: Vec<LatLon> = outline
            .into_iter()
            .map(|(lat, lon)| LatLon::new(lat, lon))
            .collect();
        if outline.len() > 1 && outline.first() == outline.last() {
            outline.pop();
        }
        let bounds = Bounds::of(&outline)?;
        Some(Volume {
            name,
            ident: None,
            class: match kind {
                Kind::RadarService => AirspaceClass::RadarService,
                Kind::Veil => AirspaceClass::ModeCVeil,
                Kind::Identification => AirspaceClass::Identification,
                Kind::SpecialRules | Kind::Other => AirspaceClass::Other,
            },
            floor: floor.into(),
            ceiling: ceiling.map_or(RawLimit::Unlimited, RawLimit::from),
            rings: vec![outline],
            agency: None,
            hours: None,
            published: String::new(),
            bounds,
        })
    }
}

/// The volumes of a file, and the day it is of.
pub(super) fn read(json: &[u8]) -> Result<(Vec<Volume>, String), AirspaceError> {
    let file: File = serde_json::from_slice(json).map_err(|error| AirspaceError::Damaged {
        detail: format!("the areas beside the archive: {error}"),
    })?;
    let volumes = file.areas.into_iter().filter_map(AreaEntry::volume);
    Ok((volumes.collect(), file.effective))
}
