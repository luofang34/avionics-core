// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Obstacles, from the text form of the American aviation authority's Digital Obstacle File.
//!
//! The columns are those of the daily file's published description: latitude 36-47,
//! longitude 49-61, height above ground 84-88, top above mean sea level 90-94, lighting 96,
//! the last action on the record 119.

#[cfg(test)]
mod tests;

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{Count, Database, Edition, Found, Holds, NavDb, NavDbError, Obstacle};

use crate::dates::{self, Dates};
use crate::grid::{Bounds, Grid, keep_nearest};

const COVERAGE: &str = "Obstacles";
/// How long the authority lets a file stand before the next, days.
const GOOD_FOR_DAYS: i64 = 56;
/// Height above the ground from which an obstacle is in the database, feet.
const LEAST_HEIGHT_FT: f64 = 200.0;

/// What can be wrong with an obstacle file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ObstacleError {
    /// The file holds no readable obstacle record.
    #[error("none of the {lines} lines of the obstacle file is an obstacle record")]
    NoRecords {
        /// Number of lines in the file.
        lines: usize,
    },
    /// The file ends within a line.
    #[error("the obstacle file is cut short")]
    CutShort,
}

/// The obstacles of a file that are tall enough to be told.
#[derive(Debug, Clone, Default)]
pub struct Obstacles {
    obstacles: Vec<Obstacle>,
    grid: Grid,
    /// The day the file was current, as its first line writes it.
    as_of: String,
    dates: Option<Dates>,
}

impl Obstacles {
    /// Reads a file.
    ///
    /// # Errors
    ///
    /// [`ObstacleError::NoRecords`] if no line parses as an obstacle record.
    pub fn read(text: &[u8]) -> Result<Self, ObstacleError> {
        let lines = || text.split(|byte| *byte == b'\n');
        let mut records = lines().filter_map(record).peekable();
        if records.peek().is_none() {
            return Err(ObstacleError::NoRecords {
                lines: lines().count(),
            });
        }
        let obstacles: Vec<Obstacle> = records
            .filter(|obstacle| obstacle.height_ft >= LEAST_HEIGHT_FT)
            .collect();
        let as_of = as_of(text);
        let dates = Dates::good_for(&as_of, GOOD_FOR_DAYS);
        Ok(Self {
            grid: Grid::new((0_u32..).zip(obstacles.iter().map(|obstacle| obstacle.at))),
            obstacles,
            as_of,
            dates,
        })
    }

    /// Reads a file as [`Self::read`] does, and refuses one that ends within a line.
    ///
    /// # Errors
    ///
    /// [`ObstacleError::NoRecords`] or [`ObstacleError::CutShort`].
    pub fn read_whole(text: &[u8]) -> Result<Self, ObstacleError> {
        let read = Self::read(text)?;
        if text.ends_with(b"\n") {
            Ok(read)
        } else {
            Err(ObstacleError::CutShort)
        }
    }

    /// How many there are.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.obstacles.len()
    }

    /// Whether there are none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.obstacles.is_empty()
    }

    /// The obstacles within `radius_nm` of `near`, nearest first.
    #[must_use]
    pub fn near(&self, near: LatLon, radius_nm: f64) -> Vec<Obstacle> {
        let get = |item: u32| self.obstacles.get(item as usize);
        let mut found: Vec<(f64, u32)> = self
            .grid
            .about(&Bounds::around(near, radius_nm))
            .filter_map(|item| Some((get(item)?.at.distance_nm(near), item)))
            .filter(|(distance, _)| *distance <= radius_nm)
            .collect();
        keep_nearest(&mut found, usize::MAX);
        found
            .iter()
            .filter_map(|(_, item)| get(*item).copied())
            .collect()
    }

    /// The file is issued by date and belongs to no cycle.
    #[must_use]
    pub fn edition(&self) -> Edition<'_> {
        self.dates
            .as_ref()
            .map_or_else(|| dates::undated(COVERAGE), |d| d.edition(COVERAGE))
            .holding(Holds::Obstacles)
    }

    /// The currency date text from the first line of the file, e.g. `11/26/26`.
    #[must_use]
    pub fn as_of(&self) -> &str {
        &self.as_of
    }
}

impl NavDb for Obstacles {
    fn has(&self, database: Database) -> bool {
        database == Database::Obstacle
    }

    fn editions(
        &self,
        each: &mut dyn FnMut(&Edition<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(usize::MAX);
        if count.give(|| each(&self.edition())).is_break() {
            return Ok(count.found());
        }
        Ok(count.found())
    }

    fn obstacles(
        &self,
        near: LatLon,
        radius_nm: f64,
        most: usize,
        each: &mut dyn FnMut(&Obstacle) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(most);
        for obstacle in self.near(near, radius_nm) {
            if count.give(|| each(&obstacle)).is_break() {
                break;
            }
        }
        Ok(count.found())
    }
}

/// The day in the heading of a file, `11/26/26`.
fn as_of(text: &[u8]) -> String {
    let heading = text.split(|byte| *byte == b'\n').next();
    String::from_utf8_lossy(heading.unwrap_or_default())
        .trim()
        .trim_start_matches("CURRENCY DATE =")
        .trim()
        .to_owned()
}

/// The obstacle a line describes; a heading describes none.
fn record(line: &[u8]) -> Option<Obstacle> {
    let height_ft = number(line, 84, 88)?;
    let top_msl_ft = number(line, 90, 94)?;
    let [lighting] = *columns(line, 96, 96)? else {
        return None;
    };
    // A record stays in the file after its obstacle is gone.
    if columns(line, 119, 119) == Some(b"D") || height_ft <= 0.0 {
        return None;
    }
    Some(Obstacle {
        at: LatLon::new(
            angle(line, [36, 37, 39, 40, 42, 46], *b"NS", 90.0)?,
            angle(line, [49, 51, 53, 54, 56, 60], *b"EW", 180.0)?,
        ),
        top_msl_ft,
        height_ft,
        lighted: !matches!(lighting, b'N' | b'U' | b' '),
    })
}

/// Degrees, minutes and seconds between the columns `at`, then a letter for the half of
/// the world: the first of `halves` is positive.
fn angle(line: &[u8], at: [usize; 6], halves: [u8; 2], most: f64) -> Option<f64> {
    let [d0, d1, m0, m1, s0, s1] = at;
    let size =
        number(line, d0, d1)? + number(line, m0, m1)? / 60.0 + number(line, s0, s1)? / 3_600.0;
    let [half] = *columns(line, s1.wrapping_add(1), s1.wrapping_add(1))? else {
        return None;
    };
    let sign = match halves.iter().position(|letter| *letter == half)? {
        0 => 1.0,
        _ => -1.0,
    };
    (size <= most).then_some(sign * size)
}

fn number(line: &[u8], first: usize, last: usize) -> Option<f64> {
    let text = core::str::from_utf8(columns(line, first, last)?).ok()?;
    text.trim()
        .parse()
        .ok()
        .filter(|value: &f64| value.is_finite())
}

/// The columns `first` to `last`, counted from one as the file's description counts them.
fn columns(line: &[u8], first: usize, last: usize) -> Option<&[u8]> {
    line.get(first.checked_sub(1)?..last)
}
