// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The numbers of the modes that are the same in every aircraft. What differs stands in the
//! [`Installation`](crate::installation::Installation).

/// How far the heading may differ from the front course of a localizer for that to be captured.
/// With a greater difference it is the other way along the localizer that is met. Where that has a
/// [key of its own](crate::installation::Fitted::back_course_key), nothing is captured then.
pub const FRONT_COURSE_WITHIN_DEG: f64 = 105.0;

/// How far the selected altitude has to lie below the aircraft for a descent of the plan to be
/// captured.
pub const DESCENT_ROOM_FT: f64 = 75.0;

/// How near an altitude that is being captured has to be for [`Vertical::Altitude`] to hold it.
///
/// [`Vertical::Altitude`]: super::Vertical::Altitude
pub const HOLDS_WITHIN_FT: f64 = 50.0;

/// The altitude that [`Key::Altitude`](crate::keys::Key::Altitude) keeps is the present one to the
/// nearest whole number of these.
pub const KEPT_ALTITUDE_STEP_FT: f64 = 10.0;
