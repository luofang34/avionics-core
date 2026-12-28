// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The change of the course needle from the satellite course to the localizer of an approach.
//!
//! It is for approaches with a localizer in front. On one by the back course, by an
//! omnidirectional range or by a beacon the crew changes the source: the navigator's guide,
//! "Points to Remember for Localizer or VOR-based Approaches".

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

/// Where the needle changes by itself. All of it is for the deck to say.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalizerReach {
    /// So far beside the final course at most, nautical miles.
    pub across_nm: f64,
    /// So far before the final fix at least, nautical miles. Nearer to it the crew changes the
    /// source by hand.
    pub nearest_nm: f64,
    /// So far before the final fix at most, nautical miles.
    pub farthest_nm: f64,
}

/// How the flight stands to the final course of an approach with a localizer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FinalCourse {
    /// The active leg leads along the final course to the final fix.
    pub leads_to_fix: bool,
    /// A course reversal is flown or still to come: a hold or a procedure turn on the way in.
    pub reverses: bool,
    /// The receiver whose needle is shown has the localizer of this approach.
    pub is_received: bool,
    /// How far beside the final course the aircraft is, nautical miles, to either side.
    pub across_nm: f64,
    /// How far before the final fix it is along that course, nautical miles. Below zero behind it.
    pub before_fix_nm: f64,
}

impl FinalCourse {
    /// The needle belongs on the localizer here. Never on a course reversal or before one: the
    /// localizer would lead past it down to the runway. Basis: assumed for the reversal. The place
    /// is sourced: the navigator's guide, "ILS Approaches".
    #[must_use]
    pub fn is_within(&self, reach: &LocalizerReach) -> bool {
        self.leads_to_fix
            && !self.reverses
            && self.is_received
            && self.across_nm.abs() <= reach.across_nm
            && (reach.nearest_nm..=reach.farthest_nm).contains(&self.before_fix_nm)
    }
}

/// Whether the needle still changes by itself. It is kept while one approach is flown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LocalizerChange {
    /// It does, once the aircraft comes to the place for it.
    #[default]
    Due,
    /// It has done so.
    Automatic,
    /// The crew chose the source when the needle had changed, or would have. That choice stands
    /// for as long as the approach is flown.
    ByHand,
}

impl LocalizerChange {
    /// Goes on with the flight. `flown` is none while no approach with a localizer is flown, and
    /// the next one begins anew. True when a needle that shows the satellite course is to change to
    /// the localizer now.
    ///
    /// Where the aircraft comes to the final course nearer to the final fix than the reach has it,
    /// the needle stays, there and behind the fix.
    #[must_use]
    pub fn step(
        &mut self,
        flown: Option<&FinalCourse>,
        shows_satellites: bool,
        reach: &LocalizerReach,
    ) -> bool {
        let Some(flown) = flown else {
            *self = Self::Due;
            return false;
        };
        let changes = *self == Self::Due && shows_satellites && flown.is_within(reach);
        if changes {
            *self = Self::Automatic;
        }
        changes
    }

    /// The crew chooses another source. A choice before the place for the change keeps the needle
    /// from nothing: it is made for the way in. Basis: assumed. That the crew can choose at any
    /// time is sourced: the navigator's guide, "ILS Approaches".
    pub fn choose(&mut self, flown: Option<&FinalCourse>, reach: &LocalizerReach) {
        if *self == Self::Automatic || flown.is_some_and(|flown| flown.is_within(reach)) {
            *self = Self::ByHand;
        }
    }
}
