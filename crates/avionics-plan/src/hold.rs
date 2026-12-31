// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! User-defined holding patterns, active hold state, and pattern previews.

use avionics_base::earth::{LatLon, wrap_360};
use avionics_base::legs::{Begin, Entry, Fix, Leg, Length, Pace, Row, Side};
use avionics_base::memory::Ident;

use crate::numbers::LegId;

/// Longest distance-based holding leg allowed, nautical miles.
const MOST_HOLD_NM: f64 = 5_000.0;
/// Longest time-based holding leg allowed, seconds.
const MOST_HOLD_S: f64 = 3_600.0;

/// The compass quadrant on which a holding pattern lies relative to its fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HoldSide {
    /// North of the fix (outbound course centered on 000°).
    North,
    /// Northeast of the fix (outbound course centered on 045°).
    Northeast,
    /// East of the fix (outbound course centered on 090°).
    East,
    /// Southeast of the fix (outbound course centered on 135°).
    Southeast,
    /// South of the fix (outbound course centered on 180°).
    South,
    /// Southwest of the fix (outbound course centered on 225°).
    Southwest,
    /// West of the fix (outbound course centered on 270°).
    West,
    /// Northwest of the fix (outbound course centered on 315°).
    Northwest,
}

impl HoldSide {
    /// The plain compass name of this holding side.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::North => "North",
            Self::Northeast => "Northeast",
            Self::East => "East",
            Self::Southeast => "Southeast",
            Self::South => "South",
            Self::Southwest => "Southwest",
            Self::West => "West",
            Self::Northwest => "Northwest",
        }
    }
}

/// Parameters defining a holding pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoldSpec {
    /// True inbound course toward the holding fix, degrees.
    pub inbound_true_deg: f64,
    /// Direction of the holding turns.
    pub turn: Side,
    /// Length of the straight inbound leg.
    pub length: Length,
    /// Optional expect-further-clearance time, UTC seconds.
    pub efc_utc_s: Option<f64>,
}

impl HoldSpec {
    /// Builds a hold specification from either an inbound or an outbound true course.
    ///
    /// When `is_outbound` is `true`, the reciprocal course is stored as `inbound_true_deg`.
    #[must_use]
    pub fn from_course(
        course_true_deg: f64,
        is_outbound: bool,
        turn: Side,
        length: Length,
        efc_utc_s: Option<f64>,
    ) -> Self {
        let inbound_true_deg = if is_outbound {
            wrap_360(course_true_deg + 180.0)
        } else {
            wrap_360(course_true_deg)
        };
        Self {
            inbound_true_deg,
            turn,
            length,
            efc_utc_s,
        }
    }

    /// Whether the course, leg length, and optional EFC time are finite and within valid bounds.
    #[must_use]
    pub fn is_sound(&self) -> bool {
        let is_length = match self.length {
            Length::Time(s) => s.is_finite() && s > 0.0 && s <= MOST_HOLD_S,
            Length::Distance(nm) => nm.is_finite() && nm > 0.0 && nm <= MOST_HOLD_NM,
        };
        self.inbound_true_deg.is_finite() && is_length && self.efc_utc_s.is_none_or(f64::is_finite)
    }

    /// The 8-sector compass side from which the hold extends outbound from the fix.
    ///
    /// For example, an inbound course of 270° gives an outbound bearing of 090° (`East`).
    #[must_use]
    pub fn side(inbound_deg: f64, _turn: Side) -> HoldSide {
        let outbound_deg = wrap_360(inbound_deg + 180.0);
        let shifted = wrap_360(outbound_deg + 22.5);
        if shifted < 45.0 {
            HoldSide::North
        } else if shifted < 90.0 {
            HoldSide::Northeast
        } else if shifted < 135.0 {
            HoldSide::East
        } else if shifted < 180.0 {
            HoldSide::Southeast
        } else if shifted < 225.0 {
            HoldSide::South
        } else if shifted < 270.0 {
            HoldSide::Southwest
        } else if shifted < 315.0 {
            HoldSide::West
        } else {
            HoldSide::Northwest
        }
    }

    /// The 8-sector compass name from which the hold extends outbound from the fix.
    #[must_use]
    pub fn side_cardinal(inbound_deg: f64, turn: Side) -> &'static str {
        Self::side(inbound_deg, turn).name()
    }
}

/// Snapshot of the currently active holding pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveHold {
    /// Number of the active holding leg.
    pub leg_id: LegId,
    /// Geographic position of the holding fix.
    pub fix: LatLon,
    /// Identifier of the holding fix.
    pub ident: Ident,
    /// Whether the hold was created by the crew.
    pub is_crew_hold: bool,
    /// True inbound course toward the holding fix, degrees.
    pub inbound_true_deg: f64,
    /// Direction of the holding turns.
    pub turn: Side,
    /// Length of the straight inbound leg.
    pub length: Length,
    /// Optional expect-further-clearance time, UTC seconds.
    pub efc_utc_s: Option<f64>,
    /// Entry procedure selected for the pattern, once drawn.
    pub entry: Option<Entry>,
    /// Whether the aircraft is currently flying the outbound side of the pattern.
    pub is_outbound: bool,
}

impl ActiveHold {
    /// Whether an expect-further-clearance time is set and has been reached at `utc_s`.
    #[must_use]
    pub fn is_efc_expired(&self, utc_s: f64) -> bool {
        utc_s.is_finite()
            && self
                .efc_utc_s
                .is_some_and(|efc| efc.is_finite() && utc_s >= efc)
    }
}

/// Computes a preview racetrack [`Row`] for `hold` at `at` using `pace` and optional `entry`.
///
/// When `entry` is `None`, the preview uses a direct entry aligned with the inbound course.
/// Returns `None` if `at` is not on the Earth, `hold` is not sound, `pace` airspeed is not
/// positive and finite, or the preview geometry cannot be built.
#[must_use]
pub fn preview_hold(at: LatLon, hold: &HoldSpec, pace: &Pace, entry: Option<Entry>) -> Option<Row> {
    if !at.is_on_earth() || !hold.is_sound() || !pace.airspeed_kt.is_finite() {
        return None;
    }
    if pace.airspeed_kt <= 0.0 {
        return None;
    }
    let inbound_deg = wrap_360(hold.inbound_true_deg);
    let fix = Fix {
        ident: Ident::EMPTY,
        at,
    };
    let leg = Leg::hold(fix, inbound_deg, hold.turn, hold.length);
    let begin = Begin::from(at, inbound_deg);
    Row::hold(&leg, &begin, pace, entry).ok().flatten()
}
