// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the crew selects for the aircraft to fly by, whatever knob it turns for that. The displays
//! show it, and it is kept by whoever remembers it from step to step.

mod altitude;
mod heading;

pub use altitude::{Clicks, KeptAltitude, SelectedAltitude, Stage};
pub use heading::SelectedHeading;
