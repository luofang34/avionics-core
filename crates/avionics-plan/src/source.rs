// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Where the legs of a plan come from.

use avionics_base::memory::Ident;

use super::numbers::LegId;

/// Where a leg of a plan comes from, apart from what its [`Part`](crate::Part) tells.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LegSource {
    /// It stands for itself: an end of the plan, a leg of a procedure, or a point of the crew.
    #[default]
    Own,
    /// It leads along an airway: see [`Plan::airway`](crate::Plan::airway).
    Airway(OnAirway),
    /// Its point lies on the way of the plan, at a distance from another one: see
    /// [`Plan::insert_along`](crate::Plan::insert_along).
    Along(AlongWay),
    /// A crew-created holding pattern attached to a fix: see [`HoldSpec`](crate::HoldSpec).
    CrewHold {
        /// Optional expect-further-clearance time, UTC seconds.
        efc_utc_s: Option<f64>,
    },
}

/// The airway that a leg leads along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnAirway {
    /// Its name, `V16`.
    pub route: Ident,
    /// The number that its first leg had when it was loaded. The same airway loaded twice in a
    /// row is still two.
    pub(crate) loaded: LegId,
}

/// Where a point lies on the way of a plan. It was worked out once and stays where it is, whatever
/// becomes of the point it was measured from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlongWay {
    /// The identifier of the point it was measured from. Its own is the same.
    pub of: Ident,
    /// How far behind that point it comes, nautical miles. Below zero: before it.
    pub nm: f64,
}
