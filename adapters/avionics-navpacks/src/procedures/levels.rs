// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The published service level of satellite approaches.
//!
//! A continuation record of the final approach fix has it: up to three levels, each with a letter
//! that says whether the approach is authorized for it. The leg to the missed approach point has
//! the angle of the descent, without which there is no glidepath.

#[cfg(test)]
mod tests;

use alloc::collections::BTreeMap;

use avionics_base::navdata::ApproachGuidance;

use super::legs::{ProcedureName, byte, slope_deg, text};

/// Service levels by approach.
#[derive(Debug, Clone, Default)]
pub(super) struct ServiceLevels {
    told: BTreeMap<ProcedureName, Told>,
}

impl ServiceLevels {
    /// Takes in what a line tells of the level of its approach, if it does.
    pub(super) fn take(&mut self, line: &[u8]) {
        let Some((approach, record)) = record(line) else {
            return;
        };
        let known = self.told.entry(approach).or_default();
        match record {
            Record::Level(level) => known.level = known.level.max(level),
            Record::Angle => known.angle = true,
        }
    }

    /// The best level of an approach that satellites guide.
    pub(super) fn of(&self, approach: ProcedureName) -> Option<ApproachGuidance> {
        self.told.get(&approach).map(|told| told.guidance())
    }
}

/// The levels of minimums an approach can be flown to, the better ones later.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    #[default]
    Lnav,
    Lp,
    LnavVnav,
    Lpv,
}

/// What the records of one approach say together.
#[derive(Debug, Clone, Copy, Default)]
struct Told {
    level: Level,
    /// It has a descent angle to its missed approach point.
    angle: bool,
}

impl Told {
    /// An angle where the level itself has no descent is an advisory glidepath. An LPV
    /// approach has the angle of its path point.
    const fn guidance(self) -> ApproachGuidance {
        match (self.level, self.angle) {
            (Level::Lpv, _) => ApproachGuidance::Lpv,
            (Level::LnavVnav, true) => ApproachGuidance::LnavVnav,
            (Level::Lp, true) => ApproachGuidance::LpPlusV,
            (Level::Lp, false) => ApproachGuidance::Lp,
            (Level::Lnav, true) => ApproachGuidance::LnavPlusV,
            (Level::Lnav | Level::LnavVnav, false) => ApproachGuidance::Lnav,
        }
    }
}

/// What a line tells of its approach.
enum Record {
    Level(Level),
    Angle,
}

/// The approach of a line, and what it tells of it.
fn record(line: &[u8]) -> Option<(ProcedureName, Record)> {
    let is_approach = matches!(byte(line, 4), b'P' | b'H') && byte(line, 12) == b'F';
    let approach = ProcedureName::in_line(line, b'F').filter(|_| is_approach)?;
    let least = match byte(line, 19) {
        b'R' | b'P' => Level::Lnav,
        // Every one of these is flown on a barometric glidepath its authorization approves.
        b'H' => Level::LnavVnav,
        _ => return None,
    };
    let record = if text(line, 38, 40) == "2W" {
        Record::Level(published(line).unwrap_or(least))
    } else if byte(line, 42) == b'M' && has_angle(line) {
        Record::Angle
    } else {
        Record::Level(least)
    };
    Some((approach, record))
}

/// Whether a line has a descent angle, in hundredths of a degree below the horizon. Zero says
/// that there is none.
fn has_angle(line: &[u8]) -> bool {
    let angle = line.get(102..106).and_then(slope_deg);
    angle.is_some_and(|angle| angle < 0.0)
}

/// The best level a level record authorizes.
fn published(line: &[u8]) -> Option<Level> {
    [40, 51, 62]
        .into_iter()
        .filter(|at| byte(line, *at) == b'A')
        .map(|at| match text(line, at + 1, at + 11) {
            "LPV" => Level::Lpv,
            "LNAV/VNAV" => Level::LnavVnav,
            "LP" => Level::Lp,
            _ => Level::Lnav,
        })
        .max()
}
