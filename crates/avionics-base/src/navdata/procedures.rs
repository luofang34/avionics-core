// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Departures, arrivals and approaches.

#[cfg(test)]
mod tests;

use core::fmt;

use serde::{Deserialize, Serialize};

use super::{Airport, AirportFrequency, FrequencyUse, NavPoint, PointKind};
use crate::earth::LatLon;
use crate::legs::{Fix, Leg};

/// What a terminal procedure is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcedureKind {
    /// A standard instrument departure.
    Departure,
    /// A standard terminal arrival.
    Arrival,
    /// An instrument approach.
    Approach,
}

/// The guidance the final segment of an approach gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApproachGuidance {
    /// Lateral satellite guidance only.
    Lnav,
    /// Lateral satellite guidance with an advisory glidepath.
    LnavPlusV,
    /// Satellite guidance with an approved barometric or augmented glidepath.
    LnavVnav,
    /// Lateral satellite guidance as fine as a localizer's.
    Lp,
    /// The same with an advisory glidepath.
    LpPlusV,
    /// Localizer performance with vertical guidance.
    Lpv,
    /// An instrument landing system.
    Ils,
    /// A localizer without a glideslope.
    Localizer,
    /// A VHF omnidirectional range.
    Vor,
    /// A non-directional beacon.
    Ndb,
    /// No instrument guidance: a visual or unclassified procedure.
    Visual,
}

impl ApproachGuidance {
    /// Satellites give it a glidepath, an approved or an advisory one.
    #[must_use]
    pub const fn has_glidepath(self) -> bool {
        matches!(
            self,
            Self::Lpv | Self::LnavVnav | Self::LnavPlusV | Self::LpPlusV
        )
    }
}

/// A procedure in the database.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProcedureHead<'a> {
    /// The database's own name for it, unique at its airport.
    pub key: &'a str,
    /// What a pilot calls it: `ILS 04R`.
    pub title: &'a str,
    /// What it is.
    pub kind: ProcedureKind,
    /// The runway it serves, if one.
    pub runway: Option<&'a str>,
    /// The guidance of an approach's final segment.
    pub guidance: ApproachGuidance,
    /// Its transitions, by name.
    pub transitions: &'a [&'a str],
}

/// What a receiver builds the last path of an approach from that satellites guide as finely as
/// a localizer: the path point record of the database.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PathPoint {
    /// The threshold the path leads over.
    pub threshold: LatLon,
    /// Its elevation above mean sea level, feet.
    pub elevation_ft: f64,
    /// A place behind it on the line of the final course.
    pub beyond: LatLon,
    /// Height the path crosses the threshold at, feet.
    pub crossing_ft: f64,
    /// Angle of the path, degrees; none where the approach has no vertical guidance.
    pub angle_deg: Option<f64>,
    /// How far beside the threshold the needle is at full scale, feet.
    pub half_width_ft: f64,
}

/// An altitude a procedure or the pilot puts on a waypoint, feet above mean sea level.
///
/// A published flight level comes as its feet: `FL240` is `At(24000.0)`. Such an altitude is by the
/// standard pressure and not by the setting of the crew, and nothing here tells the two apart.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AltitudeLimit {
    /// Cross at the altitude.
    At(f64),
    /// Cross at the altitude or above.
    AtOrAbove(f64),
    /// Cross at the altitude or below.
    AtOrBelow(f64),
    /// Cross between two altitudes, the lower first.
    Between(f64, f64),
}

impl AltitudeLimit {
    /// The one altitude it names; of two the lower.
    #[must_use]
    pub const fn named_ft(self) -> f64 {
        match self {
            Self::At(ft) | Self::AtOrAbove(ft) | Self::AtOrBelow(ft) | Self::Between(ft, _) => ft,
        }
    }
}

/// The part of the `legs` of a procedure that begins at the final approach fix and ends at the
/// missed approach point: nothing, unless it is an approach.
#[must_use]
pub fn final_course(legs: &[ProcedureLeg]) -> &[ProcedureLeg] {
    let is = |role| move |leg: &ProcedureLeg| leg.leg.role == role;
    let first = legs.iter().position(is(FixRole::Final));
    let from = first
        .and_then(|first| legs.get(first..))
        .unwrap_or_default();
    let missed = from.iter().position(|leg| leg.leg.role.is_missed());
    missed.and_then(|end| from.get(..end)).unwrap_or(from)
}

/// How far beside the line of a final course a range can lie that gives it, in parts of its
/// distance: one degree. Its place and its radials are published rounded.
const BESIDE: f64 = 0.0175;
/// Two fixes closer than this give no line to go by, nautical miles.
const SHORTEST_NM: f64 = 1.0;

/// The range that gives the final course of `legs`: one on that course, or else the only one on
/// the way there whose radial it is. One that only the missed approach leads to is left out, even
/// on that line: it can lie ahead by chance.
fn final_range(legs: &[ProcedureLeg]) -> Option<&NavPoint> {
    let course = final_course(legs);
    if let Some(on_course) = course.iter().find_map(range) {
        return Some(on_course);
    }
    let from = course.first()?.leg.fix()?.at;
    let to = course.last()?.leg.fix()?.at;
    if from.distance_nm(to) < SHORTEST_NM {
        return None;
    }
    let course_deg = from.course_deg(to);
    let is_on_line = |found: &&NavPoint| {
        let across_nm = found.at.about(to, course_deg).across_nm.abs();
        across_nm <= BESIDE * found.at.distance_nm(to)
    };
    let before = legs.iter().take_while(|leg| !leg.leg.role.is_missed());
    let mut on_line = before.filter_map(range).filter(is_on_line);
    let found = on_line.next()?;
    on_line.all(|other| other.at == found.at).then_some(found)
}

/// The range at the fix of `leg`.
fn range(leg: &ProcedureLeg) -> Option<&NavPoint> {
    leg.point.as_ref().filter(|at| at.kind == PointKind::Vor)
}

/// The radio aid of an approach. It is written as a pilot knows it, `ILS 09` or `VOR DQO`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Aid<'a> {
    /// A localizer of the airport.
    Localizer(&'a AirportFrequency<'a>),
    /// A station among the points of the approach.
    Station {
        /// The station.
        point: &'a NavPoint,
        /// Its frequency, kilohertz.
        khz: u32,
    },
}

impl Aid<'_> {
    /// Its frequency, kilohertz.
    #[must_use]
    pub const fn khz(&self) -> u32 {
        match self {
            Self::Localizer(aid) => aid.khz,
            Self::Station { khz, .. } => *khz,
        }
    }
}

impl fmt::Display for Aid<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Localizer(aid) => f.write_str(aid.service),
            Self::Station { point, .. } => write!(f, "VOR {}", point.ident),
        }
    }
}

impl ProcedureHead<'_> {
    /// The radio aid whose signal leads along the final course of this approach to `airport`:
    /// the localizer, or the range among the points of its `legs`.
    ///
    /// The legs do not say which range that is. It is told where they are flown over it before
    /// the missed approach, on the final course or on the line of it. None for the others, which
    /// can be many: another range that the legs lead over is never told in its place. None also
    /// for a beacon, which no radio here receives.
    #[must_use]
    pub fn aid<'a>(&self, airport: &Airport<'a>, legs: &'a [ProcedureLeg]) -> Option<Aid<'a>> {
        match self.guidance {
            ApproachGuidance::Ils | ApproachGuidance::Localizer => {
                let aid = airport.approach_localizer(self.title, self.runway?)?;
                Some(Aid::Localizer(aid))
            }
            ApproachGuidance::Vor => {
                let point = final_range(legs)?;
                let khz = point.khz?;
                Some(Aid::Station { point, khz })
            }
            _ => None,
        }
    }
}

impl<'a> Airport<'a> {
    /// The localizer that the approach called `title` to the end `runway` is flown on.
    #[must_use]
    pub fn approach_localizer(
        &self,
        title: &str,
        runway: &str,
    ) -> Option<&'a AirportFrequency<'a>> {
        // A back course uses the localizer for the opposite end.
        let end = if title.starts_with("LOC BC") {
            self.other_end(runway)?
        } else {
            runway
        };
        self.localizer(end)
    }

    /// The localizer that leads to the runway `end`.
    fn localizer(&self, end: &str) -> Option<&'a AirportFrequency<'a>> {
        let aids = self.frequencies.iter();
        let mut aids = aids.filter(|aid| aid.usable == FrequencyUse::Navigate);
        aids.find(|aid| {
            let named = aid.service.rsplit_once(' ');
            named.is_some_and(|(_, of)| of == end)
        })
    }

    /// The end of the same runway opposite to `end`.
    fn other_end(&self, end: &str) -> Option<&'a str> {
        self.runways.iter().find_map(|runway| match &runway.ends {
            [one, other] if one.ident == end => Some(other.ident),
            [other, one] if one.ident == end => Some(other.ident),
            _ => None,
        })
    }
}

/// What a fix of a procedure is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FixRole {
    /// No particular role.
    #[default]
    Enroute,
    /// Initial approach fix.
    Initial,
    /// Final approach fix.
    Final,
    /// Missed approach point.
    MissedApproachPoint,
    /// Part of the missed approach.
    Missed,
    /// The hold that a missed approach ends in.
    MissedHold,
}

impl FixRole {
    /// It lies behind the missed approach point.
    #[must_use]
    pub const fn is_missed(self) -> bool {
        matches!(self, Self::Missed | Self::MissedHold)
    }
}

/// A leg of a procedure.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcedureLeg {
    /// How it is flown, and what ends it.
    pub leg: Leg,
    /// What the database has of the point at its fix.
    pub point: Option<NavPoint>,
}

impl ProcedureLeg {
    /// Straight to `point` from the one before.
    #[must_use]
    pub fn to(point: NavPoint, role: FixRole) -> Self {
        let mut leg = Leg::track(Fix {
            ident: point.ident,
            at: point.at,
        });
        leg.role = role;
        Self {
            leg,
            point: Some(point),
        }
    }
}
