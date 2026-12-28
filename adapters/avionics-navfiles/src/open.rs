// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Opens the packs in the folders of a computer.

#[cfg(test)]
mod tests;

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use avionics_base::navdata::{NavDb, NavDbError};
use avionics_navpacks::{Airports, Listed, Packs, Waypoints};

use crate::manifest;

const AIRPORTS: &str = "global_airports.bin";
const WAYPOINTS: &str = "nasr_waypoints.bin";

/// The packs in `places` as one database, for a flight at `utc_s`, in seconds from 1970.
///
/// Each pack is that of the first folder that has it in a readable state. The airports are those
/// or the ones within the program, whichever are the newer of what is in force. Where a file has
/// its sum beside it, one that does not match is damaged.
///
/// # Errors
///
/// [`NavDbError::Unreadable`] if not even the airports within the program can be read.
pub fn open_blocking(places: &[PathBuf], utc_s: i64) -> Result<Packs, NavDbError> {
    let built_in = Airports::built_in()?;
    let airports = match first_blocking(places, AIRPORTS, |pack, _| Airports::read(pack)) {
        Some(read) if begun_utc_s(&read, utc_s) >= begun_utc_s(&built_in, utc_s) => read,
        _ => {
            tracing::info!("the airports are those within the program");
            built_in
        }
    };
    let waypoints = first_blocking(places, WAYPOINTS, |pack, path| {
        let folder = path.parent().unwrap_or(path);
        let sum = sum_blocking(path);
        let listed = Listed {
            sha256_hex: sum.as_deref(),
            // The pack does not say of which day it is, so it is taken for one of the edition
            // that it lies beside.
            effective_ymd: manifest::read_blocking(folder)
                .ok()
                .map(|manifest| manifest.first_day),
        };
        Waypoints::read(pack, &listed)
    });
    if waypoints.is_none() {
        tracing::warn!(?places, "there are no navaids and fixes");
    }
    Ok(Packs::new(airports, waypoints))
}

/// What `read` makes of the first file `name` in `places` that it can read.
fn first_blocking<T>(
    places: &[PathBuf],
    name: &str,
    read: impl Fn(&[u8], &Path) -> Result<T, NavDbError>,
) -> Option<T> {
    places.iter().find_map(|folder| {
        let path = folder.join(name);
        if !path.is_file() {
            return None;
        }
        let bytes = std::fs::read(&path).inspect_err(|error| {
            let error = error as &dyn std::error::Error;
            tracing::warn!(path = %path.display(), error, "a pack cannot be read");
        });
        let read = read(&bytes.ok()?, &path).inspect_err(|error| {
            let error = error as &dyn std::error::Error;
            tracing::warn!(path = %path.display(), error, "a pack is not used");
        });
        let read = read.ok()?;
        tracing::info!(path = %path.display(), "navigation data");
        Some(read)
    })
}

/// The sum that lies beside `path` in a file of its own, `<sum>  <name>`. None if there is none.
fn sum_blocking(path: &Path) -> Option<String> {
    let mut beside = path.as_os_str().to_owned();
    beside.push(".sha256");
    let text = std::fs::read_to_string(beside).ok()?;
    Some(text.split_whitespace().next().unwrap_or("").to_owned())
}

/// When the edition of `airports` began. None if it has not at `utc_s`, or nobody can tell.
fn begun_utc_s(airports: &Airports, utc_s: i64) -> Option<i64> {
    let mut began = None;
    let asked = airports.editions(&mut |edition| {
        began = edition.effective_utc_s;
        ControlFlow::Break(())
    });
    asked.ok()?;
    began.filter(|began| *began <= utc_s)
}
