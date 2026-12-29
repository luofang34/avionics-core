// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The path points of approaches that satellites guide as finely as a localizer.
//!
//! The record of one has two lines: where the path leads and how steeply, then the height of
//! the threshold above mean sea level, and the channel by which a crew finds the approach.

#[cfg(test)]
mod tests;

use alloc::borrow::ToOwned;
use alloc::collections::BTreeMap;
use alloc::string::String;

use avionics_base::earth::{FEET_PER_METRE, LatLon};
use avionics_base::navdata::PathPoint;

use super::columns::{between, five_figures, height};
use super::places::position;
use super::{Damaged, ProcedureName, SatelliteChannel, byte, figures};

/// The path points of a file, by their approaches.
#[derive(Debug, Clone, Default)]
pub(super) struct PathPoints {
    paths: BTreeMap<ProcedureName, Result<Path, Damaged>>,
    elevations_ft: BTreeMap<ProcedureName, Result<f64, Damaged>>,
    /// What the first line calls the path, and the channel in the second.
    idents: BTreeMap<ProcedureName, String>,
    channels: BTreeMap<ProcedureName, u32>,
}

/// What the first line has.
#[derive(Debug, Clone, Copy)]
struct Path {
    threshold: LatLon,
    beyond: LatLon,
    crossing_ft: f64,
    angle_deg: Option<f64>,
    half_width_ft: f64,
}

impl PathPoints {
    /// Takes in a line, if it is one of a path point.
    pub(super) fn take(&mut self, line: &[u8]) {
        let is_path_point = byte(line, 0) == b'S'
            && matches!(byte(line, 4), b'P' | b'H')
            && byte(line, 5) == b' '
            && byte(line, 12) == b'P';
        let Some(approach) = ProcedureName::in_line(line, b'F').filter(|_| is_path_point) else {
            return;
        };
        if byte(line, 26) == b'2' {
            let elevation = between(line, 40, 46);
            let above = elevation.strip_prefix(b"+");
            let decimetres = above.map_or_else(|| height(elevation), figures);
            let elevation_ft = decimetres.map(|size| size / 10.0 * FEET_PER_METRE);
            self.elevations_ft
                .insert(approach, elevation_ft.ok_or(Damaged));
            self.channels
                .extend(channel(line).map(|channel| (approach, channel)));
        } else {
            self.paths.insert(approach, path(line).ok_or(Damaged));
            self.idents
                .extend(ident(line).map(|ident| (approach, ident)));
        }
    }

    /// The channel of `approach`, where both of its lines tell of it.
    pub(super) fn channel(&self, approach: ProcedureName) -> Option<SatelliteChannel> {
        Some(SatelliteChannel {
            number: *self.channels.get(&approach)?,
            ident: self.idents.get(&approach)?.clone(),
        })
    }

    /// That of `approach`. It has two lines, and one that stands alone has lost the other.
    pub(super) fn of(&self, approach: ProcedureName) -> Result<Option<PathPoint>, Damaged> {
        let elevation_ft = self.elevations_ft.get(&approach);
        let (path, elevation_ft) = match (self.paths.get(&approach), elevation_ft) {
            (Some(path), Some(elevation_ft)) => (path, elevation_ft),
            (None, None) => return Ok(None),
            _ => return Err(Damaged),
        };
        let (path, elevation_ft) = ((*path)?, (*elevation_ft)?);
        Ok(Some(PathPoint {
            threshold: path.threshold,
            elevation_ft,
            beyond: path.beyond,
            crossing_ft: path.crossing_ft,
            angle_deg: path.angle_deg,
            half_width_ft: path.half_width_ft,
        }))
    }
}

/// Its channel has five figures; a file has nought where there is none.
fn channel(line: &[u8]) -> Option<u32> {
    let channel = five_figures(between(line, 56, 61))?;
    (channel > 0).then_some(channel)
}

fn ident(line: &[u8]) -> Option<String> {
    let ident = core::str::from_utf8(line.get(32..36)?).ok()?.trim();
    (!ident.is_empty()).then(|| ident.to_owned())
}

fn path(line: &[u8]) -> Option<Path> {
    let number = |first, end| figures(between(line, first, end));
    let crossing = number(102, 108)? / 10.0;
    let angle_deg = number(66, 70)? / 100.0;
    Some(Path {
        threshold: position(line.get(37..60)?, 11)?,
        beyond: position(line.get(70..93)?, 11)?,
        crossing_ft: match byte(line, 108) {
            b'F' => crossing,
            b'M' => crossing * FEET_PER_METRE,
            _ => return None,
        },
        angle_deg: (angle_deg > 0.0).then_some(angle_deg),
        half_width_ft: number(93, 98)? / 100.0 * FEET_PER_METRE,
    })
}
