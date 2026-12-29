// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The station that a record names, as the aid of its leg.

#[cfg(test)]
mod tests;

use avionics_base::memory::Ident;
use avionics_base::navdata::{FinalStation, FinalStationKind};

use super::Damaged;
use super::columns::{between, is_first_line, text};
use super::places::Places;

/// The station in the columns of `record`. None where they are blank.
pub(super) fn named(record: &[u8], places: &Places) -> Result<Option<FinalStation>, Damaged> {
    if !is_first_line(record) {
        return Err(Damaged);
    }
    let ident = text(record, 50, 54);
    if ident.is_empty() {
        return Ok(None);
    }
    let airport = between(record, 6, 10).try_into().map_err(|_| Damaged)?;
    let region = between(record, 54, 56).try_into().map_err(|_| Damaged)?;
    let columns = between(record, 50, 54);
    let find = |section| {
        let at = places.fix(section, columns, region, airport)?;
        let facts = places.facts(section, columns, region, airport)?;
        Some((at, facts.khz))
    };
    let (kind, found) = match between(record, 78, 80) {
        b"D " => (FinalStationKind::Range, find(*b"D ")),
        b"PI" => (FinalStationKind::Localizer, find(*b"PI")),
        b"DB" => (FinalStationKind::Beacon, find(*b"DB")),
        b"PN" => (FinalStationKind::Beacon, find(*b"PN")),
        // The section of a beacon can be blank.
        b"  " => {
            let found = find(*b"DB").or_else(|| find(*b"PN"));
            (FinalStationKind::Beacon, found)
        }
        _ => return Err(Damaged),
    };
    let (at, khz) = found.ok_or(Damaged)?;
    Ok(Some(FinalStation {
        kind,
        ident: Ident::new(ident).map_err(|_| Damaged)?,
        at,
        khz,
    }))
}
