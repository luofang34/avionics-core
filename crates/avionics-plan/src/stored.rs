// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Plans as they are kept: without the legs of their procedures, which the database has.

use avionics_base::earth::LatLon;
use avionics_base::memory::{Full, Ident, List};
use avionics_base::navdata::{NavPoint, PlaceName, PointKind, ProcedureKind, Region};
use serde::de::Error as _;
use serde::ser::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::altitude::StoredAltitude;
use super::ends::EndRunway;
use super::procedure::LoadedProcedure;

/// A point of a plan that is kept. What else is known of it the database has.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StoredPoint {
    /// The identifier.
    pub ident: Ident,
    /// The region, by which it is told from others of that name.
    pub region: Region,
    /// What it is.
    pub kind: PointKind,
    /// Where it was.
    pub at: LatLon,
    /// It was not found when it was looked up.
    pub is_locked: bool,
}

/// Where the point of a kept plan came from.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum StoredSource {
    /// It stands for itself.
    Own,
    /// It lies on an airway.
    Airway {
        /// Its name.
        route: Ident,
        /// It is of the same one as the last point on an airway before it.
        goes_on: bool,
    },
    /// It lies along the way of the plan, so far behind the point whose identifier it has,
    /// nautical miles.
    Along {
        /// Below zero: before that.
        nm: f64,
    },
}

/// Half way round the Earth, nautical miles. No leg is longer, and a point along the way lies on one
/// of the two at the point it was measured from.
const FARTHEST_NM: f64 = 10_808.0;

impl StoredSource {
    /// Such a point can have been put into a plan.
    pub(crate) fn is_sound(&self) -> bool {
        match self {
            Self::Own | Self::Airway { .. } => true,
            Self::Along { nm } => nm.abs() <= FARTHEST_NM,
        }
    }
}

/// Where a point of a kept plan stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StoredPlace {
    /// Before the departure.
    BeforeDeparture,
    /// Between the procedures.
    Enroute,
    /// Behind the arrival, in a plan without ends.
    BehindArrival,
}

/// A point between the ends of a kept plan.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StoredLeg {
    /// The point.
    pub point: StoredPoint,
    /// Where it stands.
    pub place: StoredPlace,
    /// Where it came from.
    pub source: StoredSource,
    /// The altitude of the crew there.
    pub altitude: StoredAltitude,
}

/// An end of a kept plan.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StoredEnd {
    /// The airport.
    pub airport: StoredPoint,
    /// The runway, where one was chosen.
    pub runway: Option<EndRunway>,
    /// The altitude of the crew at the destination. That of an origin is not looked at.
    pub altitude: StoredAltitude,
}

/// A plan as it is kept, of up to `LEGS` points between its ends. It takes far less room than a
/// [`Plan`](crate::Plan) and is made of plain values, so that a deck can write it to a file or keep
/// it in memory that needs no power. A field of the plan itself that the file does not name is as
/// in an empty one. That helps only where fields have names: a form without them needs a version in
/// front, for a field that comes later makes such a file unreadable.
///
/// Not in it: the legs of procedures, what the crew changed in them, and a missed approach that
/// stayed before another approach.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredPlan<const LEGS: usize> {
    /// What the crew calls it.
    #[serde(default)]
    pub name: PlaceName,
    /// Where it begins.
    #[serde(default)]
    pub origin: Option<StoredEnd>,
    /// Where it ends.
    #[serde(default)]
    pub destination: Option<StoredEnd>,
    /// Its points, in the order they are flown.
    #[serde(default)]
    pub legs: List<StoredLeg, LEGS>,
    #[serde(
        default,
        serialize_with = "write_procedures",
        deserialize_with = "read_procedures"
    )]
    procedures: Procedures,
}

/// The departure, the arrival and the approach.
type Procedures = [Option<LoadedProcedure>; 3];

/// As a list of those that there are. Not every form can write one whose length is not known before.
fn write_procedures<S: Serializer>(all: &Procedures, to: S) -> Result<S::Ok, S::Error> {
    let mut there = List::<LoadedProcedure, 3>::new();
    for procedure in all.iter().flatten() {
        there.push(*procedure).map_err(S::Error::custom)?;
    }
    there.serialize(to)
}

/// Each is put where its kind belongs, in whatever order they are listed.
fn read_procedures<'de, D: Deserializer<'de>>(from: D) -> Result<Procedures, D::Error> {
    let mut all = [None; 3];
    for procedure in List::<LoadedProcedure, 3>::deserialize(from)?.items() {
        if place_of(&mut all, procedure.kind)
            .replace(*procedure)
            .is_some()
        {
            return Err(D::Error::custom("two procedures of one kind"));
        }
    }
    Ok(all)
}

const fn place_of(all: &mut Procedures, kind: ProcedureKind) -> &mut Option<LoadedProcedure> {
    let [departure, arrival, approach] = all;
    match kind {
        ProcedureKind::Departure => departure,
        ProcedureKind::Arrival => arrival,
        ProcedureKind::Approach => approach,
    }
}

impl<const LEGS: usize> StoredPlan<LEGS> {
    /// One with nothing in it, and room for all its points from the start.
    #[must_use]
    pub const fn new() -> Self {
        const SPARE: StoredLeg = StoredLeg {
            point: StoredPoint {
                ident: Ident::EMPTY,
                region: Region::EMPTY,
                kind: PointKind::Fix,
                at: LatLon::new(0.0, 0.0),
                is_locked: false,
            },
            place: StoredPlace::Enroute,
            source: StoredSource::Own,
            altitude: StoredAltitude::NONE,
        };
        Self {
            name: PlaceName::EMPTY,
            origin: None,
            destination: None,
            legs: List::with_places([SPARE; LEGS]),
            procedures: [None; 3],
        }
    }

    /// Takes everything out but its name.
    pub const fn clear(&mut self) {
        self.origin = None;
        self.destination = None;
        self.legs.clear();
        self.procedures = [None; 3];
    }

    /// Whether there is nothing in it, whatever its name.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let has_end = self.origin.is_some() || self.destination.is_some();
        self.legs.is_empty() && !has_end && self.procedures.iter().all(Option::is_none)
    }

    /// The procedure of `kind`. Whether the crew had changed it is told by it, and the changes
    /// are gone.
    #[must_use]
    pub const fn procedure(&self, kind: ProcedureKind) -> Option<&LoadedProcedure> {
        let [departure, arrival, approach] = &self.procedures;
        match kind {
            ProcedureKind::Departure => departure.as_ref(),
            ProcedureKind::Arrival => arrival.as_ref(),
            ProcedureKind::Approach => approach.as_ref(),
        }
    }

    /// Puts `procedure` where its kind belongs, for a plan that is read from a file.
    pub const fn set_procedure(&mut self, procedure: LoadedProcedure) {
        *place_of(&mut self.procedures, procedure.kind) = Some(procedure);
    }

    /// Adds a point at the end, for a plan that is read from a file.
    ///
    /// # Errors
    ///
    /// There is no room for it. What was added before stays, so that a plan that is too long is
    /// cut there.
    pub fn push(&mut self, leg: StoredLeg) -> Result<(), Full> {
        self.legs.push(leg)
    }
}

impl<const LEGS: usize> Clone for StoredPlan<LEGS> {
    fn clone(&self) -> Self {
        Self {
            legs: self.legs.clone(),
            ..*self
        }
    }

    /// Writes where this one lies, without a second one on the stack.
    fn clone_from(&mut self, other: &Self) {
        self.name = other.name;
        self.origin = other.origin;
        self.destination = other.destination;
        self.procedures = other.procedures;
        self.legs.clone_from(&other.legs);
    }
}

impl<const LEGS: usize> Default for StoredPlan<LEGS> {
    fn default() -> Self {
        Self::new()
    }
}

impl StoredPoint {
    /// What is kept of `point`.
    #[must_use]
    pub const fn of(point: &NavPoint) -> Self {
        Self {
            ident: point.ident,
            region: point.region,
            kind: point.kind,
            at: point.at,
            is_locked: false,
        }
    }

    /// The point again, as far as it is known without the database.
    #[must_use]
    pub const fn point(&self) -> NavPoint {
        let mut point = NavPoint::new(self.ident, self.kind, self.at);
        point.region = self.region;
        point
    }
}
