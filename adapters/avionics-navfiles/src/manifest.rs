// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the manifest in a folder says of the packs beside it.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The names a manifest can have. The first is that of the waypoints alone, which counts for them
/// before that of the whole edition.
pub(crate) const MANIFESTS: [&str; 3] = [
    "waypoints_faa_nasr_waypoints.json",
    "flightbag_nasr_manifest.json",
    "manifest.json",
];

const DAY_S: i64 = 86_400;

/// Why nobody can tell of which cycle a folder is.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ManifestError {
    #[error("there is no manifest in {}", folder.display())]
    None { folder: PathBuf },
    #[error("reading {} failed", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("the manifest {} cannot be understood", path.display())]
    Unreadable {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("the manifest {} is of the time from {from:?} until {until:?}", path.display())]
    Window {
        path: PathBuf,
        from: String,
        until: String,
    },
}

#[derive(Deserialize)]
struct Written {
    effective_from_utc: String,
    effective_until_utc: String,
    authority: Option<String>,
    upstream_nasr: Option<Upstream>,
    correction: Option<Correction>,
}

#[derive(Deserialize)]
struct Upstream {
    authority: Option<String>,
}

/// Assumed: that a cycle which is published again says so in its manifest, and with a number.
#[derive(Deserialize)]
struct Correction {
    number: u64,
}

/// Of which cycle a folder is, and who published it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Manifest {
    /// Whose data it is, where the manifest names somebody.
    pub(crate) authority: Option<String>,
    /// From when until when it is in force, seconds from 1970.
    pub(crate) window: [i64; 2],
    /// The first day: year, month, day.
    pub(crate) first_day: [u16; 3],
    /// How often it was corrected after it was published. None of it counts for a folder whose
    /// first manifest does not say so.
    pub(crate) correction: u64,
}

impl Manifest {
    /// Whether its data hold at `utc_s`, in seconds from 1970.
    pub(crate) const fn is_in_force(&self, utc_s: i64) -> bool {
        self.window[0] <= utc_s && utc_s < self.window[1]
    }

    /// Whether it is a later correction of the same cycle by the same authority as `other`.
    pub(crate) fn corrects(&self, other: &Self) -> bool {
        self.authority == other.authority
            && self.window == other.window
            && self.correction > other.correction
    }
}

/// What the first manifest in `folder` says.
pub(crate) fn read_blocking(folder: &Path) -> Result<Manifest, ManifestError> {
    let paths = MANIFESTS.iter().map(|name| folder.join(name));
    let Some(path) = paths.into_iter().find(|path| path.is_file()) else {
        let folder = folder.to_owned();
        return Err(ManifestError::None { folder });
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(source) => return Err(ManifestError::Read { path, source }),
    };
    let written: Written = match serde_json::from_slice(&bytes) {
        Ok(written) => written,
        Err(source) => return Err(ManifestError::Unreadable { path, source }),
    };
    let [from, until] = [written.effective_from_utc, written.effective_until_utc];
    match (instant(&from), instant(&until)) {
        (Some((begins, first_day)), Some((ends, _))) if begins < ends => Ok(Manifest {
            authority: written
                .upstream_nasr
                .and_then(|upstream| upstream.authority)
                .or(written.authority),
            window: [begins, ends],
            first_day,
            correction: written.correction.map_or(0, |correction| correction.number),
        }),
        _ => Err(ManifestError::Window { path, from, until }),
    }
}

/// `2026-12-24T09:01:00Z` in seconds from 1970, and its day.
fn instant(utc: &str) -> Option<(i64, [u16; 3])> {
    let (day, time) = utc.strip_suffix('Z')?.split_once('T')?;
    let day = numbers(day, '-')?;
    let [hour, minute, second] = numbers(time, ':')?.map(i64::from);
    let is_real = hour < 24 && minute < 60 && second < 60;
    let of_day = (hour * 60 + minute) * 60 + second;
    is_real.then_some((days(day)? * DAY_S + of_day, day))
}

fn numbers(text: &str, between: char) -> Option<[u16; 3]> {
    let mut parts = text.split(between).map(str::parse::<u16>);
    match [parts.next(), parts.next(), parts.next(), parts.next()] {
        [Some(Ok(first)), Some(Ok(second)), Some(Ok(third)), None] => Some([first, second, third]),
        _ => None,
    }
}

/// Days from 1970 to a day of the civil calendar. None if there is no such day.
fn days([year, month, day]: [u16; 3]) -> Option<i64> {
    let is_leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let longest = match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if day == 0 || day > longest {
        return None;
    }
    let [year, month, day] = [year, month, day].map(i64::from);
    // A year that begins in March has its leap day at the end.
    let year = if month <= 2 { year - 1 } else { year };
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let leap_days = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    Some(365 * year + leap_days + of_year - 719_468)
}

#[cfg(test)]
pub(crate) mod tests;
