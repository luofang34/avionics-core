// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the flight plan gives.

use avionics_base::legs::Side;
use avionics_base::navdata::ApproachGuidance;

#[cfg(doc)]
use crate::modes::{Lateral, Vertical};

/// The flight plan that leads, whether or not its course is the one that is shown.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plan {
    /// Where to fly now. None while the plan cannot lead the aircraft: then [`Lateral::Gps`] is
    /// lost, active or armed.
    pub steering: Option<Steering>,
    /// Its navigator steers by bank itself, and not by turns of the standard rate.
    pub steers_by_bank: bool,
    /// The active leg is an arc. The number is another one each time that an arc becomes the active
    /// leg, the same arc too, and the same one for as long as it is. So an arc that was activated
    /// anew can be told from one that the crew has left. None on every other leg.
    pub arc: Option<u32>,
    /// What the approach in it gives. None without one, and from where its missed approach begins.
    pub approach: Option<ApproachGuidance>,
    /// The glidepath of that approach. None while the plan gives none where the aircraft is, and
    /// while another source is selected: then [`Vertical::Glidepath`] is lost, but waits for it
    /// where it is armed.
    pub glidepath: Option<Glidepath>,
    /// The approach has a glidepath by its chart and does not get it back: the service is no
    /// longer good enough for it, and the final fix lies behind.
    pub is_glidepath_lost: bool,
    /// The approach has a localizer, and the selected source changes to that by itself on the
    /// way.
    pub is_localizer_ahead: bool,
    /// The selected source has changed to that localizer by itself, and the crew has not chosen
    /// another one since.
    pub has_changed_to_localizer: bool,
    /// The final fix is behind and the end of the approach ahead.
    pub is_past_final_fix: bool,
    /// It does not go on to the next leg by itself.
    pub is_suspended: bool,
    /// The crew holds a course to a point instead of flying on from it.
    pub is_course_held: bool,
}

/// Where a plan leads the aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Steering {
    /// Along a line.
    Line {
        /// Its true course where the aircraft is.
        course_deg: f64,
        /// How far the aircraft is to the right of it. Below zero it is to the left.
        beside_nm: f64,
        /// The radius of its bend where a bank that begins now has come about, to the right above
        /// zero. None where it is straight.
        bend_nm: Option<f64>,
    },
    /// On a heading, where the wind may carry the aircraft.
    Heading {
        /// The true heading.
        heading_deg: f64,
        /// The side to turn to, where one is published.
        side: Option<Side>,
    },
}

/// The glidepath of an approach by satellite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glidepath {
    /// Where it lies, in parts of full scale, up above zero and not cut off.
    pub up: f64,
    /// Its height above the aircraft.
    pub up_ft: f64,
    /// The vertical speed that keeps it at the present ground speed, below zero.
    pub path_fpm: f64,
}
