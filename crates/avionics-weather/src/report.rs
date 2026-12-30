// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Textual weather reports, forecasts, notices, pilot reports, and advisories.

use alloc::string::String;
use alloc::vec::Vec;
use avionics_base::earth::LatLon;
use serde::{Deserialize, Serialize};

use crate::product::WeatherProduct;

/// Surface airport weather observation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metar {
    /// Station identifier.
    pub ident: String,
    /// Station position.
    pub at: LatLon,
    /// Raw observation text.
    pub text: String,
    /// Ceiling height above ground, feet, if present.
    pub ceiling_ft: Option<f64>,
    /// Prevailing visibility, statute miles.
    pub visibility_sm: Option<f64>,
    /// True wind direction, degrees, or `None` when variable.
    pub wind_deg: Option<f64>,
    /// Wind speed, knots.
    pub wind_kt: f64,
    /// Gust speed, knots, if reported.
    pub gust_kt: Option<f64>,
    /// Altimeter setting, inches of mercury.
    pub altimeter_inhg: Option<f64>,
    /// Air temperature, Celsius.
    pub temperature_c: Option<f64>,
    /// Dew point temperature, Celsius.
    pub dewpoint_c: Option<f64>,
    /// Age of the observation, minutes.
    pub age_min: f64,
}

/// Terminal aerodrome forecast.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Forecast {
    /// Station identifier.
    pub ident: String,
    /// Raw forecast text.
    pub text: String,
    /// Age of the forecast, minutes.
    pub age_min: f64,
}

/// Notice about an airport or airspace.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Notam {
    /// Station identifier.
    pub ident: String,
    /// Raw notice text.
    pub text: String,
    /// Age of the notice, minutes.
    pub age_min: f64,
}

/// Weather advisory or temporary flight restriction polygon/line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Advisory {
    /// Advisory category.
    pub kind: AdvisoryKind,
    /// Advisory text.
    pub text: String,
    /// Boundary polygon or contour line vertices.
    pub outline: Vec<LatLon>,
    /// Contour altitude label, feet (for example freezing level).
    pub height_ft: Option<f64>,
    /// Age of the advisory, minutes.
    pub age_min: f64,
}

/// Classification of an [`Advisory`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdvisoryKind {
    /// Significant weather for all aircraft.
    Sigmet,
    /// Significant weather for light aircraft.
    Airmet(AirmetKind),
    /// Center weather advisory.
    CentreAdvisory,
    /// Temporary flight restriction.
    FlightRestriction {
        /// Whether the restriction is currently active.
        active: bool,
    },
}

impl AdvisoryKind {
    /// Corresponding broadcast product.
    #[must_use]
    pub const fn product(self) -> WeatherProduct {
        match self {
            Self::Sigmet => WeatherProduct::Sigmet,
            Self::Airmet(_) => WeatherProduct::Airmet,
            Self::CentreAdvisory => WeatherProduct::CentreAdvisory,
            Self::FlightRestriction { .. } => WeatherProduct::FlightRestriction,
        }
    }

    /// Whether the advisory represents a contour line rather than a closed area.
    #[must_use]
    pub const fn is_line(self) -> bool {
        matches!(self, Self::Airmet(AirmetKind::FreezingLevel))
    }
}

/// Hazard category for a graphical AIRMET.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AirmetKind {
    /// Instrument meteorological conditions.
    LowVisibility,
    /// Mountain obscuration.
    MountainObscuration,
    /// Turbulence.
    Turbulence,
    /// Icing.
    Icing,
    /// Strong surface winds.
    SurfaceWinds,
    /// Low-level wind shear.
    WindShear,
    /// Freezing level contour.
    FreezingLevel,
}

impl AirmetKind {
    /// All graphical AIRMET categories.
    pub const ALL: [Self; 7] = [
        Self::LowVisibility,
        Self::MountainObscuration,
        Self::Turbulence,
        Self::Icing,
        Self::SurfaceWinds,
        Self::WindShear,
        Self::FreezingLevel,
    ];

    /// Display label.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::LowVisibility => "IFR",
            Self::MountainObscuration => "Mtn Obscuration",
            Self::Turbulence => "Turbulence",
            Self::Icing => "Icing",
            Self::SurfaceWinds => "Surface Winds",
            Self::WindShear => "Low Level Shear",
            Self::FreezingLevel => "Freezing Level",
        }
    }
}

/// Severity scale for icing or turbulence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Intensity {
    /// Negligible.
    Negligible,
    /// Trace.
    Trace,
    /// Trace to light.
    TraceToLight,
    /// Light.
    Light,
    /// Light to moderate.
    LightToModerate,
    /// Moderate.
    Moderate,
    /// Moderate to severe.
    ModerateToSevere,
    /// Severe.
    Severe,
    /// Extreme.
    Extreme,
}

impl Intensity {
    /// Compact grid level (`0` = negligible .. `5` = extreme).
    #[must_use]
    pub const fn level(self) -> u8 {
        match self {
            Self::Negligible => 0,
            Self::Trace | Self::TraceToLight => 1,
            Self::Light | Self::LightToModerate => 2,
            Self::Moderate | Self::ModerateToSevere => 3,
            Self::Severe => 4,
            Self::Extreme => 5,
        }
    }

    /// Display label.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Negligible => "Negligible",
            Self::Trace => "Trace",
            Self::TraceToLight => "Trace to Light",
            Self::Light => "Light",
            Self::LightToModerate => "Light to Moderate",
            Self::Moderate => "Moderate",
            Self::ModerateToSevere => "Moderate to Severe",
            Self::Severe => "Severe",
            Self::Extreme => "Extreme",
        }
    }
}

/// Reported cloud cover fraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkyCover {
    /// Not reported.
    Unknown,
    /// Clear sky.
    Clear,
    /// Few clouds.
    Few,
    /// Scattered clouds.
    Scattered,
    /// Broken ceiling.
    Broken,
    /// Overcast ceiling.
    Overcast,
    /// Inside cloud.
    InCloud,
}

/// Content of a pilot weather report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reported {
    /// Icing intensity.
    Icing(Intensity),
    /// Sky condition.
    Sky(SkyCover),
    /// Turbulence intensity.
    Turbulence(Intensity),
}

/// Pilot weather report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PilotReport {
    /// Report position.
    pub at: LatLon,
    /// Reported condition.
    pub of: Reported,
    /// Raw report text.
    pub text: String,
    /// Age of the report, minutes.
    pub age_min: f64,
}
