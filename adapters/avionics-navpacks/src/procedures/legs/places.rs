// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The places the legs of a file refer to.

#[cfg(test)]
mod tests;

use alloc::borrow::ToOwned;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::earth::LatLon;

use super::columns::{self, Damaged, between, figures, filled};
use super::{byte, text, vhf_khz};

/// A name in the file: the section it is in, its identifier, the region, and for a name that
/// only one airport knows, that airport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Name {
    section: [u8; 2],
    ident: [u8; 5],
    region: [u8; 2],
    airport: [u8; 4],
}

/// A station for bearings and distances.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Station {
    /// Where bearings are measured from.
    pub(super) at: LatLon,
    /// Where distances are measured from.
    pub(super) distance_at: LatLon,
    /// How far its zero bearing is east of true north, degrees.
    pub(super) variation_deg: Option<f64>,
    /// Whether it is the distance equipment of a localizer, which stands beside the runway.
    pub(super) of_localizer: bool,
}

/// What a file has of a radio station or the end of a runway beside its place.
#[derive(Debug, Clone, Default, PartialEq)]
pub(in crate::procedures) struct Facts {
    /// The name of a station.
    pub(in crate::procedures) name: String,
    /// The frequency of a station, kilohertz.
    pub(in crate::procedures) khz: Option<u32>,
    /// The elevation of a threshold above mean sea level, feet.
    pub(in crate::procedures) elevation_ft: Option<f64>,
}

/// The fixes, stations and airports of a file.
#[derive(Debug, Clone, Default)]
pub(super) struct Places {
    fixes: BTreeMap<Name, Result<LatLon, Damaged>>,
    stations: BTreeMap<([u8; 4], [u8; 2]), Result<Station, Damaged>>,
    variations: BTreeMap<[u8; 4], f64>,
    facts: BTreeMap<Name, Facts>,
    localizers: BTreeMap<String, Vec<Result<LatLon, Damaged>>>,
}

impl Places {
    /// Takes in the place of a line, if it has one.
    pub(super) fn take(&mut self, line: &[u8]) {
        if byte(line, 0) != b'S' {
            return;
        }
        let part = (byte(line, 4), byte(line, 5), byte(line, 12));
        let (kind, section) = match part {
            (b'E', b'A', _) => (Kind::Waypoint, *b"EA"),
            (b'P', _, b'C') => (Kind::Waypoint, *b"PC"),
            (b'H', _, b'C') => (Kind::Waypoint, *b"HC"),
            (b'D', b' ', _) => (Kind::Station, *b"D "),
            (b'D', b'B', _) => (Kind::Beacon, *b"DB"),
            (b'P', b'N', _) => (Kind::Beacon, *b"PN"),
            (b'P', _, b'G') => (Kind::Runway, *b"PG"),
            (b'P', _, b'I') => (Kind::Localizer, *b"PI"),
            (b'P', _, b'A') => (Kind::Airport, *b"PA"),
            (b'H', _, b'A') => (Kind::Airport, *b"HA"),
            _ => return,
        };
        self.place(line, kind, section);
    }

    /// Only the first line of a place, marked 0 or 1, has its position. One that does not say which
    /// line it is can be the first, and nobody can read it.
    fn place(&mut self, line: &[u8], kind: Kind, section: [u8; 2]) -> Option<()> {
        let is_first = matches!(byte(line, 21), b'0' | b'1');
        if byte(line, 21) == b'2' {
            return None;
        }
        let airport = line.get(6..10)?.try_into().ok()?;
        let region = line.get(19..21)?.try_into().ok()?;
        let ident = match kind {
            Kind::Waypoint | Kind::Runway => line.get(13..18)?,
            Kind::Beacon | Kind::Station | Kind::Localizer => line.get(13..17)?,
            Kind::Airport => line.get(6..10)?,
        };
        let facts = facts(line, kind);
        let at = match (&facts, kind) {
            _ if !is_first => Err(Damaged),
            // A leg by a localizer needs only its place. Whoever asks for its frequency finds that
            // it has no facts.
            (Ok(_), _) | (Err(_), Kind::Localizer) => position_at(line, 32),
            (Err(damaged), _) => Err(*damaged),
        };
        let at = match kind {
            Kind::Station => {
                let station = at.and_then(|at| station(line, at)).transpose()?;
                self.stations
                    .insert((ident.try_into().ok()?, region), station);
                Some(station.map(|station| station.at))
            }
            Kind::Airport => {
                let variation = filled(between(line, 51, 56), columns::variation_deg);
                // Where it is damaged the airport has none, and no course is made with it.
                let variation = variation.ok().flatten();
                self.variations.extend(variation.map(|deg| (airport, deg)));
                at.transpose()
            }
            Kind::Localizer => {
                let ident = text(line, 13, 17).to_owned();
                let antennas = self.localizers.entry(ident).or_default();
                antennas.extend(at.transpose());
                at.transpose()
            }
            Kind::Waypoint | Kind::Runway | Kind::Beacon => at.transpose(),
        };
        let name = Name::new(section, ident, region, airport)?;
        self.fixes.insert(name, at?);
        self.facts
            .extend(facts.ok().flatten().map(|facts| (name, facts)));
        Some(())
    }

    /// Whether the file has that place, also where its line cannot be read.
    pub(super) fn has(
        &self,
        section: [u8; 2],
        ident: &[u8],
        region: [u8; 2],
        airport: [u8; 4],
    ) -> bool {
        let name = Name::new(section, ident, region, airport);
        name.is_some_and(|name| self.fixes.contains_key(&name))
    }

    /// The place `ident` of `region` in `section`, for a leg at `airport`. None also where its line
    /// cannot be read.
    pub(super) fn fix(
        &self,
        section: [u8; 2],
        ident: &[u8],
        region: [u8; 2],
        airport: [u8; 4],
    ) -> Option<LatLon> {
        let name = Name::new(section, ident, region, airport)?;
        self.fixes.get(&name)?.ok()
    }

    /// What there is of that place beside where it is.
    pub(super) fn facts(
        &self,
        section: [u8; 2],
        ident: &[u8],
        region: [u8; 2],
        airport: [u8; 4],
    ) -> Option<&Facts> {
        self.facts.get(&Name::new(section, ident, region, airport)?)
    }

    /// The station `ident` of `region`. A localizer's distance equipment stands in the file
    /// as a station of the same name.
    pub(super) fn station(
        &self,
        ident: [u8; 4],
        region: [u8; 2],
    ) -> Option<Result<Station, Damaged>> {
        self.stations.get(&(ident, region)).copied()
    }

    /// The antennas of the localizers `ident`. Several airports have one of the same name.
    pub(super) fn localizers(&self, ident: &str) -> &[Result<LatLon, Damaged>] {
        self.localizers.get(ident).map_or(&[], Vec::as_slice)
    }

    /// How far magnetic north is east of true north at `airport`, degrees.
    pub(super) fn variation_deg(&self, airport: [u8; 4]) -> Option<f64> {
        self.variations.get(&airport).copied()
    }
}

/// How a line gives its place.
#[derive(Clone, Copy)]
enum Kind {
    Waypoint,
    Station,
    Beacon,
    Localizer,
    Runway,
    Airport,
}

impl Name {
    /// A name that is one in its whole region goes without its airport, and one that is of an
    /// airport goes without its region: legs do not always give them the same way.
    fn new(section: [u8; 2], ident: &[u8], region: [u8; 2], airport: [u8; 4]) -> Option<Self> {
        const BLANK: u8 = b' ';
        let mut padded = [BLANK; 5];
        padded.get_mut(..ident.len())?.copy_from_slice(ident);
        let (region, airport) = match &section {
            b"EA" | b"D " | b"DB" => (region, [BLANK; 4]),
            b"PA" | b"HA" => ([BLANK; 2], [BLANK; 4]),
            b"PG" | b"PI" => ([BLANK; 2], airport),
            _ => (region, airport),
        };
        Some(Self {
            section,
            ident: padded,
            region,
            airport,
        })
    }
}

/// The station of a `line`, whose bearings are measured from `at`. One that has only its distance
/// equipment is where that is.
fn station(line: &[u8], at: Option<LatLon>) -> Result<Option<Station>, Damaged> {
    let distance_at = position_at(line, 55)?;
    let variation_deg = filled(between(line, 74, 79), columns::variation_deg)?;
    let places = at.or(distance_at).zip(distance_at.or(at));
    Ok(places.map(|(at, distance_at)| Station {
        at,
        distance_at,
        variation_deg,
        of_localizer: byte(line, 28) == b'I',
    }))
}

fn facts(line: &[u8], kind: Kind) -> Result<Option<Facts>, Damaged> {
    let station = |khz: fn(&[u8]) -> Option<u32>| {
        Ok(Some(Facts {
            name: text(line, 93, 123).to_owned(),
            khz: filled(between(line, 22, 27), khz)?,
            elevation_ft: None,
        }))
    };
    match kind {
        Kind::Station => station(vhf_khz),
        Kind::Localizer => Ok(Some(Facts {
            khz: filled(between(line, 22, 27), vhf_khz)?,
            ..Facts::default()
        })),
        Kind::Beacon => station(columns::beacon_khz),
        Kind::Runway => Ok(Some(Facts {
            elevation_ft: filled(between(line, 66, 71), columns::height)?,
            ..Facts::default()
        })),
        Kind::Waypoint | Kind::Airport => Ok(None),
    }
}

/// The place in the columns of a `line` from `first`.
fn position_at(line: &[u8], first: usize) -> Result<Option<LatLon>, Damaged> {
    let columns = between(line, first, first.saturating_add(19));
    filled(columns, |columns| position(columns, 9))
}

/// `N39404054W075362399`: degrees, minutes, seconds and hundredths, or finer parts of them. The
/// latitude has `north` columns.
pub(super) fn position(columns: &[u8], north: usize) -> Option<LatLon> {
    let (north, east) = columns.split_at_checked(north)?;
    let lat_deg = angle(north, 2, (b'N', b'S'))?;
    let lon_deg = angle(east, 3, (b'E', b'W'))?;
    let at = LatLon::new(lat_deg, lon_deg);
    at.is_on_earth().then_some(at)
}

fn angle(columns: &[u8], degrees: usize, (plus, minus): (u8, u8)) -> Option<f64> {
    let (side, digits) = columns.split_first()?;
    let (whole, rest) = digits.split_at_checked(degrees)?;
    let (minutes, seconds) = rest.split_at_checked(2)?;
    let parts = (2..seconds.len()).fold(1.0, |parts, _| parts * 10.0);
    let sixtieths = |of: Option<f64>| of.filter(|size| *size < 60.0);
    let minutes = sixtieths(figures(minutes))?;
    let seconds = sixtieths(figures(seconds).map(|size| size / parts))?;
    let size = figures(whole)? + minutes / 60.0 + seconds / 3_600.0;
    if *side == plus {
        Some(size)
    } else if *side == minus {
        Some(-size)
    } else {
        None
    }
}
