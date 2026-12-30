// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What is read of the receivers that hear the stations on the ground.

use super::RADIOS;
use crate::installation::{DmeTuning, Installation};

/// Letters of a station that are read, each as a dataref of its own. No station has more.
pub(crate) const LETTERS: usize = 4;

pub(crate) const LOCALIZER_FAILS: &str = "sim/operation/failures/rel_loc";
pub(crate) const SLOPE_FAILS: &str = "sim/operation/failures/rel_gls";
pub(crate) const DME_FAILS: &str = "sim/operation/failures/rel_dme";
pub(crate) const ADF_FAILS: &str = "sim/operation/failures/rel_adf1";
pub(crate) const MARKERS_FAIL: &str = "sim/operation/failures/rel_marker";

/// Whether the outer, the middle and the inner marker is heard. These do not blink as the lamps do.
pub(crate) const MARKERS: [&str; 3] = [
    "sim/cockpit2/radios/indicators/over_outer_marker",
    "sim/cockpit2/radios/indicators/over_middle_marker",
    "sim/cockpit2/radios/indicators/over_inner_marker",
];

/// What is read of what a radio to navigate by hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Signal {
    /// The kinds of station that are received, added up.
    Kind,
    /// Where the station lies, magnetic.
    Bearing,
    /// The course of the localizer, magnetic.
    Course,
    /// The needle of the glideslope, in dots, above zero for down.
    SlopeDots,
    /// Whether no glideslope is received.
    SlopeFlag,
    /// A letter of the station, counted from none.
    Letter(usize),
}

impl Signal {
    const ALL: [Self; 5] = [
        Self::Kind,
        Self::Bearing,
        Self::Course,
        Self::SlopeDots,
        Self::SlopeFlag,
    ];

    /// Its dataref for radio `index`, counted from none.
    pub(crate) fn of(self, index: usize) -> String {
        let number = index + 1;
        let shown = format!("sim/cockpit2/radios/indicators/nav{number}");
        match self {
            Self::Kind => format!("{shown}_type"),
            Self::Bearing => format!("{shown}_bearing_deg_mag"),
            Self::Course => {
                format!("sim/cockpit2/radios/actuators/nav{number}_course_deg_mag_pilot")
            }
            Self::SlopeDots => format!("{shown}_vdef_dots_pilot"),
            Self::SlopeFlag => format!("{shown}_flag_glideslope_mech"),
            Self::Letter(letter) => format!("{shown}_nav_id[{letter}]"),
        }
    }
}

/// What is read of the unit that measures distances.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dme {
    Frequency,
    Power,
    IsHeard,
    Distance,
    /// How fast the distance becomes less. That it is below zero on the way out was not measured.
    Closing,
    Letter(usize),
}

impl Dme {
    const ALL: [Self; 5] = [
        Self::Frequency,
        Self::Power,
        Self::IsHeard,
        Self::Distance,
        Self::Closing,
    ];

    /// Its dataref for a unit that is tuned by `tuning`.
    pub(crate) fn of(self, tuning: DmeTuning) -> String {
        let (name, letters) = match tuning {
            DmeTuning::Radio(number) => (format!("nav{number}"), format!("nav{number}_dme_id")),
            DmeTuning::Own => ("dme".to_owned(), "dme_nav_id".to_owned()),
        };
        let shown = "sim/cockpit2/radios/indicators";
        let set = "sim/cockpit2/radios/actuators";
        match self {
            Self::Frequency => format!("{set}/{name}_frequency_hz"),
            Self::Power => format!("{set}/{name}_power"),
            Self::IsHeard => format!("{shown}/{name}_has_dme"),
            Self::Distance => format!("{shown}/{name}_dme_distance_nm"),
            Self::Closing => format!("{shown}/{name}_dme_speed_kts"),
            Self::Letter(letter) => format!("{shown}/{letters}[{letter}]"),
        }
    }
}

/// What is read of the first automatic direction finder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Adf {
    Frequency,
    Power,
    Bearing,
    Letter(usize),
}

impl Adf {
    pub(crate) const ACTIVE: &str = "sim/cockpit2/radios/actuators/adf1_frequency_hz";
    pub(crate) const STANDBY: &str = "sim/cockpit2/radios/actuators/adf1_standby_frequency_hz";
    const ALL: [Self; 3] = [Self::Frequency, Self::Power, Self::Bearing];

    /// Its dataref.
    pub(crate) fn of(self) -> String {
        match self {
            Self::Frequency => Self::ACTIVE.to_owned(),
            Self::Power => "sim/cockpit2/radios/actuators/adf1_power".to_owned(),
            Self::Bearing => "sim/cockpit2/radios/indicators/adf1_relative_bearing_deg".to_owned(),
            Self::Letter(letter) => {
                format!("sim/cockpit2/radios/indicators/adf1_nav_id[{letter}]")
            }
        }
    }
}

/// All that are read of what is `fitted`. The frequencies and the switches of the radios are read
/// with the radios.
pub(super) fn all(fitted: &Installation) -> Vec<String> {
    let mut paths = Vec::new();
    let letters = if fitted.letters { LETTERS } else { 0 };
    for index in 0..fitted.navs.min(RADIOS) {
        let letters = (0..letters).map(Signal::Letter);
        let parts = Signal::ALL.into_iter().chain(letters);
        paths.extend(parts.map(|part| part.of(index)));
    }
    if !paths.is_empty() {
        paths.extend([LOCALIZER_FAILS, SLOPE_FAILS].map(ToOwned::to_owned));
    }
    if let Some(tuning) = fitted.dme {
        let is_read = |part: &Dme| {
            let with_radio = matches!(part, Dme::Frequency | Dme::Power);
            tuning == DmeTuning::Own || !with_radio
        };
        let letters = (0..letters).map(Dme::Letter);
        let parts = Dme::ALL.into_iter().filter(is_read).chain(letters);
        paths.extend(parts.map(|part| part.of(tuning)));
        paths.push(DME_FAILS.to_owned());
    }
    if fitted.markers {
        paths.extend(MARKERS.map(ToOwned::to_owned));
        paths.push(MARKERS_FAIL.to_owned());
    }
    if fitted.adf {
        let letters = (0..letters).map(Adf::Letter);
        let parts = Adf::ALL.into_iter().chain(letters);
        paths.extend(parts.map(Adf::of));
        paths.push(ADF_FAILS.to_owned());
    }
    paths
}
