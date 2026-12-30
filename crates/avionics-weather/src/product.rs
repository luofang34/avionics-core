// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Broadcast weather products, transmission intervals, and expiration windows.

use serde::{Deserialize, Serialize};

/// A data-link weather broadcast product.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WeatherProduct {
    /// Regional precipitation radar mosaic.
    RegionalRadar,
    /// Continental precipitation radar mosaic.
    NationalRadar,
    /// Forecast cloud top altitudes.
    CloudTops,
    /// Winds and temperatures aloft.
    Aloft,
    /// Lightning strike observations.
    Lightning,
    /// Surface airport weather observations.
    Metar,
    /// Terminal aerodrome forecasts.
    Taf,
    /// Center weather advisories.
    CentreAdvisory,
    /// Significant weather advisories for light aircraft.
    Airmet,
    /// Significant weather advisories for all aircraft.
    Sigmet,
    /// Pilot weather reports.
    PilotReport,
    /// Notices to air missions.
    Notam,
    /// Temporary flight restrictions.
    FlightRestriction,
    /// Turbulence forecast grids.
    Turbulence,
    /// Icing forecast grids.
    Icing,
}

impl WeatherProduct {
    /// All broadcast weather products.
    pub const ALL: [Self; 15] = [
        Self::RegionalRadar,
        Self::NationalRadar,
        Self::CloudTops,
        Self::Aloft,
        Self::Lightning,
        Self::Metar,
        Self::Taf,
        Self::CentreAdvisory,
        Self::Airmet,
        Self::Sigmet,
        Self::PilotReport,
        Self::Notam,
        Self::FlightRestriction,
        Self::Turbulence,
        Self::Icing,
    ];

    /// Display name for the product.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::RegionalRadar => "NEXRAD Radar (Regional)",
            Self::NationalRadar => "NEXRAD Radar (CONUS)",
            Self::CloudTops => "Cloud Tops Forecast",
            Self::Aloft => "Winds & Temps Aloft",
            Self::Lightning => "Lightning",
            Self::Metar => "METAR",
            Self::Taf => "TAF",
            Self::CentreAdvisory => "Center WX Advisory",
            Self::Airmet => "G-AIRMET",
            Self::Sigmet => "SIGMET",
            Self::PilotReport => "Pilot Reports",
            Self::Notam => "NOTAM",
            Self::FlightRestriction => "TFR",
            Self::Turbulence => "Turbulence Forecast",
            Self::Icing => "Icing Forecast",
        }
    }

    /// Age in minutes after which the product expires and is discarded.
    #[must_use]
    pub const fn expires_min(self) -> f64 {
        match self {
            Self::RegionalRadar | Self::NationalRadar | Self::Lightning => 75.0,
            Self::CloudTops | Self::Turbulence | Self::Icing => 105.0,
            Self::CentreAdvisory => 120.0,
            Self::PilotReport => 240.0,
            Self::Metar => 480.0,
            Self::Aloft
            | Self::Taf
            | Self::Airmet
            | Self::Sigmet
            | Self::Notam
            | Self::FlightRestriction => 720.0,
        }
    }

    /// Nominal broadcast interval in minutes.
    #[must_use]
    pub const fn sent_every_min(self) -> f64 {
        match self {
            Self::RegionalRadar => 2.5,
            Self::Lightning | Self::Metar | Self::Airmet | Self::Sigmet => 5.0,
            Self::Aloft
            | Self::Taf
            | Self::CentreAdvisory
            | Self::PilotReport
            | Self::Notam
            | Self::FlightRestriction => 10.0,
            Self::NationalRadar | Self::CloudTops | Self::Turbulence | Self::Icing => 15.0,
        }
    }

    /// Whether more than half of the product's validity window has elapsed.
    #[must_use]
    pub fn is_old(self, minutes: f64) -> bool {
        minutes > self.expires_min() / 2.0
    }
}
