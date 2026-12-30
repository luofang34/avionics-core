// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The published legs of procedures: courses, headings, turns, holds, arcs and the altitudes legs
//! end at.

mod coding;
mod columns;
mod holds;
mod joined;
mod path_points;
mod places;
mod stations;
#[cfg(test)]
mod tests;

use alloc::borrow::ToOwned;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::iter;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{
    ApproachGuidance, FinalStation, MOST_PROCEDURE_LEGS, PathPoint, ProcedureKind,
};

use super::error::ProcedureError;
use super::levels::ServiceLevels;
use super::{COMMON_PHASE, ENROUTE_PHASE, RUNWAY_PHASE, SatelliteChannel};

pub use coding::LegProblem;
pub(super) use coding::PublishedLeg;
pub(super) use columns::{Damaged, byte, figures, slope_deg, text, vhf_khz};
use holds::HeldByRadio;
use path_points::PathPoints;
use places::Places;

/// Columns of a leg record that say something of the leg; what follows is about the file.
const LEG_COLUMNS: usize = 119;

/// The most branches of a procedure that can be chosen. Every runway is offered with every
/// transition, so that without a limit a file could ask for any amount of memory. Basis: assumed,
/// and many times what a procedure has.
const MOST_BRANCHES: usize = 200;

/// The legs of all procedures.
///
/// A record becomes a leg when its procedure is asked for: the records are smaller than the
/// legs, and few of them are ever flown.
#[derive(Debug, Clone)]
pub(super) struct PublishedLegs {
    places: Places,
    path_points: PathPoints,
    levels: ServiceLevels,
    held_by_radio: HeldByRadio,
    /// The leg records, [`LEG_COLUMNS`] bytes each.
    records: Vec<u8>,
    /// The records of each procedure, in the order they are flown.
    procedures: BTreeMap<ProcedureName, Vec<usize>>,
}

/// A procedure of an airport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct ProcedureName {
    airport: [u8; 4],
    /// `D`, `E` or `F`.
    part: u8,
    ident: [u8; 6],
}

/// Legs of a procedure that are flown or not together: those for some runways, those of a
/// transition, or those that are always flown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Branch<'a> {
    pub(super) phase: u8,
    /// The runways or the transition, as the file calls them.
    pub(super) ident: &'a str,
    /// The kind of route it is part of, which for the final segment of an approach is what guides
    /// along it.
    pub(super) route_type: u8,
}

/// Which way through a procedure is flown.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Route<'a> {
    pub(super) runway: Option<&'a str>,
    pub(super) transition: Option<&'a str>,
}

impl PublishedLegs {
    /// Reads the legs out of an ARINC 424 text file.
    pub(super) fn read(text: &[u8]) -> Result<Self, ProcedureError> {
        let lines = || text.split(|byte| *byte == b'\n');
        let mut read = Self {
            places: Places::default(),
            path_points: PathPoints::default(),
            levels: ServiceLevels::default(),
            held_by_radio: HeldByRadio::default(),
            records: Vec::new(),
            procedures: BTreeMap::new(),
        };
        for (index, line) in lines().enumerate() {
            read.places.take(line);
            read.path_points.take(line);
            read.levels.take(line);
            let Some(name) = procedure_name(line) else {
                continue;
            };
            let line = line.get(..LEG_COLUMNS).ok_or(ProcedureError::LegRecord {
                line: index.wrapping_add(1),
                columns: line.len(),
            })?;
            let record = read.records.len() / LEG_COLUMNS;
            read.records.extend_from_slice(line);
            read.procedures.entry(name).or_default().push(record);
        }
        if read.procedures.is_empty() {
            return Err(ProcedureError::NoProcedures {
                lines: lines().count(),
            });
        }
        // They stay as they are for the whole flight, and have grown to twice their size at most.
        read.records.shrink_to_fit();
        let mut held_by_radio = HeldByRadio::default();
        for name in read.procedures.keys().copied() {
            // One without the point is an error to who asks for it.
            let last = read.missed_point(name).ok().flatten();
            held_by_radio.take(last, read.records_of(name), &read.places);
        }
        read.held_by_radio = held_by_radio;
        Ok(read)
    }

    /// The procedures of `airport`: its departures, arrivals and approaches.
    pub(super) fn of_airport(&self, airport: &str) -> impl Iterator<Item = ProcedureName> {
        let airport = padded(airport);
        let all = airport.map(|airport| {
            let named = |part, letter| ProcedureName {
                airport,
                part,
                ident: [letter; 6],
            };
            self.procedures.range(named(0, 0)..=named(u8::MAX, u8::MAX))
        });
        all.into_iter().flatten().map(|(name, _)| *name)
    }

    /// The branches of a procedure, in the order of the file. None where there are too many.
    pub(super) fn branches(&self, name: ProcedureName) -> Option<Vec<Branch<'_>>> {
        let mut branches = Vec::new();
        let mut known = BTreeSet::new();
        for record in self.records_of(name) {
            let branch = Branch {
                phase: phase_of(name.part, record),
                ident: text(record, 20, 25),
                route_type: byte(record, 19),
            };
            if known.insert(branch) {
                branches.push(branch);
            }
            if branches.len() > MOST_BRANCHES {
                return None;
            }
        }
        Some(branches)
    }

    /// Whether the file tells of `airport`, also of one that has no procedure.
    pub(super) fn has_airport(&self, airport: &str) -> bool {
        let known = |airport: [u8; 4]| {
            let has = |section| self.places.has(section, &airport, *b"  ", airport);
            has(*b"PA") || has(*b"HA")
        };
        padded(airport).is_some_and(known)
    }

    /// Whether the airport of a procedure has the runway `end`.
    pub(super) fn has_runway(&self, name: ProcedureName, end: &str) -> bool {
        let ident = format!("RW{end}");
        self.places
            .has(*b"PG", ident.as_bytes(), *b"  ", name.airport)
    }

    /// The best service level of an approach that satellites guide.
    pub(super) fn level(&self, approach: ProcedureName) -> Option<ApproachGuidance> {
        self.levels.of(approach)
    }

    /// The antennas of the localizers `ident`, and what is damaged of them.
    pub(super) fn localizers(&self, ident: &str) -> &[Result<LatLon, Damaged>] {
        self.places.localizers(ident)
    }

    /// The path point of the approach `ident` of `airport`.
    pub(super) fn path_point(
        &self,
        airport: &str,
        ident: &str,
    ) -> Result<Option<PathPoint>, Damaged> {
        let approach = ProcedureName::new(airport, ProcedureKind::Approach, ident);
        approach.map_or(Ok(None), |approach| self.path_points.of(approach))
    }

    /// The station that the final segment of the approach `ident` of `airport` names.
    pub(super) fn final_station(
        &self,
        airport: &str,
        ident: &str,
    ) -> Result<Option<FinalStation>, Damaged> {
        let Some(approach) = ProcedureName::new(airport, ProcedureKind::Approach, ident) else {
            return Ok(None);
        };
        let last = self.missed_point(approach).map_err(|_| Damaged)?;
        let mut core = self.final_segment(approach);
        let first = core.find(|record| byte(record, 42) == b'F');
        stations::of_final_course(last, first, &self.places)
    }

    /// The channel of the approach `ident` of `airport`.
    pub(super) fn satellite_channel(&self, airport: &str, ident: &str) -> Option<SatelliteChannel> {
        let approach = ProcedureName::new(airport, ProcedureKind::Approach, ident)?;
        self.path_points.channel(approach)
    }

    /// The legs of the procedure `ident` of `airport` on one way through it.
    pub(super) fn of(
        &self,
        airport: &str,
        kind: ProcedureKind,
        ident: &str,
        route: Route<'_>,
    ) -> Result<Vec<PublishedLeg>, ProcedureError> {
        let Some(name) = ProcedureName::new(airport, kind, ident) else {
            return Ok(Vec::new());
        };
        let runway = self.branch(name, RUNWAY_PHASE, route.runway)?;
        let common = self.branch(name, COMMON_PHASE, None)?;
        let chosen = self.branch(name, ENROUTE_PHASE, route.transition)?;
        Ok(match kind {
            ProcedureKind::Approach => joined::approach(chosen, common),
            ProcedureKind::Departure => joined::route([runway, common, chosen]),
            ProcedureKind::Arrival => joined::route([chosen, common, runway]),
        })
    }

    /// The legs of a procedure that belong to a phase of it: those of the branch `ident`,
    /// or of the only one that the common phase has. None where no branch is asked for.
    fn branch(
        &self,
        name: ProcedureName,
        phase: u8,
        ident: Option<&str>,
    ) -> Result<Vec<PublishedLeg>, ProcedureError> {
        if ident.is_none() && phase != COMMON_PHASE {
            return Ok(Vec::new());
        }
        let records = || {
            self.records_of(name)
                .filter(|record| phase_of(name.part, record) == phase)
                .filter(|record| ident.is_none_or(|ident| text(record, 20, 25) == ident))
        };
        // A leg takes many times the room of its record.
        if records().nth(MOST_PROCEDURE_LEGS).is_some() {
            return Err(name.too_long());
        }
        let last = self.missed_point(name)?;
        let before = iter::once(None).chain(records().map(Some));
        let legs = before.zip(records()).map(|(before, record)| {
            let variation_deg =
                holds::variation_deg(record, before, last, &self.held_by_radio, &self.places);
            self.leg(name, record, variation_deg)
        });
        legs.collect()
    }

    /// The record of the missed approach point, where the final course leads to. None where `name` is
    /// of no approach, or of one without a final segment.
    ///
    /// A final segment has one. Without it nobody would be told where the approach ends, so that one
    /// whose mark is lost is an error.
    fn missed_point(&self, name: ProcedureName) -> Result<Option<&[u8]>, ProcedureError> {
        let mut marked = self
            .final_segment(name)
            .filter(|record| byte(record, 42) == b'M');
        let first = marked.next();
        let more = marked.count();
        match first {
            Some(last) if more == 0 => Ok(Some(last)),
            None if self.final_segment(name).next().is_none() => Ok(None),
            _ => Err(ProcedureError::MissedPoint {
                airport: shown(&name.airport),
                procedure: shown(&name.ident),
                found: more.saturating_add(usize::from(first.is_some())),
            }),
        }
    }

    /// The records of the final segment of an approach and of its missed approach.
    fn final_segment(&self, name: ProcedureName) -> impl Iterator<Item = &[u8]> {
        let is_approach = name.kind() == ProcedureKind::Approach;
        self.records_of(name)
            .filter(move |record| is_approach && phase_of(name.part, record) == COMMON_PHASE)
    }

    fn records_of(&self, name: ProcedureName) -> impl Iterator<Item = &[u8]> {
        let records = self.procedures.get(&name).into_iter().flatten();
        records.filter_map(|record| {
            let first = record.checked_mul(LEG_COLUMNS)?;
            self.records.get(first..first.checked_add(LEG_COLUMNS)?)
        })
    }

    /// The leg of `record`. Its course is meant by `variation_deg`, where another than its station or
    /// its airport tells that.
    fn leg(
        &self,
        name: ProcedureName,
        record: &[u8],
        variation_deg: Option<f64>,
    ) -> Result<PublishedLeg, ProcedureError> {
        coding::published(record, &self.places, variation_deg).map_err(|source| {
            ProcedureError::Leg {
                airport: shown(&name.airport),
                procedure: shown(&name.ident),
                sequence: text(record, 26, 29).to_owned(),
                source,
            }
        })
    }
}

impl ProcedureName {
    /// The identifier, as the file has it.
    pub(super) fn ident(&self) -> &str {
        text(&self.ident, 0, self.ident.len())
    }

    pub(super) const fn kind(&self) -> ProcedureKind {
        match self.part {
            b'D' => ProcedureKind::Departure,
            b'E' => ProcedureKind::Arrival,
            _ => ProcedureKind::Approach,
        }
    }

    /// What is told of one that has more legs than the avionics take.
    pub(super) fn too_long(&self) -> ProcedureError {
        ProcedureError::TooLong {
            airport: shown(&self.airport),
            procedure: shown(&self.ident),
            most: MOST_PROCEDURE_LEGS,
        }
    }

    fn new(airport: &str, kind: ProcedureKind, ident: &str) -> Option<Self> {
        Some(Self {
            airport: padded(airport)?,
            part: match kind {
                ProcedureKind::Departure => b'D',
                ProcedureKind::Arrival => b'E',
                ProcedureKind::Approach => b'F',
            },
            ident: padded(ident)?,
        })
    }

    /// The one named in the columns of a `line` that is about a `part` of procedures.
    pub(super) fn in_line(line: &[u8], part: u8) -> Option<Self> {
        Some(Self {
            airport: line.get(6..10)?.try_into().ok()?,
            part,
            ident: line.get(13..19)?.try_into().ok()?,
        })
    }
}

/// The procedure a line has a leg of. A leg can have a second line, which says nothing of how it is
/// flown. One that does not say which line it is can be that of a leg: it is taken as one, which
/// nobody can read.
fn procedure_name(line: &[u8]) -> Option<ProcedureName> {
    let part = byte(line, 12);
    let is_leg = byte(line, 0) == b'S'
        && matches!(byte(line, 4), b'P' | b'H')
        && matches!(part, b'D'..=b'F')
        && byte(line, 38) != b'2';
    ProcedureName::in_line(line, part).filter(|_| is_leg)
}

/// The phase of a procedure a record belongs to.
fn phase_of(part: u8, record: &[u8]) -> u8 {
    let of_runway = byte(record, 20) == b'R' && byte(record, 21) == b'W';
    match (part, byte(record, 19)) {
        (b'D', b'1' | b'4' | b'F') | (b'E', b'3' | b'6' | b'9') => RUNWAY_PHASE,
        (b'D', b'3' | b'6' | b'S' | b'V') | (b'E', b'1' | b'4' | b'7' | b'F') | (b'F', b'A') => {
            ENROUTE_PHASE
        }
        (b'D' | b'E', _) if of_runway => RUNWAY_PHASE,
        _ => COMMON_PHASE,
    }
}

/// `name` with blanks behind it, as the file has it.
fn padded<const N: usize>(name: &str) -> Option<[u8; N]> {
    let mut padded = [b' '; N];
    padded
        .get_mut(..name.len())?
        .copy_from_slice(name.as_bytes());
    Some(padded)
}

fn shown(name: &[u8]) -> String {
    String::from_utf8_lossy(name).trim_end().to_owned()
}
