// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Why there is no picture of a frame with open maps.

use sim_glass::GlassError;
use sim_glass_view::GlassViewError;

/// Why there is no picture of a frame with open maps.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum OpenMapError {
    /// The frame has a map that is not of open data: a published chart. No part of the frame is
    /// drawn then.
    #[error("no picture is made of a frame with map {id:?} in it, which is not of open data")]
    NotOpen {
        /// The name of the first such map.
        id: String,
    },
    /// The credit of the maps could not be lettered.
    #[error("the credit of the maps cannot be lettered")]
    Credit(#[source] GlassError),
    /// The frame could not be drawn.
    #[error("a frame with open maps could not be drawn")]
    View(#[from] GlassViewError),
}
