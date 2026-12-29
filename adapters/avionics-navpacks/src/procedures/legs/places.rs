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

use super::{byte, number, text, vhf_khz};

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
    fixes: BTreeMap<Name, LatLon>,
    stations: BTreeMap<([u8; 4], [u8; 2]), Station>,
    variations: BTreeMap<[u8; 4], f64>,
    facts: BTreeMap<Name, Facts>,
    localizers: BTreeMap<String, Vec<LatLon>>,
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

    /// Only the first line of a place, marked 0 or 1, has its position.
    fn place(&mut self, line: &[u8], kind: Kind, section: [u8; 2]) -> Option<()> {
        if !matches!(byte(line, 21), b'0' | b'1') {
            return None;
        }
        let airport = line.get(6..10)?.try_into().ok()?;
        let at = position(line.get(32..51)?, 9);
        let region = line.get(19..21)?.try_into().ok()?;
        let ident = match kind {
            Kind::Waypoint | Kind::Runway => line.get(13..18)?,
            Kind::Beacon | Kind::Station | Kind::Localizer => line.get(13..17)?,
            Kind::Airport => line.get(6..10)?,
        };
        match kind {
            Kind::Station => {
                let distance_at = position(line.get(55..74)?, 9);
                let station = Station {
                    at: at.or(distance_at)?,
                    distance_at: distance_at.or(at)?,
                    variation_deg: variation(line.get(74..79)?),
                    of_localizer: byte(line, 28) == b'I',
                };
                let ident = ident.try_into().ok()?;
                self.stations.insert((ident, region), station);
            }
            Kind::Airport => {
                if let Some(variation_deg) = variation(line.get(51..56)?) {
                    self.variations.insert(airport, variation_deg);
                }
            }
            Kind::Localizer => {
                if let Some(antenna) = at {
                    let ident = text(line, 13, 17).to_owned();
                    self.localizers.entry(ident).or_default().push(antenna);
                }
            }
            Kind::Waypoint | Kind::Runway | Kind::Beacon => {}
        }
        let name = Name::new(section, ident, region, airport)?;
        self.fixes
            .insert(name, at.or(position(line.get(55..74)?, 9))?);
        self.facts.extend(facts(line, kind).map(|it| (name, it)));
        Some(())
    }

    /// The place `ident` of `region` in `section`, for a leg at `airport`.
    pub(super) fn fix(
        &self,
        section: [u8; 2],
        ident: &[u8],
        region: [u8; 2],
        airport: [u8; 4],
    ) -> Option<LatLon> {
        let name = Name::new(section, ident, region, airport)?;
        self.fixes.get(&name).copied()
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
    pub(super) fn station(&self, ident: [u8; 4], region: [u8; 2]) -> Option<Station> {
        self.stations.get(&(ident, region)).copied()
    }

    /// The antennas of the localizers `ident`. Several airports have one of the same name.
    pub(super) fn localizers(&self, ident: &str) -> &[LatLon] {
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

fn facts(line: &[u8], kind: Kind) -> Option<Facts> {
    let station = |khz| Facts {
        name: text(line, 93, 123).to_owned(),
        khz,
        elevation_ft: None,
    };
    match kind {
        Kind::Station => Some(station(vhf_khz(line))),
        // Tenths of kilohertz.
        Kind::Beacon => {
            let tenths = text(line, 22, 27).parse::<u32>().ok();
            Some(station(tenths.map(|tenths| tenths / 10)))
        }
        Kind::Runway => Some(Facts {
            elevation_ft: number(line, 66, 71),
            ..Facts::default()
        }),
        Kind::Waypoint | Kind::Localizer | Kind::Airport => None,
    }
}

/// `N39404054W075362399`: degrees, minutes, seconds and hundredths, or finer parts of them. The
/// latitude has `north` columns.
pub(super) fn position(columns: &[u8], north: usize) -> Option<LatLon> {
    let (north, east) = columns.split_at_checked(north)?;
    let lat_deg = angle(north, 2, (b'N', b'S'))?;
    let lon_deg = angle(east, 3, (b'E', b'W'))?;
    Some(LatLon::new(lat_deg, lon_deg))
}

fn angle(columns: &[u8], degrees: usize, (plus, minus): (u8, u8)) -> Option<f64> {
    let (side, digits) = columns.split_first()?;
    let digits = core::str::from_utf8(digits).ok()?;
    let (whole, rest) = digits.split_at_checked(degrees)?;
    let (minutes, seconds) = rest.split_at_checked(2)?;
    let parts = (2..seconds.len()).fold(1.0, |parts, _| parts * 10.0);
    let number = |digits: &str| digits.parse::<u32>().ok().map(f64::from);
    let size = number(whole)? + number(minutes)? / 60.0 + number(seconds)? / (3_600.0 * parts);
    if *side == plus {
        Some(size)
    } else if *side == minus {
        Some(-size)
    } else {
        None
    }
}

/// `W0110`: tenths of a degree, east positive. `T` is a zero set to true north.
fn variation(columns: &[u8]) -> Option<f64> {
    let (side, digits) = columns.split_first()?;
    let tenths: u32 = core::str::from_utf8(digits).ok()?.parse().ok()?;
    let size = f64::from(tenths) / 10.0;
    match side {
        b'E' => Some(size),
        b'W' => Some(-size),
        b'T' => Some(0.0),
        _ => None,
    }
}
