// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The datarefs that are read. Their names, units and signs are those of X-Plane's
//! `DataRefs.txt`; where that says nothing, or the wrong thing, they were measured on
//! X-Plane 12.4.4 in a light single.

pub(crate) mod powerplant;
pub(crate) mod receivers;
pub(crate) mod servos;
pub(crate) mod transponder;

use crate::installation::{Installation, ServoSupply};

/// How long this flight has lasted, seconds. It stands still in a pause and begins anew with
/// every flight.
pub(crate) const CLOCK: &str = "sim/time/total_flight_time_sec";
pub(crate) const PAUSED: &str = "sim/time/paused";
pub(crate) const REPLAY: &str = "sim/time/is_in_replay";
/// Universal time, seconds since midnight.
pub(crate) const UTC: &str = "sim/time/zulu_time_sec";

pub(crate) const PITCH: &str = "sim/cockpit2/gauges/indicators/pitch_AHARS_deg_pilot";
pub(crate) const ROLL: &str = "sim/cockpit2/gauges/indicators/roll_AHARS_deg_pilot";
pub(crate) const HEADING: &str = "sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot";
/// What the gyros feel, degrees per second: nose up, and nose right.
pub(crate) const PITCH_RATE: &str = "sim/flightmodel/position/Q";
pub(crate) const YAW_RATE: &str = "sim/flightmodel/position/R";
/// Positive while the seat pushes to the right, which displaces the ball to the left.
pub(crate) const SIDE_G: &str = "sim/flightmodel/forces/g_side";

/// How fast the aircraft gains speed to the east, up and to the south, metres a second squared,
/// without gravity.
pub(crate) const ACCELERATION: [&str; 3] = [
    "sim/flightmodel/position/local_ax",
    "sim/flightmodel/position/local_ay",
    "sim/flightmodel/position/local_az",
];
/// How the aircraft lies in X-Plane's own world, by which it is reckoned what accelerometers feel.
pub(crate) const TRUE_PITCH: &str = "sim/flightmodel/position/theta";
pub(crate) const TRUE_ROLL: &str = "sim/flightmodel/position/phi";

pub(crate) const AIRSPEED: &str = "sim/cockpit2/gauges/indicators/airspeed_kts_pilot";
/// The standby altimeter and its own setting. The pilot's follows a new setting with a lag, so
/// that the pressure altitude reckoned back from it would jump whenever the crew sets it.
pub(crate) const ALTITUDE: &str = "sim/cockpit2/gauges/indicators/altitude_ft_stby";
pub(crate) const ALTITUDE_SETTING: &str =
    "sim/cockpit2/gauges/actuators/barometer_setting_in_hg_stby";

/// Degrees Celsius, by the thermometer in the cockpit.
pub(crate) const OUTSIDE_TEMPERATURE: &str = "sim/cockpit2/temperature/outside_air_temp_degc";
pub(crate) const THERMOMETER_FAILS: &str = "sim/operation/failures/rel_g_oat";

pub(crate) const GROUND_SPEED: &str = "sim/flightmodel/position/groundspeed";
pub(crate) const TRACK: &str = "sim/flightmodel/position/hpath";
/// Where the aircraft is in X-Plane's world. It tells of no place that a receiver has found.
pub(crate) const LATITUDE: &str = "sim/flightmodel/position/latitude";
pub(crate) const LONGITUDE: &str = "sim/flightmodel/position/longitude";
/// Metres above the mean sea level.
pub(crate) const HEIGHT: &str = "sim/flightmodel/position/elevation";
/// Metres per second, up.
pub(crate) const CLIMB: &str = "sim/flightmodel/position/local_vy";

pub(crate) const ON_GROUND: &str = "sim/flightmodel/failures/onground_any";
/// Above zero for nose up, as a share of its way.
pub(crate) const PITCH_TRIM: &str = "sim/cockpit2/controls/elevator_trim";

/// What magnetic variation is reckoned of: the true and the magnetic heading of the aircraft in
/// X-Plane's own world. Both have a sign that is sure; the sign of its variation is told nowhere.
pub(crate) const TRUE_HEADING: &str = "sim/flightmodel/position/true_psi";
pub(crate) const MAGNETIC_HEADING: &str = "sim/flightmodel/position/mag_psi";

/// Buses that X-Plane has in every aircraft, whether they are wired or not.
pub(crate) const BUSES: usize = 6;
/// Radios of a kind.
pub(crate) const RADIOS: usize = 2;

/// Failures of the units of a glass cockpit. The attitude has two: that of the unit, and that
/// of the pilot's horizon with a needle, `rel_ss_ahz`. With either of them [`PITCH`] and
/// [`ROLL`] stood still on X-Plane 12.4.4 while the aircraft went on rolling and pitching. The
/// other instruments with a needle have `rel_ss_...` too, which are not read.
pub(crate) const ATTITUDE_FAILS: [&str; 2] = [
    "sim/operation/failures/rel_g_arthorz",
    "sim/operation/failures/rel_ss_ahz",
];
pub(crate) const MAGNETOMETER_FAILS: &str = "sim/operation/failures/rel_g_magmtr";
pub(crate) const AIR_DATA_FAILS: &str = "sim/operation/failures/rel_adc_comp";
pub(crate) const AIRSPEED_FAILS: &str = "sim/operation/failures/rel_g_asi";
pub(crate) const ALTITUDE_FAILS: &str = "sim/operation/failures/rel_g_alt";
pub(crate) const CLIMB_FAILS: &str = "sim/operation/failures/rel_g_vvi";
pub(crate) const RECEIVER_FAILS: &str = "sim/operation/failures/rel_gps";

/// A number for this run of X-Plane, which the plugin of the cockpit makes. Without the plugin
/// it is not there, and so zero.
pub(crate) const RUN: &str = "avionics/cockpit/run";

/// What the crew turns in the cockpit.
pub(crate) const PILOTS_SETTING: &str =
    "sim/cockpit2/gauges/actuators/barometer_setting_in_hg_pilot";
pub(crate) const HEADING_DIAL: &str = "sim/cockpit2/autopilot/heading_dial_deg_mag_pilot";
pub(crate) const ALTITUDE_DIAL: &str = "sim/cockpit2/autopilot/altitude_dial_ft";
pub(crate) const COURSES: [&str; RADIOS] = [
    "sim/cockpit2/radios/actuators/nav1_obs_deg_mag_pilot",
    "sim/cockpit2/radios/actuators/nav2_obs_deg_mag_pilot",
];

const SINGLE: [&str; 41] = [
    CLOCK,
    PAUSED,
    REPLAY,
    RUN,
    PITCH,
    ROLL,
    HEADING,
    PITCH_RATE,
    YAW_RATE,
    SIDE_G,
    ACCELERATION[0],
    ACCELERATION[1],
    ACCELERATION[2],
    TRUE_PITCH,
    TRUE_ROLL,
    AIRSPEED,
    ALTITUDE,
    ALTITUDE_SETTING,
    GROUND_SPEED,
    TRACK,
    LATITUDE,
    LONGITUDE,
    HEIGHT,
    CLIMB,
    ON_GROUND,
    TRUE_HEADING,
    MAGNETIC_HEADING,
    ATTITUDE_FAILS[0],
    ATTITUDE_FAILS[1],
    MAGNETOMETER_FAILS,
    AIR_DATA_FAILS,
    AIRSPEED_FAILS,
    ALTITUDE_FAILS,
    CLIMB_FAILS,
    RECEIVER_FAILS,
    PILOTS_SETTING,
    HEADING_DIAL,
    ALTITUDE_DIAL,
    COURSES[0],
    COURSES[1],
    UTC,
];

/// What is read of a bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bus {
    Volts,
    Load,
}

impl Bus {
    /// Its dataref for bus `index`, counted from none.
    pub(crate) fn of(self, index: usize) -> String {
        let name = match self {
            Self::Volts => "bus_volts",
            Self::Load => "bus_load_amps",
        };
        format!("sim/cockpit2/electrical/{name}[{index}]")
    }
}

/// The two kinds of radio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Radio {
    Com,
    Nav,
}

/// What is read of a radio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// The frequency it is tuned to, in the unit of its kind.
    Active,
    /// The one that waits.
    Standby,
    /// Whether it is switched on.
    Power,
    /// Its failure, and that of the box it shares with the other kind.
    Fails,
    BoxFails,
    /// How loud it is, from none to one.
    Volume,
}

impl Radio {
    const ALL: [Self; 2] = [Self::Com, Self::Nav];

    /// Kilohertz in the unit of its frequencies.
    pub(crate) const fn khz(self) -> f64 {
        match self {
            Self::Com => 1.0,
            Self::Nav => 10.0,
        }
    }

    /// The dataref of its `part` for radio `index`, counted from none.
    pub(crate) fn of(self, part: Part, index: usize) -> String {
        let number = index + 1;
        let (kind, ending) = match self {
            Self::Com => ("com", "frequency_hz_833"),
            Self::Nav => ("nav", "frequency_hz"),
        };
        let actuators = format!("sim/cockpit2/radios/actuators/{kind}{number}");
        match part {
            Part::Active => format!("{actuators}_{ending}"),
            Part::Standby => format!("{actuators}_standby_{ending}"),
            Part::Power => format!("{actuators}_power"),
            Part::Fails => format!("sim/operation/failures/rel_{kind}{number}"),
            Part::BoxFails => format!("sim/operation/failures/rel_navcom{number}"),
            Part::Volume => {
                format!("sim/cockpit2/radios/actuators/audio_volume_{kind}{number}")
            }
        }
    }
}

/// Which radio the pilot's audio panel has selected for transmitting: six is the first one, seven the
/// second.
pub(crate) const TRANSMITTER: &str = "sim/cockpit2/radios/actuators/audio_com_selection";

/// Whether radio `index` to talk with, counted from none, is receiving now. This and the next one came
/// with X-Plane 12.
pub(crate) fn receives(index: usize) -> String {
    format!("sim/atc/com{}_rx", index + 1)
}

/// Whether radio `index` to talk with, counted from none, is transmitting now.
pub(crate) fn transmits(index: usize) -> String {
    format!("sim/atc/com{}_tx", index + 1)
}

/// Whether the pilot listens to radio `index` to navigate by, counted from none.
pub(crate) fn listens(index: usize) -> String {
    format!(
        "sim/cockpit2/radios/actuators/audio_selection_nav{}",
        index + 1
    )
}

/// All that are read of what is `fitted`, in the order of their numbers.
pub(crate) fn all(fitted: &Installation) -> Vec<String> {
    let mut paths: Vec<String> = SINGLE.iter().map(ToString::to_string).collect();
    paths.extend((0..BUSES).flat_map(|n| [Bus::Volts, Bus::Load].map(|what| what.of(n))));
    for index in 0..RADIOS {
        for radio in Radio::ALL {
            let parts = [Part::Active, Part::Standby, Part::Power, Part::Fails];
            paths.extend(parts.map(|part| radio.of(part, index)));
        }
        paths.push(Radio::Com.of(Part::BoxFails, index));
    }
    if fitted.ranges.outside_temperature.is_some() {
        paths.extend([OUTSIDE_TEMPERATURE, THERMOMETER_FAILS].map(ToOwned::to_owned));
    }
    if fitted.servos.is_some() {
        paths.extend(servos::ALL.map(ToOwned::to_owned));
        if fitted.supplies.servos == Some(ServoSupply::Autopilot) {
            paths.extend(servos::OF_THE_AUTOPILOT.map(ToOwned::to_owned));
        }
    }
    // One of the servos moves it.
    if fitted.pitch_trim || fitted.servos.is_some() {
        paths.push(PITCH_TRIM.to_owned());
    }
    if fitted.transponder {
        paths.extend(transponder::ALL.map(ToOwned::to_owned));
    }
    if fitted.audio {
        paths.push(TRANSMITTER.to_owned());
        for index in 0..RADIOS {
            paths.extend(Radio::ALL.map(|radio| radio.of(Part::Volume, index)));
            paths.extend([receives(index), transmits(index), listens(index)]);
        }
    }
    paths.extend(receivers::all(fitted));
    paths.extend(powerplant::all(&fitted.powerplant));
    paths
}
