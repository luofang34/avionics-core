// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The station that gives the final course of an approach.

#[cfg(test)]
mod tests;

use avionics_base::memory::Ident;
use avionics_base::navdata::{ApproachGuidance, FinalStation, FinalStationKind};

use super::Damaged;
use super::columns::{between, byte, is_first_line, text};
use super::places::Places;
use crate::procedures::title;

/// The one of the kind that the approach is flown by. The record `last` of the missed approach point
/// names it. That can have the station that the distance is measured from instead, and then the
/// record `first` of the final approach fix names it. None where neither names any.
pub(super) fn of_final_course(
    last: Option<&[u8]>,
    first: Option<&[u8]>,
    places: &Places,
) -> Result<Option<FinalStation>, Damaged> {
    let mut is_other = false;
    for record in [last, first].into_iter().flatten() {
        let wanted = kind_of_route(byte(record, 19));
        match kind_named(record)? {
            Some(kind) if wanted.is_none_or(|wanted| wanted == kind) => {
                return station(record, kind, places).map(Some);
            }
            Some(_) => is_other = true,
            None => {}
        }
    }
    if is_other { Err(Damaged) } else { Ok(None) }
}

/// What an approach of this kind of route is flown by. None: by satellites, or not told.
const fn kind_of_route(kind: u8) -> Option<FinalStationKind> {
    match title::word(kind).1 {
        ApproachGuidance::Ils | ApproachGuidance::Localizer => Some(FinalStationKind::Localizer),
        ApproachGuidance::Vor => Some(FinalStationKind::Range),
        ApproachGuidance::Ndb => Some(FinalStationKind::Beacon),
        _ => None,
    }
}

/// What the station is that `record` names. None where it names none.
fn kind_named(record: &[u8]) -> Result<Option<FinalStationKind>, Damaged> {
    if !is_first_line(record) {
        return Err(Damaged);
    }
    if text(record, 50, 54).is_empty() {
        return Ok(None);
    }
    Ok(Some(match between(record, 78, 80) {
        b"D " => FinalStationKind::Range,
        b"PI" => FinalStationKind::Localizer,
        // The section of a beacon can be blank.
        b"DB" | b"PN" | b"  " => FinalStationKind::Beacon,
        _ => return Err(Damaged),
    }))
}

/// The station of that `kind` that `record` names.
fn station(
    record: &[u8],
    kind: FinalStationKind,
    places: &Places,
) -> Result<FinalStation, Damaged> {
    let airport = between(record, 6, 10).try_into().map_err(|_| Damaged)?;
    let region = between(record, 54, 56).try_into().map_err(|_| Damaged)?;
    let ident = between(record, 50, 54);
    let find = |section| {
        let at = places.fix(section, ident, region, airport)?;
        let facts = places.facts(section, ident, region, airport)?;
        Some((at, facts.khz))
    };
    let found = match between(record, 78, 80) {
        b"  " => find(*b"DB").or_else(|| find(*b"PN")),
        section => section.try_into().ok().and_then(find),
    };
    let (at, khz) = found.ok_or(Damaged)?;
    Ok(FinalStation {
        kind,
        ident: Ident::new(text(record, 50, 54)).map_err(|_| Damaged)?,
        at,
        khz,
    })
}
