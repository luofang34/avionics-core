// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The flight plan: where it begins and ends, the procedures in it, and its legs in the order
//! they are flown. A [`Navigation`] holds one and says which leg of it is flown.
//!
//! It reads no sensor, file or clock, asks no database, knows no display and has no words for
//! one, and needs neither an operating system nor a memory allocator.
#![no_std]
// As with the lints that `clippy.toml` turns off in tests: a sum that overflows there fails.
#![cfg_attr(test, allow(clippy::arithmetic_side_effects))]

#[cfg(test)]
extern crate std;

mod altitude;
mod catalogue;
mod descent;
mod ends;
mod figures;
mod hold;
mod leg;
mod localizer;
mod navigation;
mod numbers;
mod plan;
mod procedure;
mod refusal;
mod service;
mod source;
mod stored;

pub use altitude::{CrewAltitude, StoredAltitude};
pub use catalogue::{Catalogue, CatalogueRefusal, MemoryShelf, NoSuchPlace, Shelf};
pub use descent::{
    Aircraft, AtEnd, Crossing, Descent, DescentPath, DescentRefusal, DescentRules, NoDescent,
    Profile, Unfit,
};
pub use ends::{EndRunway, PlanEnd};
pub use figures::{Distance, LegFigures};
pub use hold::{ActiveHold, HoldSide, HoldSpec, preview_hold};
pub use leg::{Part, PlanLeg};
pub use localizer::{FinalCourse, LocalizerChange, LocalizerReach};
pub use navigation::{
    ActiveLeg, Direct, FlightPhase, Guidance, Here, Navigation, PhaseReach, PlanChange,
    PlanCommand, PlanOutcome, Progress, Revision, TerminalAirports, TurnAhead, Waits,
};
pub use numbers::{LegId, Numbers, UnitNumber};
pub use plan::{
    ActiveRemoved, DestinationLeg, Inverting, MissedApproach, Plan, PlanAirway, PlanRules,
    ProcedureAirport, TurnedAirway,
};
pub use procedure::{LoadedProcedure, ProcedureName};
pub use refusal::PlanRefusal;
pub use service::{
    ApproachService, FinalFix, LostBehindFix, Reception, SatelliteApproach, ServiceLevel,
    ServiceMessage, ServicePath, ServiceRules,
};
pub use source::{AlongWay, LegSource, OnAirway};
pub use stored::{StoredEnd, StoredLeg, StoredPlace, StoredPlan, StoredPoint, StoredSource};
