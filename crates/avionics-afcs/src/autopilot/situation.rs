// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the director and the autopilot read, in plain values: whoever has them at hand can be
//! flown by them.

use super::limits::{AutopilotLimits, SpeedUnit};
use avionics_base::legs::Side;
use avionics_base::navdata::ApproachGuidance;

use super::laws::{AirState, State};
use super::refusal::Refusal;

/// Everything the director reads.
#[derive(Debug, Clone, Copy)]
pub struct Situation<'a> {
    /// None without an attitude.
    pub attitude: Option<Attitude>,
    /// None without air data.
    pub air: Option<Air>,
    /// Altitude by the setting of the altimeter, feet.
    pub altitude_ft: Option<f64>,
    /// True airspeed, knots.
    pub tas_kt: Option<f64>,
    /// How fast the airspeed changes, knots a second.
    pub accel_kt_s: f64,
    /// Magnetic track, degrees.
    pub track_deg: Option<f64>,
    /// Ground speed, knots. None while the aircraft does not know where it is.
    pub ground_speed_kt: Option<f64>,
    /// Height over the ground, feet.
    pub above_ground_ft: Option<f64>,
    /// Magnetic variation, degrees, east positive.
    pub variation_deg: f64,
    /// Seconds since power was applied.
    pub uptime_s: f64,
    /// The wheels are on the ground.
    pub on_ground: bool,
    /// The aircraft stands there, or taxies.
    pub stands: bool,
    /// The servos and the buttons.
    pub servos: Servos,
    /// The course that the needle shows.
    pub course: Course,
    /// The plan that leads.
    pub plan: Plan,
    /// None while no descent is planned.
    pub descent: Option<Descent>,
    /// The selected altitude, feet. None while nothing is selected: then there is none to level
    /// off at.
    pub selected_ft: Option<f64>,
    /// What the autopilot may do in this aircraft.
    pub limits: &'a AutopilotLimits,
    /// A speed to hold is a whole number of this.
    pub speed_unit: SpeedUnit,
}

/// How the aircraft lies.
#[derive(Debug, Clone, Copy)]
pub struct Attitude {
    /// Pitch, degrees, up positive.
    pub pitch_deg: f64,
    /// Bank, degrees, right positive.
    pub roll_deg: f64,
    /// Magnetic heading, degrees.
    pub heading_deg: Option<f64>,
}

/// What the air data computer measures.
#[derive(Debug, Clone, Copy)]
pub struct Air {
    /// Indicated airspeed, knots.
    pub ias_kt: f64,
    /// Vertical speed, feet per minute.
    pub vs_fpm: f64,
}

/// The servos, and the buttons on the yoke that they obey.
#[derive(Debug, Clone, Copy)]
pub struct Servos {
    /// They have power and work.
    pub available: bool,
    /// Their breaker is out, and that of the keys with it.
    pub unpowered: bool,
    /// That of the pitch trim does not work.
    pub trim_failed: bool,
    /// The disconnect button is held.
    pub disconnect_held: bool,
    /// The switch of the electric trim is moved.
    pub trim_switch: bool,
}

/// What gives a course.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guide {
    /// The plan, by satellite.
    Gps,
    /// An omnidirectional range.
    Vor,
    /// A localizer.
    Localizer,
}

/// Why the course of a receiver may not be flown, though it is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiverBar {
    /// The aircraft does not know where it is.
    NoPosition,
    /// There is no navigation database.
    NoDatabase,
}

/// The course that the needle shows.
#[derive(Debug, Clone, Copy)]
pub struct Course {
    /// What gives it. For a receiver it is what that is tuned to, heard or not.
    pub guide: Guide,
    /// Magnetic, degrees. That of a localizer is its front course.
    pub deg: f64,
    /// Where the course lies as a fraction of full scale, right positive and not limited. None
    /// without a signal, and where the plan has no line.
    pub needle: Option<f64>,
    /// How far the aircraft is beside it, nautical miles, right positive.
    pub beside_nm: Option<f64>,
    /// Distance to the station of a receiver, nautical miles, where it is known.
    pub station_nm: Option<f64>,
    /// The plan has no line here but a heading.
    pub is_heading: bool,
    /// What keeps every receiver from being flown now, also one that is not shown yet.
    pub barred: Option<ReceiverBar>,
    /// The glide slope of the localizer that the needle shows, while it is received.
    pub glide_slope: Option<GlideSlope>,
}

impl Course {
    /// There is something to follow: a line, or a heading.
    pub(super) const fn is_guided(&self) -> bool {
        self.needle.is_some() || self.is_heading
    }
}

/// A glide slope that is received.
#[derive(Debug, Clone, Copy)]
pub struct GlideSlope {
    /// Where it lies as a fraction of full scale, up positive.
    pub up: f64,
    /// Distance to the runway of the approach in the plan, nautical miles.
    pub runway_nm: Option<f64>,
    /// The angle that approach descends at, degrees.
    pub angle_deg: Option<f64>,
}

/// The plan that leads, whether or not the needle shows its course.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    /// Where to fly now. None while the plan gives no guidance.
    pub steering: Option<Steering>,
    /// Its navigator steers by bank itself, and not by turns of the standard rate.
    pub steers_by_bank: bool,
    /// Its descent is flown along its course only.
    pub is_descent_along_it: bool,
    /// The guidance of the approach in it, until its missed approach begins.
    pub approach: Option<ApproachGuidance>,
    /// The glidepath of that approach, while the needle shows the plan.
    pub glidepath: Option<Glidepath>,
    /// The approach has a glidepath and does not get it back.
    pub is_glidepath_lost: bool,
    /// The source will change itself to the localizer of the approach.
    pub is_localizer_ahead: bool,
    /// It has changed itself to that localizer.
    pub has_changed_to_localizer: bool,
    /// The final fix is behind, and the end of the approach ahead.
    pub is_past_final_fix: bool,
    /// It waits for the crew, or for an altitude.
    pub is_suspended: bool,
    /// The crew holds a course to a waypoint.
    pub is_course_held: bool,
}

/// Where the plan leads.
#[derive(Debug, Clone, Copy)]
pub enum Steering {
    /// Along a line.
    Line {
        /// Its true course where the aircraft is, degrees.
        course_deg: f64,
        /// How far the aircraft is beside it, nautical miles, right positive.
        beside_nm: f64,
        /// Radius of its bend where a bank that begins now has come about, nautical miles,
        /// positive to the right. None where it is straight.
        bend_nm: Option<f64>,
    },
    /// On a heading, where the wind may carry the aircraft.
    Heading {
        /// True, degrees.
        deg: f64,
        /// The side to turn to, where one is published.
        turn: Option<Side>,
    },
}

/// The glidepath of a satellite approach.
#[derive(Debug, Clone, Copy)]
pub struct Glidepath {
    /// Where it lies as a fraction of full scale, up positive.
    pub up: f64,
    /// Its height above the aircraft, feet.
    pub up_ft: f64,
    /// Vertical speed that keeps it at the present ground speed, feet per minute.
    pub path_fpm: f64,
}

/// The descent of the plan.
#[derive(Debug, Clone, Copy)]
pub struct Descent {
    /// Where the aircraft is about it. None where there is no path, and past its end.
    pub path: Option<DescentPath>,
    /// What keeps the navigator from leading down it now.
    pub barred: Option<DescentBar>,
}

/// Where the aircraft is about a descent.
#[derive(Debug, Clone, Copy)]
pub struct DescentPath {
    /// Altitude at its end, feet.
    pub target_ft: f64,
    /// Height of the aircraft above the path, feet, once the path is being followed.
    pub above_ft: Option<f64>,
    /// The end is so near that the path is not captured any more.
    pub is_near_end: bool,
    /// Vertical speed of the path at the present ground speed, feet per minute.
    pub path_fpm: f64,
}

impl DescentPath {
    /// The height above the path where that can still be captured, feet.
    pub(super) fn captured_above_ft(self) -> Option<f64> {
        self.above_ft.filter(|_| !self.is_near_end)
    }
}

/// What keeps a navigator from leading down its descent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescentBar {
    /// It gives no path where the aircraft is. That comes back by itself.
    NoPath,
    /// It has no position but reckons it.
    DeadReckoning,
    /// It leads along a track beside that of the plan.
    ParallelTrack,
}

impl Situation<'_> {
    /// What the laws read, while there is an attitude.
    pub(super) fn state(&self) -> Option<State> {
        let attitude = self.attitude?;
        Some(State {
            pitch_deg: attitude.pitch_deg,
            roll_deg: attitude.roll_deg,
            heading_deg: attitude.heading_deg,
            track_deg: self.track_deg,
            ground_speed_kt: self.ground_speed_kt,
            air: self.air_state(),
        })
    }

    pub(super) fn air_state(&self) -> Option<AirState> {
        let air = self.air?;
        Some(AirState {
            ias_kt: air.ias_kt,
            whole_ias_kt: self.speed_unit.stepped_kt(air.ias_kt, 0.0),
            // An autopilot is sent the indicated airspeed and no temperature, so it flies on
            // while the true airspeed is not known.
            tas_kt: self.tas_kt.unwrap_or(air.ias_kt),
            accel_kt_s: self.accel_kt_s,
            vs_fpm: air.vs_fpm,
            altitude_ft: self.altitude_ft?,
        })
    }

    /// Where the aircraft is about the descent, while that has a path.
    pub(super) fn descent_path(&self) -> Option<DescentPath> {
        self.descent?.path
    }

    /// Whether what a receiver gives may be flown, or why not.
    pub(super) fn may_receive(&self) -> Result<(), Refusal> {
        self.course.barred.map_or(Ok(()), |bar| Err(bar.into()))
    }
}
