// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A leg of a plan: how it is flown, what is at its fix, and the part it stands in.

use avionics_base::earth::{LatLon, wrap_360};
use avionics_base::legs::{End, Fix, Leg, Path};
use avionics_base::memory::Ident;
use avionics_base::navdata::{
    AltitudeLimit, FixRole, NavPoint, PointKind, ProcedureKind, ProcedureLeg,
};

use super::altitude::CrewAltitude;
use super::hold::HoldSpec;
use super::numbers::LegId;
use super::source::{LegSource, OnAirway};

/// The parts of a plan, in the order they are flown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    /// Where it begins: one leg, or none.
    Origin,
    /// What the crew has entered between the origin and the departure. Most plans have none.
    BeforeDeparture,
    /// The departure.
    Departure,
    /// What the crew has entered between the procedures.
    Enroute,
    /// The arrival.
    Arrival,
    /// Where it ends: one leg, or none. An approach leads there in its place, or follows it: see
    /// [`DestinationLeg`](crate::DestinationLeg). In a plan without ends the airport of the
    /// arrival can stand here: see [`ProcedureAirport::ItsOwn`](crate::ProcedureAirport::ItsOwn).
    Destination,
    /// The approach with its missed approach.
    Approach,
}

impl Part {
    /// All of them, in their order.
    pub const ALL: [Self; 7] = [
        Self::Origin,
        Self::BeforeDeparture,
        Self::Departure,
        Self::Enroute,
        Self::Arrival,
        Self::Destination,
        Self::Approach,
    ];
}

impl From<ProcedureKind> for Part {
    fn from(kind: ProcedureKind) -> Self {
        match kind {
            ProcedureKind::Departure => Self::Departure,
            ProcedureKind::Arrival => Self::Arrival,
            ProcedureKind::Approach => Self::Approach,
        }
    }
}

/// A leg of a plan.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanLeg {
    id: LegId,
    part: Part,
    leg: Leg,
    /// What is known of the point at its fix. Name and place are those of the fix.
    point: Option<NavPoint>,
    source: LegSource,
    altitude: CrewAltitude,
    is_locked: bool,
}

/// The limit that keeps to both of these. Where none can, the higher one counts.
fn both(one: AltitudeLimit, other: AltitudeLimit) -> AltitudeLimit {
    let ends = |limit| match limit {
        AltitudeLimit::At(ft) => (ft, ft),
        AltitudeLimit::AtOrAbove(ft) => (ft, f64::INFINITY),
        AltitudeLimit::AtOrBelow(ft) => (f64::NEG_INFINITY, ft),
        AltitudeLimit::Between(low, high) => (low, high),
    };
    let (of_one, of_other) = (ends(one), ends(other));
    let (low, high) = (of_one.0.max(of_other.0), of_one.1.min(of_other.1));
    if low > high {
        if of_one.0 > of_other.0 { one } else { other }
    } else if low == high {
        AltitudeLimit::At(low)
    } else if high.is_infinite() {
        AltitudeLimit::AtOrAbove(low)
    } else if low.is_infinite() {
        AltitudeLimit::AtOrBelow(high)
    } else {
        AltitudeLimit::Between(low, high)
    }
}

impl PlanLeg {
    /// Fills the places of a plan that have no leg. Nothing shows it.
    pub(crate) const SPARE: Self = {
        let at = LatLon::new(0.0, 0.0);
        let ident = Ident::EMPTY;
        Self {
            id: LegId::SPARE,
            part: Part::Origin,
            leg: Leg::track(Fix { ident, at }),
            point: None,
            source: LegSource::Own,
            altitude: CrewAltitude::Published,
            is_locked: false,
        }
    };

    /// Straight to `point`; the first of a plan begins there.
    pub(crate) fn to(id: LegId, part: Part, point: NavPoint) -> Self {
        let fix = Fix {
            ident: point.ident,
            at: point.at,
        };
        let leg = match part {
            Part::Origin => Leg::start(fix),
            _ => Leg::track(fix),
        };
        Self {
            id,
            part,
            leg,
            point: Some(point),
            source: LegSource::Own,
            altitude: CrewAltitude::Published,
            is_locked: false,
        }
    }

    /// A crew-defined holding pattern at `point`.
    pub(crate) fn crew_hold(id: LegId, part: Part, point: NavPoint, hold: &HoldSpec) -> Self {
        let fix = Fix {
            ident: point.ident,
            at: point.at,
        };
        let leg = Leg::hold(fix, wrap_360(hold.inbound_true_deg), hold.turn, hold.length);
        Self {
            id,
            part,
            leg,
            point: Some(point),
            source: LegSource::CrewHold {
                efc_utc_s: hold.efc_utc_s,
            },
            altitude: CrewAltitude::Published,
            is_locked: false,
        }
    }

    /// Replaces the parameters of a crew hold leg in place.
    pub(crate) fn update_hold(&mut self, hold: &HoldSpec) {
        if let Some(fix) = self.leg.fix().copied() {
            self.leg = Leg::hold(fix, wrap_360(hold.inbound_true_deg), hold.turn, hold.length);
            self.source = LegSource::CrewHold {
                efc_utc_s: hold.efc_utc_s,
            };
        }
    }

    /// The same, which comes from `source`.
    pub(crate) const fn from(mut self, source: LegSource) -> Self {
        self.source = source;
        self
    }

    pub(crate) const fn set_source(&mut self, source: LegSource) {
        self.source = source;
    }

    pub(crate) const fn set_locked(&mut self, is_locked: bool) {
        self.is_locked = is_locked;
    }

    /// It leads to `point` from now on, which lies at `fix`.
    pub(crate) fn set_point(&mut self, fix: Fix, point: NavPoint) {
        self.leg = self.leg.clone().at_fix(fix);
        self.point = Some(point);
    }

    /// The plan is turned round. A point along its way comes as far behind the other as it came
    /// before it.
    pub(crate) fn turn_source(&mut self, keeps_airways: bool) {
        match &mut self.source {
            LegSource::Along(way) => way.nm = -way.nm,
            LegSource::Airway(_) if !keeps_airways => self.source = LegSource::Own,
            LegSource::Airway(_) | LegSource::Own | LegSource::CrewHold { .. } => {}
        }
    }

    /// The airway it leads along.
    pub(crate) const fn on_airway(&self) -> Option<OnAirway> {
        match self.source {
            LegSource::Airway(on) => Some(on),
            LegSource::Own | LegSource::Along(_) | LegSource::CrewHold { .. } => None,
        }
    }

    /// Its point lies along the way of the plan.
    pub(crate) const fn is_along(&self) -> bool {
        matches!(self.source, LegSource::Along(_))
    }

    /// The same, flown over before the turn to the next leg.
    pub(crate) fn flown_over(mut self) -> Self {
        self.leg.overfly = true;
        self
    }

    /// Flown to its point from wherever the aircraft is, or along `course_deg`.
    pub(crate) fn directly(&self, course_deg: Option<f64>) -> Self {
        let leg = self.leg.clone().directly();
        let leg = match course_deg {
            Some(deg) => leg.on_course(deg),
            None => leg,
        };
        Self {
            leg,
            ..self.clone()
        }
    }

    pub(crate) const fn set_altitude(&mut self, altitude: CrewAltitude) {
        self.altitude = altitude;
    }

    /// The hold with the altitude that counts when the aircraft gets to its fix, to which the leg
    /// before `comes`: what the crew says of that one, or else what keeps to both as published.
    pub(crate) fn held_from(&self, comes: &Self) -> Self {
        let mut hold = self.clone();
        match comes.altitude {
            CrewAltitude::Published => {
                let limits = [self, comes].map(|leg| leg.leg.altitude);
                hold.leg.altitude = limits.into_iter().flatten().reduce(both);
            }
            CrewAltitude::Off => {}
            crew => hold.altitude = crew,
        }
        hold
    }

    /// It ends at the fix round which `hold` goes, if that is one.
    pub(crate) fn comes_to_hold(&self, hold: &Self) -> bool {
        hold.is_hold() && self.is_at(hold)
    }

    /// It stands in the enroute part from now on.
    pub(crate) const fn join_enroute(&mut self) {
        self.part = Part::Enroute;
    }

    /// It lies behind the missed approach point of an approach.
    pub(crate) fn is_missed(&self) -> bool {
        self.part == Part::Approach && self.role().is_missed()
    }

    /// It stands behind the arrival from now on.
    pub(crate) const fn join_destination(&mut self) {
        self.part = Part::Destination;
    }

    /// It stands before the departure from now on.
    pub(crate) const fn join_before_departure(&mut self) {
        self.part = Part::BeforeDeparture;
    }

    /// It goes round its fix.
    pub(crate) const fn is_hold(&self) -> bool {
        matches!(self.leg.path(), Path::Hold { .. })
    }

    /// It ends at the point where `other` does, and both go round it or neither.
    pub(crate) fn ends_as(&self, other: &Self) -> bool {
        self.is_at(other) && self.is_hold() == other.is_hold()
    }

    pub(crate) fn is_at(&self, other: &Self) -> bool {
        let ends = self.ends_at().zip(other.ends_at());
        ends.is_some_and(|(a, b)| a.ident == b.ident && a.at == b.at)
    }

    /// It stands in the same part, and is flown alike to the same point at the same altitude.
    pub(crate) fn is_same_way(&self, other: &Self) -> bool {
        // The same feet by another pressure are another altitude.
        let level = |leg: &Self| matches!(leg.altitude, CrewAltitude::Level(_));
        let is_as_high = self.altitude() == other.altitude() && level(self) == level(other);
        self.part == other.part && self.leg == other.leg && is_as_high
    }

    /// The leg of a procedure. The hold that a missed approach ends in gets its role here, so that
    /// a database need not tell it.
    pub(crate) fn published(id: LegId, part: Part, published: &ProcedureLeg) -> Self {
        let ProcedureLeg { leg, point } = published;
        let point = leg.fix().map(|fix| {
            let known = point.clone();
            let known = known.unwrap_or_else(|| NavPoint::new(fix.ident, PointKind::Fix, fix.at));
            NavPoint {
                ident: fix.ident,
                at: fix.at,
                ..known
            }
        });
        let mut leg = leg.clone();
        if leg.role == FixRole::Missed && matches!(leg.path(), Path::Hold { .. }) {
            leg.role = FixRole::MissedHold;
        }
        Self {
            id,
            part,
            leg,
            point,
            source: LegSource::Own,
            altitude: CrewAltitude::Published,
            is_locked: false,
        }
    }

    /// Its number, which it keeps wherever it stands.
    #[must_use]
    pub const fn id(&self) -> LegId {
        self.id
    }

    /// The part of the plan it is in.
    #[must_use]
    pub const fn part(&self) -> Part {
        self.part
    }

    /// Where it comes from.
    #[must_use]
    pub const fn source(&self) -> &LegSource {
        &self.source
    }

    /// Whether this leg is a crew-created holding pattern.
    #[must_use]
    pub const fn is_crew_hold(&self) -> bool {
        matches!(self.source, LegSource::CrewHold { .. })
    }

    /// The expect-further-clearance time of a crew hold, UTC seconds.
    #[must_use]
    pub const fn efc_utc_s(&self) -> Option<f64> {
        match self.source {
            LegSource::CrewHold { efc_utc_s } => efc_utc_s,
            LegSource::Own | LegSource::Airway(_) | LegSource::Along(_) => None,
        }
    }

    /// Its point was not found when it was looked up: see [`Plan::look_up`](crate::Plan::look_up).
    #[must_use]
    pub const fn is_locked(&self) -> bool {
        self.is_locked
    }

    /// The altitude that counts at its end: that of the crew, or the published one. Of a flight
    /// level it is that by the standard pressure, see [`Self::crew_altitude`].
    #[must_use]
    pub const fn altitude(&self) -> Option<AltitudeLimit> {
        match self.altitude {
            CrewAltitude::Published => self.leg.altitude,
            crew => crew.limit(),
        }
    }

    /// What the crew says of the altitude there.
    #[must_use]
    pub const fn crew_altitude(&self) -> CrewAltitude {
        self.altitude
    }

    /// How it is flown, and what ends it. The altitude in it is the published one: see
    /// [`Self::altitude`].
    #[must_use]
    pub const fn leg(&self) -> &Leg {
        &self.leg
    }

    /// The point at its fix. The leg ends there, begins there or goes round it.
    #[must_use]
    pub const fn point(&self) -> Option<&NavPoint> {
        self.point.as_ref()
    }

    /// The point it ends at, where it ends at one.
    #[must_use]
    pub fn ends_at(&self) -> Option<&NavPoint> {
        self.leg.ends_at().and(self.point.as_ref())
    }

    /// The same as it is flown. Where a procedure begins behind another leg there is still a way
    /// to its first fix.
    pub(crate) fn as_flown(&self) -> Self {
        let leg = match self.leg.path() {
            Path::Start => self.leg.clone().straight(),
            _ => self.leg.clone(),
        };
        Self {
            leg,
            ..self.clone()
        }
    }

    /// What its fix is for.
    #[must_use]
    pub const fn role(&self) -> FixRole {
        self.leg.role
    }

    /// The place it ends at as far as that is known before it is flown: that of its fix, or one
    /// at a known course and distance from it.
    #[must_use]
    pub fn known_end(&self) -> Option<LatLon> {
        match (self.leg.path(), self.leg.end(), self.leg.fix()) {
            (Path::Course { deg, .. }, End::Length(nm), Some(fix)) => Some(fix.at.moved(*deg, *nm)),
            _ => self.leg.ends_at().map(|fix| fix.at),
        }
    }
}
