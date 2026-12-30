// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Navigation data from the packs of a flight bag, as the avionics ask for it.
//!
//! [`Airports`] answers from the airports that the program carries within itself, or from a pack
//! of the same kind that the host has read. It is made once, before the flight, and holds no
//! lock, so both displays can ask it at once.
//!
//! **A deck should prefer a pack that was fetched.** The airports within the program are only as
//! new as the revision of Flightbag that it was built with: see [`Airports::built_in`].
//!
//! **What it has is a choice, not every airport:** in the United States those open to the public
//! and the military ones with a tower, elsewhere the medium and large ones, everywhere only
//! those with a runway of 800 feet or more. So it never says that there is none. An airport it
//! does not have is [`NavDbError::NotCovered`](avionics_base::navdata::NavDbError::NotCovered),
//! and a search says that it did not cover all.
//!
//! **What the pack fills in by itself**, and does not mark:
//! - the elevation of a threshold is that of the airport where none is published;
//! - the width of a runway outside the United States is 30 metres where none is published;
//! - whether a runway is lighted is a guess outside the United States, so no lights are told of
//!   there.
//!
//! [`Waypoints`] answers from another pack, of the navaids and fixes of the United States. The host
//! gives it along with what the list of the edition says of it, [`Listed`]: a file that is not the
//! listed one is refused, because its reader would pass over what is damaged without a word.
//!
//! [`Procedures`] answers from the text file in which the American aviation authority publishes
//! departures, arrivals and approaches.
//!
//! [`Packs`] is the airports with the navaids and fixes and the procedures as one database.
//!
//! The airports are made from data of the American aviation authority and of the project
//! `OurAirports`, all the others from data of the former. None of it is for real navigation.
#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod airports;
mod airspace;
mod archive;
mod dates;
mod grid;
mod mvt;
mod obstacles;
mod packs;
mod procedures;
mod search;
mod sums;
mod terrain;
mod waypoints;

pub use airports::Airports;
pub use airspace::{AirspaceError, Airspaces};
pub use obstacles::{ObstacleError, Obstacles};
pub use packs::Packs;
pub use procedures::{ApproachName, LegProblem, ProcedureError, Procedures, SatelliteChannel};
pub use terrain::{BELOW_ALL_LAND_FT, TerrainHeights, ellipsoidal_to_msl_ft, is_ground};
pub use waypoints::{Listed, Waypoints};
