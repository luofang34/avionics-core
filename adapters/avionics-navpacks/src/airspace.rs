// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Controlled and special use airspace, from a compiled airspace archive.
//!
//! The archive is a pyramid of map tiles, made to be drawn a few tiles at a time. An alert
//! asks another question, whether an aircraft is in a volume, and needs whole outlines. So
//! one level of the pyramid is read in full, once, and its clipped pieces are joined.

mod areas;
mod builder;
#[cfg(test)]
mod fixtures;
mod frequencies;
mod outline;
#[cfg(test)]
mod tests;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::ops::ControlFlow;
use core::sync::atomic::{AtomicU32, Ordering};

use avionics_base::earth::{Area, LatLon};
use avionics_base::navdata::{
    AirportFrequency, Airspace, AirspaceClass, AirspaceId, Beside, Count, Database, Edition, Found,
    NavDb, NavDbError,
};

use crate::archive::Archive;
use crate::dates::{self, Dates};
use crate::grid::Bounds;
use crate::mvt::decode_airspace_features;
use crate::terrain::{TerrainHeights, is_ground};

pub(crate) use builder::RawLimit;

const COVERAGE: &str = "Airspace";
const AREAS_COVERAGE: &str = "Airspace Areas";
/// The level read. Every level from 6 has all the volumes kept; on this one an outline is
/// true to about 80 metres, and the archive still reads in a fraction of a second.
const ZOOM: u8 = 7;
/// Pieces smaller than this are crumbs of joining, not airspace, square nautical miles.
const CRUMB_NM2: f64 = 0.02;

static NEXT_EDITION: AtomicU32 = AtomicU32::new(1);

fn next_edition() -> u32 {
    NEXT_EDITION.fetch_add(1, Ordering::Relaxed)
}

/// What can be wrong with an airspace archive or auxiliary areas file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AirspaceError {
    /// The archive or areas file is damaged or unreadable.
    #[error("the airspace archive is not readable: {detail}")]
    Damaged {
        /// What was wrong, and where.
        detail: String,
    },
}

/// One volume: everything between two heights inside its rings (exterior first, holes after).
#[derive(Debug, Clone)]
pub(crate) struct Volume {
    pub(crate) name: String,
    pub(crate) ident: Option<String>,
    pub(crate) class: AirspaceClass,
    pub(crate) floor: RawLimit,
    pub(crate) ceiling: RawLimit,
    pub(crate) rings: Vec<Vec<LatLon>>,
    pub(crate) agency: Option<String>,
    pub(crate) hours: Option<String>,
    /// The frequencies the archive has with it, as it writes them.
    pub(crate) published: String,
    pub(crate) bounds: Bounds,
}

/// Every volume of an airspace archive.
#[derive(Clone)]
pub struct Airspaces {
    edition: u32,
    volumes: Vec<Volume>,
    cycle: String,
    dates: Option<Dates>,
    areas_dates: Option<Dates>,
    terrain: Option<Arc<dyn TerrainHeights>>,
}

impl fmt::Debug for Airspaces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Airspaces")
            .field("edition", &self.edition)
            .field("volumes", &self.volumes.len())
            .field("cycle", &self.cycle)
            .finish()
    }
}

impl Default for Airspaces {
    fn default() -> Self {
        Self {
            edition: next_edition(),
            volumes: Vec::new(),
            cycle: String::new(),
            dates: None,
            areas_dates: None,
            terrain: None,
        }
    }
}

impl Airspaces {
    /// Reads an airspace PMTiles archive from `bytes`.
    ///
    /// # Errors
    ///
    /// [`AirspaceError::Damaged`] if the archive header, directories, or tiles cannot be read.
    pub fn read(bytes: &[u8]) -> Result<Self, AirspaceError> {
        let damaged = |detail| AirspaceError::Damaged { detail };
        let archive = Archive::open(bytes).map_err(damaged)?;
        let mut shelves: BTreeMap<builder::Shelf, builder::Pieces> = BTreeMap::new();
        let mut tops: BTreeMap<String, RawLimit> = BTreeMap::new();
        for tile in archive.tiles(ZOOM).map_err(damaged)? {
            let features =
                decode_airspace_features(&tile.payload, ZOOM, tile.x, tile.y).map_err(|error| {
                    AirspaceError::Damaged {
                        detail: alloc::format!("tile {ZOOM}/{}/{}: {error}", tile.x, tile.y),
                    }
                })?;
            for feature in &features {
                builder::raise_top(&mut tops, feature);
                builder::collect(&mut shelves, feature);
            }
        }
        let volumes = shelves
            .into_iter()
            .flat_map(|(shelf, pieces)| {
                let top = shelf.ceiling.is_none().then(|| tops.get(&shelf.key));
                builder::volumes(&shelf, pieces, top.flatten().copied())
            })
            .collect();
        let cycle = archive.cycle().map_err(damaged)?;
        let dates = cycle_dates(&cycle);
        Ok(Self {
            edition: next_edition(),
            volumes,
            cycle,
            dates,
            areas_dates: None,
            terrain: None,
        })
    }

    /// Attaches terrain heights so limits published above ground can be resolved to MSL.
    #[must_use]
    pub fn with_terrain(self, terrain: Option<Arc<dyn TerrainHeights>>) -> Self {
        Self { terrain, ..self }
    }

    /// Adds the auxiliary areas from a JSON file beside the archive, returning its effective day.
    ///
    /// # Errors
    ///
    /// [`AirspaceError::Damaged`] if the JSON cannot be decoded.
    pub fn add_areas(&mut self, json: &[u8]) -> Result<String, AirspaceError> {
        let (volumes, effective) = areas::read(json)?;
        self.volumes.extend(volumes);
        let beside = (!self.cycle.is_empty()).then_some(self.cycle.as_str());
        self.areas_dates = Dates::of_issue(&dates::month_first(&effective), beside);
        Ok(effective)
    }

    /// How many volumes there are.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.volumes.len()
    }

    /// Whether there are none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.volumes.is_empty()
    }

    /// The cycle code from the archive metadata, e.g. `2611`.
    #[must_use]
    pub fn cycle(&self) -> &str {
        &self.cycle
    }

    /// The edition number assigned to this loaded airspace database.
    #[must_use]
    pub const fn edition_id(&self) -> u32 {
        self.edition
    }

    /// The airspaces holding `near` and those with an edge within `radius_nm` of it, inside first
    /// then nearest edge first. `ground_ft` provides terrain height above mean sea level.
    pub fn airspaces_near(
        &self,
        near: LatLon,
        radius_nm: f64,
        ground_ft: impl Fn(LatLon) -> Option<f64>,
        most: usize,
        each: &mut dyn FnMut(&Airspace<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let reach = Bounds::around(near, radius_nm);
        let mut found: Vec<(usize, Beside)> = self
            .volumes
            .iter()
            .enumerate()
            .filter(|(_, volume)| volume.bounds.meets(&reach))
            .filter_map(|(idx, volume)| {
                let beside = beside_volume(volume, near)?;
                (beside.is_inside || beside.edge_nm <= radius_nm).then_some((idx, beside))
            })
            .collect();
        found.sort_by(|a, b| {
            (!a.1.is_inside)
                .cmp(&(!b.1.is_inside))
                .then_with(|| a.1.edge_nm.total_cmp(&b.1.edge_nm))
        });
        let mut count = Count::of(most);
        for (idx, beside) in found {
            let Some(volume) = self.volumes.get(idx) else {
                continue;
            };
            let ground = || {
                volume
                    .rings
                    .first()
                    .and_then(|ring| ground_ft(outline::middle(ring)))
                    .filter(|ft| is_ground(*ft))
            };
            let airspace = Airspace {
                id: AirspaceId {
                    edition: self.edition,
                    number: u32::try_from(idx).unwrap_or(u32::MAX),
                },
                name: &volume.name,
                ident: volume.ident.as_deref(),
                class: volume.class,
                floor: volume.floor.to_limit(ground),
                ceiling: volume.ceiling.to_limit(ground),
                beside,
                agency: volume.agency.as_deref(),
                hours: volume.hours.as_deref(),
            };
            if count.give(|| each(&airspace)).is_break() {
                break;
            }
        }
        Ok(count.found())
    }

    fn volume(&self, id: AirspaceId) -> Result<&Volume, NavDbError> {
        if id.edition != self.edition {
            return Err(NavDbError::OtherEdition);
        }
        self.volumes
            .get(id.number as usize)
            .ok_or(NavDbError::NotCovered)
    }
}

impl NavDb for Airspaces {
    fn has(&self, database: Database) -> bool {
        database == Database::Navigation
    }

    fn editions(
        &self,
        each: &mut dyn FnMut(&Edition<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(usize::MAX);
        let main = self
            .dates
            .as_ref()
            .map_or_else(|| dates::undated(COVERAGE), |d| d.edition(COVERAGE));
        if count.give(|| each(&main)).is_continue()
            && let Some(ref areas_dates) = self.areas_dates
            && count
                .give(|| each(&areas_dates.edition(AREAS_COVERAGE)))
                .is_break()
        {
            return Ok(count.found());
        }
        Ok(count.found())
    }

    fn airspaces(
        &self,
        near: LatLon,
        radius_nm: f64,
        most: usize,
        each: &mut dyn FnMut(&Airspace<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let terrain = self.terrain.as_deref();
        self.airspaces_near(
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
        let volume = self.volume(id)?;
        let refs: Vec<&[LatLon]> = volume.rings.iter().map(Vec::as_slice).collect();
        let area = Area(&refs);
        if area.holds(from) {
            return Ok(None);
        }
        Ok(area.edge_ahead_nm(from, course_deg, most_nm))
    }

    fn airspace_outline(
        &self,
        id: AirspaceId,
        coarse_nm: f64,
        each: &mut dyn FnMut(&[LatLon]) -> ControlFlow<()>,
    ) -> Result<(), NavDbError> {
        let volume = self.volume(id)?;
        for ring in &volume.rings {
            let simplified = outline::simplify_ring(ring, coarse_nm);
            if each(&simplified).is_break() {
                break;
            }
        }
        Ok(())
    }

    fn airspace_frequencies(
        &self,
        id: AirspaceId,
        most: usize,
        each: &mut dyn FnMut(&AirportFrequency<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let volume = self.volume(id)?;
        let mut count = Count::of(most);
        for freq in frequencies::read(&volume.published) {
            let notes: Vec<&str> = freq.notes.iter().map(String::as_str).collect();
            let offered = AirportFrequency {
                service: &freq.service,
                khz: freq.khz,
                usable: freq.usable,
                part_time: freq.part_time,
                notes: &notes,
            };
            if count.give(|| each(&offered)).is_break() {
                break;
            }
        }
        Ok(count.found())
    }
}

fn cycle_dates(cycle: &str) -> Option<Dates> {
    let year = cycle.get(..2)?.parse::<u16>().ok()?;
    let ordinal = cycle.get(2..)?.parse::<u16>().ok()?;
    Dates::of_cycle([year, ordinal])
}

fn beside_volume(volume: &Volume, near: LatLon) -> Option<Beside> {
    let refs: Vec<&[LatLon]> = volume.rings.iter().map(Vec::as_slice).collect();
    let area = Area(&refs);
    let edge_nm = area.edge_nm(near)?;
    Some(Beside {
        is_inside: area.holds(near),
        edge_nm,
    })
}
