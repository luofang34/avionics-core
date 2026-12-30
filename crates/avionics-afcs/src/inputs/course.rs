// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The course that the crew is shown.

#[cfg(doc)]
use crate::modes::{Lateral, Vertical};

/// What gives a course.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Guide {
    /// The flight plan, by satellite.
    Gps,
    /// An omnidirectional range.
    Vor,
    /// A localizer.
    Localizer,
}

/// Why the course of a receiver may not be flown, though it is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReceiverBar {
    /// The place of the aircraft is not known.
    NoPosition,
    /// There is no navigation database.
    NoDatabase,
}

/// The course of the selected source.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Course {
    /// What gives it. For a receiver it is what that is tuned to, heard or not.
    pub guide: Guide,
    /// The course, magnetic. That of a localizer is its front course, whichever way it is flown.
    pub course_deg: f64,
    /// Where the course lies, in parts of full scale, two dots, to the right above zero and not
    /// cut off. Right is as seen along [`course_deg`](Self::course_deg), whichever way the aircraft
    /// flies: on the back course of a localizer it is the left hand of the pilot.
    ///
    /// None while nothing is received and while the plan has no line here. Without it a mode that
    /// follows a receiver is lost. [`Lateral::Vor`] and [`Lateral::VorApproach`] are armed again and
    /// wait for their station. A localizer that is only armed is lost too, unless it still
    /// [lies ahead](super::Plan::is_localizer_ahead).
    pub needle: Option<f64>,
    /// How far the aircraft is to the right of the course, as seen along
    /// [`course_deg`](Self::course_deg) as well. Below zero it is to the left. So its sign is never
    /// that of the [needle](Self::needle).
    pub beside_nm: Option<f64>,
    /// The distance to the station of a receiver, where it is known. Nothing is lost without it.
    pub station_nm: Option<f64>,
    /// The plan has no line here but a heading, so there is nothing to wait for.
    pub is_heading: bool,
    /// What this deck does not fly a receiver without. A deck that has no such rule gives none.
    /// While it holds the same is lost as without a [needle](Self::needle).
    pub barred: Option<ReceiverBar>,
    /// The glide slope that belongs to a localizer. None while it is not received: then
    /// [`Vertical::Glideslope`] is lost, but waits for it where it is armed.
    pub glide_slope: Option<GlideSlope>,
}

/// A glide slope that is received.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlideSlope {
    /// Where it lies, in parts of full scale, up above zero and not cut off.
    pub up: f64,
    /// The distance to where it meets the runway, where that is known.
    pub runway_nm: Option<f64>,
    /// Its angle below the horizon, where the approach in the plan has one.
    pub angle_deg: Option<f64>,
}
