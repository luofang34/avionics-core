// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Inputs, settings, and outputs for traffic assessment.

use avionics_base::earth::{LatLon, wrap_360};
use avionics_base::memory::Ident;
use libm::{cos, round, sin};
use serde::{Deserialize, Serialize};

/// What a traffic receiver reports about its own health.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReceiverState {
    /// Failed, or nothing is heard from it.
    #[default]
    Failed,
    /// Powered on and not listening.
    Standby,
    /// Operating, but unable to provide traffic (for example without ownship position).
    Unavailable,
    /// Operating normally.
    Operating,
}

/// How much of the surrounding traffic is being received.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum TrafficService {
    /// No traffic service.
    #[default]
    None,
    /// Only air-to-air broadcasts from nearby aircraft.
    AirToAir,
    /// Air-to-air plus ground-station rebroadcast traffic.
    Full,
}

/// How threatening a traffic target is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Threat {
    /// On the ground.
    Ground,
    /// Neither near nor threatening.
    Other,
    /// Proximate: within the proximity cylinder.
    Near,
    /// Closing into the protected volume: traffic advisory.
    Alert,
}

/// The altitude band in which non-threatening traffic is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AltitudeMode {
    /// Show targets at all altitudes.
    Unrestricted,
    /// Balanced band around ownship altitude for level flight.
    #[default]
    Normal,
    /// Wider band above ownship for climb.
    Above,
    /// Wider band below ownship for descent.
    Below,
}

impl AltitudeMode {
    /// Whether non-threatening traffic `above_ft` above ownship is shown. Unknown altitude is
    /// never hidden.
    #[must_use]
    pub fn shows(self, above_ft: Option<f64>) -> bool {
        const NEAR_FT: f64 = 2_700.0;
        const FAR_FT: f64 = 9_000.0;
        let heights = match self {
            Self::Unrestricted => return true,
            Self::Normal => -NEAR_FT..=NEAR_FT,
            Self::Above => -NEAR_FT..=FAR_FT,
            Self::Below => -FAR_FT..=NEAR_FT,
        };
        above_ft.is_none_or(|above| heights.contains(&above))
    }
}

/// Traffic alert and display settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrafficSetup {
    /// Whether traffic advisories are raised.
    pub alerts: bool,
    /// Whether the dedicated traffic page is available to show silenced/filtered state.
    pub page: bool,
    /// Altitude filter for non-threatening traffic.
    pub altitude: AltitudeMode,
    /// Whether target identifiers are shown.
    pub idents: bool,
    /// Whether motion vectors are relative to ownship instead of ground-referenced.
    pub relative_vectors: bool,
}

impl Default for TrafficSetup {
    fn default() -> Self {
        Self {
            alerts: true,
            page: true,
            altitude: AltitudeMode::Normal,
            idents: true,
            relative_vectors: false,
        }
    }
}

impl TrafficSetup {
    /// Effective settings. Without the traffic page, alerts default on and altitude filtering
    /// defaults to [`AltitudeMode::Normal`].
    #[must_use]
    pub const fn in_force(self) -> Self {
        if self.page {
            return self;
        }
        Self {
            alerts: true,
            altitude: AltitudeMode::Normal,
            ..self
        }
    }
}

/// Ownship state needed to assess surrounding traffic.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Ownship {
    /// Current horizontal position.
    pub at: LatLon,
    /// Ownship pressure altitude, feet (independent of altimeter baro setting).
    pub pressure_altitude_ft: Option<f64>,
    /// Ownship satellite altitude, feet, when available.
    pub gps_altitude_ft: Option<f64>,
    /// Air-data vertical speed, feet per minute.
    pub vs_fpm: f64,
    /// Satellite vertical speed, feet per minute, when available.
    pub gps_vertical_fpm: Option<f64>,
    /// True ground track, degrees.
    pub track_deg: f64,
    /// Ground speed, knots.
    pub ground_speed_kt: f64,
    /// Whether ownship is on the ground.
    pub on_ground: bool,
}

/// An aircraft or ground vehicle reported by a traffic receiver.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Traffic {
    /// Flight identification or address.
    pub ident: Ident,
    /// Horizontal position.
    pub at: LatLon,
    /// Reported pressure altitude, feet.
    pub altitude_ft: Option<f64>,
    /// Reported geometric altitude, feet.
    pub geometric_ft: Option<f64>,
    /// Reported vertical speed, feet per minute.
    pub vs_fpm: f64,
    /// True ground track, degrees, when known.
    pub track_deg: Option<f64>,
    /// Ground speed, knots.
    pub ground_speed_kt: f64,
    /// Whether the target is on the ground.
    pub on_ground: bool,
    /// Whether the target is a surface vehicle rather than an aircraft.
    pub vehicle: bool,
    /// Seconds since the target was last heard.
    pub age_s: f64,
}

/// Assessed traffic target relative to ownship.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrafficTrack {
    /// Received report.
    pub traffic: Traffic,
    /// Threat classification.
    pub threat: Threat,
    /// Great-circle distance from ownship, nautical miles.
    pub distance_nm: f64,
    /// True bearing from ownship, degrees.
    pub bearing_deg: f64,
    /// Target pressure altitude minus ownship pressure altitude, feet.
    pub above_ft: Option<f64>,
    /// Target velocity relative to ownship, `[north_kt, east_kt]`.
    pub relative_kt: Option<[f64; 2]>,
}

impl TrafficTrack {
    /// Clock position (1..=12) relative to true track `track_deg`.
    #[must_use]
    pub fn clock(&self, track_deg: f64) -> u8 {
        let hour = round(wrap_360(self.bearing_deg - track_deg) / 30.0) as u8 % 12;
        if hour == 0 { 12 } else { hour }
    }

    /// Position relative to ownship, `[north_nm, east_nm]`.
    #[must_use]
    pub fn place_nm(&self) -> [f64; 2] {
        let bearing = self.bearing_deg.to_radians();
        [
            self.distance_nm * cos(bearing),
            self.distance_nm * sin(bearing),
        ]
    }

    /// Predicted relative position after `seconds`, `[north_nm, east_nm]`.
    #[must_use]
    pub fn place_in_nm(&self, seconds: f64) -> Option<[f64; 2]> {
        let [north, east] = self.place_nm();
        let [to_north, to_east] = self.relative_kt?;
        let hours = seconds / 3_600.0;
        Some([north + to_north * hours, east + to_east * hours])
    }

    /// Closing speed in knots; negative when diverging.
    #[must_use]
    pub fn closing_kt(&self) -> Option<f64> {
        let [north, east] = self.place_nm();
        let [to_north, to_east] = self.relative_kt?;
        (self.distance_nm > 0.0).then_some(-(north * to_north + east * to_east) / self.distance_nm)
    }
}
