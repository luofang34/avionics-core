// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! In which folders of a computer navigation data lie, the most trusted first.

#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::path::{Path, PathBuf};

use crate::manifest::{self, Manifest};

/// Where a computer keeps what is this user's. A host that knows better fills in its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folders {
    /// The folder of navigation data that the user has named. It takes the place of the one that
    /// the simulator keeps.
    pub named: Option<PathBuf>,
    /// Where programs keep their data.
    pub of_programs: Option<PathBuf>,
    /// Where the user's own files are.
    pub home: Option<PathBuf>,
}

impl Folders {
    /// Those that this computer tells a program.
    ///
    /// `SIMULATE_NAVDATA_DIR` names a folder of navigation data.
    #[must_use]
    pub fn of_this_computer() -> Self {
        let variable = |name| {
            let value = std::env::var_os(name).filter(|value| !value.is_empty());
            value.map(PathBuf::from)
        };
        let home = std::env::home_dir();
        let below_home = |folder| home.as_ref().map(|home| home.join(folder));
        let of_programs = if cfg!(target_os = "macos") {
            below_home("Library/Application Support")
        } else if cfg!(target_os = "windows") {
            variable("LOCALAPPDATA")
        } else {
            variable("XDG_DATA_HOME").or_else(|| below_home(".local/share"))
        };
        Self {
            named: variable("SIMULATE_NAVDATA_DIR"),
            of_programs,
            home,
        }
    }

    /// The folders with navigation data for a flight at `utc_s`, in seconds from 1970, the most
    /// trusted first.
    ///
    /// The user's own comes first, whatever its cycle: the one named, or else the one that the
    /// simulator fills, so that a panel shows the navaids that its simulator has. After it come
    /// the cycles that were built on this computer and are in force, see
    /// [`cycles_in_force_blocking`]. One of those that corrects the user's own goes before it: a
    /// cycle is published again when it was wrong. Finally, `Flightbag/dist` in the user's home is
    /// appended as a fallback when it is a directory and not already listed.
    #[must_use]
    pub fn places_blocking(&self, utc_s: i64) -> Vec<PathBuf> {
        let of_simulator = || Some(self.of_programs.as_ref()?.join("Simulate/navdata"));
        let own = self.named.clone().or_else(of_simulator);
        if let Some(named) = self.named.as_ref().filter(|folder| !folder.is_dir()) {
            tracing::warn!(folder = %named.display(), "there is no such folder of navigation data");
        }
        let own = own.filter(|folder| folder.is_dir());
        let built = self.home.as_ref();
        let built = built.map(|home| home.join("Flightbag/dist/cycles"));
        let built = built.map_or_else(Vec::new, |cycles| in_force_blocking(&cycles, utc_s));
        let of_own = own
            .as_ref()
            .and_then(|folder| manifest::read_blocking(folder).ok());
        let is_correction = |cycle: &Cycle| {
            let own = of_own.as_ref();
            own.is_some_and(|own| cycle.manifest.corrects(own))
        };
        let (corrections, others): (Vec<_>, Vec<_>) = built.into_iter().partition(is_correction);
        let corrections = corrections.into_iter().map(|cycle| cycle.folder);
        let others = others.into_iter().map(|cycle| cycle.folder);
        let mut places: Vec<PathBuf> = corrections.chain(own).chain(others).collect();
        if let Some(dist) = self
            .home
            .as_ref()
            .map(|home| home.join("Flightbag/dist"))
            .filter(|dir| dir.is_dir() && !places.contains(dir))
        {
            places.push(dist);
        }
        places
    }
}

/// A folder and of which cycle it is.
struct Cycle {
    folder: PathBuf,
    manifest: Manifest,
}

/// The folders in `cycles` whose cycle is in force at `utc_s`, in seconds from 1970, the one that
/// counts most first; and without one in force those of the cycle that ended last. A cycle that
/// has not begun is never among them: the next one is published weeks ahead.
///
/// A cycle that was corrected lies in several folders. The later correction comes first, and the
/// others follow for what is missing in it. Authorities follow one another by their names,
/// whatever each has corrected. A folder without a readable manifest is no cycle, which the log
/// says.
#[must_use]
pub fn cycles_in_force_blocking(cycles: &Path, utc_s: i64) -> Vec<PathBuf> {
    let found = in_force_blocking(cycles, utc_s).into_iter();
    found.map(|cycle| cycle.folder).collect()
}

fn in_force_blocking(cycles: &Path, utc_s: i64) -> Vec<Cycle> {
    let entries = std::fs::read_dir(cycles).into_iter().flatten();
    let folders = entries.filter_map(|entry| Some(entry.ok()?.path()));
    let mut begun: Vec<Cycle> = folders
        .filter(|folder| folder.is_dir())
        .filter_map(|folder| {
            let read = manifest::read_blocking(&folder).inspect_err(|error| {
                let error = error as &dyn std::error::Error;
                tracing::warn!(error, "a folder is no cycle of navigation data");
            });
            let manifest = read.ok()?;
            let has_begun = manifest.window[0] <= utc_s;
            has_begun.then_some(Cycle { folder, manifest })
        })
        .collect();
    let is_in_force = |cycle: &Cycle| cycle.manifest.is_in_force(utc_s);
    let begins = |cycle: &Cycle| cycle.manifest.window[0];
    if begun.iter().any(is_in_force) {
        begun.retain(is_in_force);
    } else {
        let last = begun.iter().map(begins).max();
        begun.retain(|cycle| Some(begins(cycle)) == last);
    }
    begun.sort_by_cached_key(|cycle| {
        let manifest = &cycle.manifest;
        (
            Reverse(begins(cycle)),
            manifest.authority.clone(),
            Reverse(manifest.correction),
            Reverse(cycle.folder.clone()),
        )
    });
    begun
}
