// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The level of service of an approach by satellite, and what is left of it when the receiver
//! does not reach that level any more.
//!
//! The guides are those of the navigator, "Flying the LPV Approach" and "Flying the LP Approach",
//! and of decks that print the same as a table, "Effects of SBAS Unavailability on Approaches".
//! None of it is for a deck that has a barometric path to go down to instead.

#[cfg(test)]
mod tests;

use avionics_base::navdata::ApproachGuidance;
use serde::{Deserialize, Serialize};

/// What a loss of the published level behind the final fix does to an approach with an approved
/// path down, LPV or LNAV/VNAV.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LostBehindFix {
    /// It ends the approach, and the crew is told.
    EndsApproach,
    /// The approach goes on with lateral guidance alone, and nothing is said of it.
    LateralAlone,
}

/// The rules in which decks differ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServiceRules {
    /// So long before the final fix it is settled at what level the approach is flown, seconds.
    /// What is lost before that can still come back.
    pub settled_s: f64,
    /// What a loss behind the final fix does.
    pub lost_behind_fix: LostBehindFix,
}

/// Where the final fix lies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FinalFix {
    /// Ahead, and so many seconds away. None where that is not known.
    Ahead(Option<f64>),
    /// Behind, with the final course flown down.
    Behind,
}

/// An approach by satellite that is flown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SatelliteApproach {
    /// The level it is published with.
    pub published: ApproachGuidance,
    /// It has minimums for lateral guidance alone.
    pub has_lateral_minimums: bool,
    /// Where its final fix lies.
    pub final_fix: FinalFix,
}

/// What the receiver reaches at a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Reception {
    /// The corrections and the bounds of error that LPV, LP and LNAV/VNAV need.
    pub is_corrected: bool,
    /// The bound of error that lateral guidance alone needs.
    pub is_lateral: bool,
}

/// The level at which the approach is flown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ServiceLevel {
    /// The published one.
    #[default]
    Published,
    /// Lateral guidance alone, down to the minimums for that.
    LateralAlone,
    /// None: the approach is to be broken off.
    Ended,
}

/// What the crew is told, and reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ServiceMessage {
    /// Only the minimums for lateral guidance are left.
    Downgraded,
    /// The approach is over.
    Ended,
}

/// The path down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServicePath {
    /// It guides.
    Guides,
    /// It is lost, and its needle has the flag.
    Flagged,
    /// There is none, and nothing says that there should be.
    None,
}

/// The level of service of the approach that is flown. A new one is made when an approach is
/// activated, and that is also the only way back from a lower level to the published one. Basis:
/// assumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct ApproachService {
    level: ServiceLevel,
    unread: Option<ServiceMessage>,
}

impl ApproachService {
    /// The published level, with nothing lost.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            level: ServiceLevel::Published,
            unread: None,
        }
    }

    /// The level at which the approach is flown.
    #[must_use]
    pub const fn level(self) -> ServiceLevel {
        self.level
    }

    /// The message that the crew has not read yet.
    #[must_use]
    pub const fn unread(self) -> Option<ServiceMessage> {
        self.unread
    }

    /// The crew has read it.
    pub const fn read(&mut self) {
        self.unread = None;
    }

    /// Goes on with what is received. What the crew is to be told of it, once.
    ///
    /// Before the final fix the approach goes down to lateral guidance, or ends where it has no
    /// minimums for that. Behind the fix LP and LP+V end; for the others `rules` say it. Without
    /// even lateral guidance every approach ends.
    pub fn step(
        &mut self,
        approach: &SatelliteApproach,
        received: Reception,
        rules: &ServiceRules,
    ) -> Option<ServiceMessage> {
        let level = self.falls_to(approach, received, rules);
        if level == self.level {
            return None;
        }
        self.level = level;
        self.unread = match level {
            ServiceLevel::Ended => Some(ServiceMessage::Ended),
            ServiceLevel::LateralAlone if approach.final_fix != FinalFix::Behind => {
                Some(ServiceMessage::Downgraded)
            }
            ServiceLevel::LateralAlone | ServiceLevel::Published => None,
        };
        self.unread
    }

    /// The path down of an approach `published` so. An advisory one goes without a word, and that
    /// is no loss of the level.
    #[must_use]
    pub const fn path(self, published: ApproachGuidance, received: Reception) -> ServicePath {
        match self.level {
            _ if !published.has_glidepath() => ServicePath::None,
            ServiceLevel::Published if received.is_corrected => ServicePath::Guides,
            ServiceLevel::Published => ServicePath::None,
            ServiceLevel::LateralAlone | ServiceLevel::Ended => ServicePath::Flagged,
        }
    }

    /// The course needle guides. It has its flag until the crew has read that the approach is over,
    /// or that one whose level is all lateral has gone down.
    #[must_use]
    pub const fn has_course(self, published: ApproachGuidance) -> bool {
        match self.unread {
            None => true,
            Some(ServiceMessage::Ended) => false,
            Some(ServiceMessage::Downgraded) => !is_all_lateral(published),
        }
    }

    /// Full scale is the terminal one: the approach is over, the crew knows, and goes to the
    /// missed approach.
    #[must_use]
    pub const fn has_terminal_scale(self) -> bool {
        matches!(self.level, ServiceLevel::Ended) && self.unread.is_none()
    }

    /// The published level stands, but is not reached now. It is lost if that is still so when the
    /// level is settled.
    #[must_use]
    pub const fn is_in_doubt(self, published: ApproachGuidance, received: Reception) -> bool {
        let is_missed = needs_corrections(published) && !received.is_corrected;
        matches!(self.level, ServiceLevel::Published)
            && is_by_satellite(published)
            && (is_missed || !received.is_lateral)
    }

    fn falls_to(
        self,
        approach: &SatelliteApproach,
        received: Reception,
        rules: &ServiceRules,
    ) -> ServiceLevel {
        let is_behind = approach.final_fix == FinalFix::Behind;
        let is_settled = match approach.final_fix {
            FinalFix::Behind => true,
            FinalFix::Ahead(in_s) => in_s.is_some_and(|in_s| in_s <= rules.settled_s),
        };
        if !is_settled || self.level == ServiceLevel::Ended || !is_by_satellite(approach.published)
        {
            return self.level;
        }
        if !received.is_lateral {
            return ServiceLevel::Ended;
        }
        if !self.is_in_doubt(approach.published, received) {
            return self.level;
        }
        let ends_behind = is_all_lateral(approach.published)
            || rules.lost_behind_fix == LostBehindFix::EndsApproach;
        if !approach.has_lateral_minimums || (is_behind && ends_behind) {
            ServiceLevel::Ended
        } else {
            ServiceLevel::LateralAlone
        }
    }
}

/// Satellites give it the course.
const fn is_by_satellite(published: ApproachGuidance) -> bool {
    use ApproachGuidance::{Lnav, LnavPlusV, LnavVnav, Lp, LpPlusV, Lpv};
    matches!(published, Lnav | LnavPlusV | LnavVnav | Lp | LpPlusV | Lpv)
}

/// Its level is reached with corrections only.
const fn needs_corrections(published: ApproachGuidance) -> bool {
    use ApproachGuidance::{LnavVnav, Lp, LpPlusV, Lpv};
    matches!(published, LnavVnav | Lp | LpPlusV | Lpv)
}

/// Its level is a course as fine as a localizer's, and no approved path down.
const fn is_all_lateral(published: ApproachGuidance) -> bool {
    matches!(published, ApproachGuidance::Lp | ApproachGuidance::LpPlusV)
}
