// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How fast a line is flown and how its turns are planned.

use libm::{asin, atan, cos, sin, sqrt, tan};
use serde::{Deserialize, Serialize};

use crate::earth::wrap_360;

/// The square of the speed, knots, at which a bank of 45 degrees turns on a radius of one
/// nautical mile.
const KT2_PER_NM: f64 = 68_624.4;
/// The fastest turn an aircraft is asked for, degrees in a second.
const MOST_RATE_DEG_S: f64 = 3.0;
/// Turns are planned for at least this bank, degrees: without any they would have no end.
const LEAST_BANK_DEG: f64 = 3.0;
/// The bank of a turn is counted for this much more speed than there is, and the turn is planned
/// again once the speed has changed by as much, knots.
///
/// Whoever flies the line banks as far as it takes at the speed there is. Without the room a turn
/// that is not planned again yet would ask for more bank than planned, and with less of it the
/// line would move in every gust.
pub(super) const ROOM_KT: f64 = 5.0;

/// The bank of a turn with `radius_nm` at `kt` over the ground, degrees.
#[must_use]
pub fn turn_bank_deg(kt: f64, radius_nm: f64) -> f64 {
    atan(kt * kt / (KT2_PER_NM * radius_nm)).to_degrees()
}

/// The wind.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Wind {
    /// The true direction it comes from, degrees.
    pub from_deg: f64,
    /// Knots.
    pub kt: f64,
}

/// How a navigator plans turns.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Turning {
    /// The bank it counts on, degrees.
    pub bank_deg: f64,
    /// The bank it counts on where a turn of the other has no room, degrees.
    pub steep_deg: f64,
    /// What every planned bank stays below [`Pace::limit_deg`], degrees: the aircraft needs
    /// it to keep to the line.
    pub margin_deg: f64,
    /// It cuts no corner that turns farther than this, degrees.
    pub most_deg: f64,
    /// It begins no turn earlier than this before a fix, nautical miles.
    pub most_nm: f64,
    /// The angle at which it meets a line it is not on, degrees.
    pub join_deg: f64,
}

/// How an aircraft moves while it flies a line.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pace {
    /// True airspeed, knots.
    pub airspeed_kt: f64,
    /// The wind there.
    pub wind: Wind,
    /// What it climbs over a nautical mile, feet: how far a leg is drawn that ends at an
    /// altitude.
    pub climb_ft_nm: f64,
    /// The bank it may be flown at here, by its autopilot or its director, degrees.
    pub limit_deg: f64,
    /// How its turns are planned.
    pub turning: Turning,
}

impl Pace {
    /// Radius of its turns at the speed there is, nautical miles.
    ///
    /// Counted with the wind behind, where a turn is widest over the ground, so that no part
    /// of a turn asks for more bank than planned.
    #[must_use]
    pub fn radius_nm(&self) -> f64 {
        self.wide_nm(0.0)
    }

    /// Radius that the turns of a line are planned with where there is room for it, nautical
    /// miles: that of [`Self::radius_nm`], or the wider one that keeps to the planned bank when
    /// the aircraft gets a little faster before the line is drawn again.
    #[must_use]
    pub fn planned_nm(&self) -> f64 {
        self.wide_nm(ROOM_KT)
    }

    /// Radius of a turn where one of [`Self::radius_nm`] has no room, nautical miles.
    #[must_use]
    pub fn tight_nm(&self) -> f64 {
        self.steep_nm(0.0)
    }

    /// The radii that a line is drawn with for an aircraft that is `more_kt` faster, nautical
    /// miles: the usual one, and the one for a turn where that has no room.
    pub(super) fn radii_nm(&self, more_kt: f64) -> [f64; 2] {
        [self.wide_nm(more_kt), self.steep_nm(more_kt)]
    }

    /// How long before a fix the turn there begins at most, nautical miles.
    pub(super) fn longest_lead_nm(&self) -> f64 {
        let half_deg = (self.turning.most_deg / 2.0).clamp(0.0, 89.0);
        (self.radius_nm() * tan(half_deg.to_radians())).min(self.turning.most_nm)
    }

    /// Radius at the planned bank while the aircraft is `more_kt` faster, but no smaller than the
    /// fastest turn allows at the speed there is.
    fn wide_nm(&self, more_kt: f64) -> f64 {
        let kt = self.airspeed_kt + self.wind.kt;
        let by_rate = kt / 3_600.0 / MOST_RATE_DEG_S.to_radians();
        self.banked_nm(self.turning.bank_deg, more_kt).max(by_rate)
    }

    /// The same at the steeper bank.
    fn steep_nm(&self, more_kt: f64) -> f64 {
        let steep_nm = self.banked_nm(self.turning.steep_deg, more_kt);
        steep_nm.min(self.wide_nm(more_kt))
    }

    /// Radius at `bank_deg`, or at what the limit leaves of it, while the aircraft is `more_kt`
    /// faster.
    fn banked_nm(&self, bank_deg: f64, more_kt: f64) -> f64 {
        let left_deg = (self.limit_deg - self.turning.margin_deg).max(LEAST_BANK_DEG);
        let bank_deg = bank_deg.min(left_deg);
        let kt = self.airspeed_kt + self.wind.kt + more_kt;
        kt * kt / (KT2_PER_NM * tan(bank_deg.to_radians()))
    }

    /// Speed over the ground on the true track `track_deg`, knots.
    #[must_use]
    pub fn ground_kt(&self, track_deg: f64) -> f64 {
        let off = (self.wind.from_deg - track_deg).to_radians();
        let across = self.wind.kt * sin(off);
        let along = self.airspeed_kt * self.airspeed_kt - across * across;
        (sqrt(along.max(0.0)) - self.wind.kt * cos(off)).max(0.0)
    }

    /// True heading that holds the true track `track_deg`, degrees.
    #[must_use]
    pub fn heading_deg(&self, track_deg: f64) -> f64 {
        let off = (self.wind.from_deg - track_deg).to_radians();
        let across = self.wind.kt * sin(off) / self.airspeed_kt.max(1.0);
        wrap_360(track_deg + asin(across.clamp(-1.0, 1.0)).to_degrees())
    }

    /// True track over the ground on the true heading `heading_deg`, degrees.
    #[must_use]
    pub fn track_deg(&self, heading_deg: f64) -> f64 {
        let off = (self.wind.from_deg - heading_deg).to_radians();
        let ahead = self.airspeed_kt - self.wind.kt * cos(off);
        let aside = -self.wind.kt * sin(off);
        wrap_360(heading_deg + libm::atan2(aside, ahead).to_degrees())
    }
}
