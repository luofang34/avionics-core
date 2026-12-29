// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Opens the packs in the folders of a computer.

#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::io::{ErrorKind, Read as _};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use avionics_base::navdata::{NavDb, NavDbError};
use avionics_navpacks::{Airports, Listed, Packs, Procedures, Waypoints};

use crate::manifest;

const AIRPORTS: &str = "global_airports.bin";
const WAYPOINTS: &str = "nasr_waypoints.bin";
const PROCEDURES: &str = "FAACIFP18";
/// As much of the text file of procedures as its first line has.
const FIRST_LINE: u64 = 132;

/// The packs in `places` as one database, for a flight at `utc_s`, in seconds from 1970.
///
/// The navaids and fixes are those of the first folder that has them in a readable state. Where
/// they have their sum beside them and it does not match, they are damaged.
///
/// The airports, of which there are always some, are the newest that have begun, of all the folders
/// and of what lies within the program. Of equally new ones the first folder's count.
///
/// The procedures are the newest that have begun, of the folders that have them in a readable state.
/// They too are damaged where they do not match the sum beside them.
///
/// Of each the edition can have ended all the same, which is a warning in the log.
///
/// # Errors
///
/// [`NavDbError::Unreadable`] if not even the airports within the program can be read.
pub fn open_blocking(places: &[PathBuf], utc_s: i64) -> Result<Packs, NavDbError> {
    let built_in = Airports::built_in()?;
    let begun = |airports: &Airports| begun_utc_s(airports, utc_s);
    let read = readable_blocking(places, AIRPORTS, |pack, _| Airports::read(pack));
    let newest = read.reduce(|best, other| {
        let is_newer = begun(&other.1) > begun(&best.1);
        if is_newer { other } else { best }
    });
    let airports = match newest {
        Some((folder, read)) if begun(&read) >= begun(&built_in) => {
            tracing::info!(folder = %folder.display(), "airports");
            read
        }
        _ => {
            tracing::info!("the airports are those within the program");
            built_in
        }
    };
    if !window_utc_s(&airports)[1].is_some_and(|ends| utc_s < ends) {
        tracing::warn!("the airports are not known to be in force");
    }
    let mut waypoints = readable_blocking(places, WAYPOINTS, |pack, path| {
        let folder = path.parent().unwrap_or(path);
        let sum = sum_blocking(path);
        let manifest = manifest::read_blocking(folder).inspect_err(|error| {
            let error = error as &dyn std::error::Error;
            tracing::warn!(
                error,
                "nobody can tell of which cycle the navaids and fixes are"
            );
        });
        if let Ok(manifest) = &manifest
            && !manifest.is_in_force(utc_s)
        {
            let [year, month, day] = manifest.first_day;
            tracing::warn!(year, month, day, "the navaids and fixes are not in force");
        }
        let listed = Listed {
            sha256_hex: sum.as_deref(),
            // The pack does not say of which day it is, so it is taken for one of the edition
            // that it lies beside.
            effective_ymd: manifest.ok().map(|manifest| manifest.first_day),
        };
        Waypoints::read(pack, &listed)
    });
    let waypoints = waypoints.next();
    if let Some((folder, _)) = &waypoints {
        tracing::info!(folder = %folder.display(), "navaids and fixes");
    } else {
        tracing::warn!(?places, "there are no navaids and fixes");
    }
    let packs = Packs::new(airports, waypoints.map(|(_, waypoints)| waypoints));
    Ok(packs.with_procedures(procedures_blocking(places, utc_s)))
}

/// The newest procedures in `places` that have begun at `utc_s`, or else the first that can be read.
fn procedures_blocking(places: &[PathBuf], utc_s: i64) -> Option<Procedures> {
    let windows = places.iter().map(|folder| {
        let head = head_blocking(&folder.join(PROCEDURES));
        head.and_then(|head| Procedures::window_utc_s(&head))
    });
    let begun = |window: Option<[i64; 2]>| window.map(|[from, _]| from).filter(|it| *it <= utc_s);
    let mut newest_first: Vec<_> = windows.map(begun).zip(places).collect();
    newest_first.sort_by_key(|(begun, _)| Reverse(*begun));
    let folders: Vec<_> = newest_first
        .into_iter()
        .map(|(_, folder)| folder.clone())
        .collect();
    let mut read = readable_blocking(&folders, PROCEDURES, |text, path| {
        Procedures::read(text, sum_blocking(path).as_deref())
    });
    let Some((folder, procedures)) = read.next() else {
        tracing::warn!(?places, "there are no procedures");
        return None;
    };
    tracing::info!(folder = %folder.display(), "procedures");
    let [from, until] = window_utc_s(&procedures);
    let is_in_force =
        from.is_some_and(|from| from <= utc_s) && until.is_some_and(|until| utc_s < until);
    if !is_in_force {
        tracing::warn!("the procedures are not known to be in force");
    }
    Some(procedures)
}

/// The first line of the file at `path`, or what there is of it.
fn head_blocking(path: &Path) -> Option<Vec<u8>> {
    let mut head = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(FIRST_LINE).read_to_end(&mut head).ok()?;
    Some(head)
}

/// What `read` makes of each file `name` in `places` that it can read, and the folder of it.
fn readable_blocking<'a, T, E: std::error::Error + 'static>(
    places: &'a [PathBuf],
    name: &'a str,
    read: impl Fn(&[u8], &Path) -> Result<T, E> + 'a,
) -> impl Iterator<Item = (&'a Path, T)> {
    places.iter().filter_map(move |folder| {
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
        Some((folder.as_path(), read.ok()?))
    })
}

/// The sum that lies beside `path` in a file of its own, `<sum>  <name>`. None if there is no such
/// file. One that cannot be read is a sum that nothing matches.
fn sum_blocking(path: &Path) -> Option<String> {
    let mut beside = path.as_os_str().to_owned();
    beside.push(".sha256");
    let text = match std::fs::read_to_string(beside) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return None,
        Err(_) => String::new(),
    };
    Some(text.split_whitespace().next().unwrap_or("").to_owned())
}

/// When the edition of `airports` began. None if it has not at `utc_s`, or nobody can tell.
fn begun_utc_s(airports: &Airports, utc_s: i64) -> Option<i64> {
    window_utc_s(airports)[0].filter(|began| *began <= utc_s)
}

/// From when until when the edition of `pack` holds. None where nobody can tell.
fn window_utc_s(pack: &impl NavDb) -> [Option<i64>; 2] {
    let mut window = [None; 2];
    let asked = pack.editions(&mut |edition| {
        window = [edition.effective_utc_s, edition.expires_utc_s];
        ControlFlow::Break(())
    });
    if asked.is_err() {
        return [None; 2];
    }
    window
}
