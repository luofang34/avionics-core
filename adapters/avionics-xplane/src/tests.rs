// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Datagrams as X-Plane sends them, and an X-Plane that is a stand-in.

mod audio;
mod climb;
mod dials;
mod hearing;
mod listening;
mod power;
mod powerplant;
mod reading;
mod receivers;
mod record;
mod servos;
mod squawk;
mod transponder;
mod tuning;
mod units;
mod utc;

use std::collections::BTreeMap;

use avionics_base::readings::{Knots, Quantity, Range, Reading, State};
use avionics_servos::{CheckedGains, Gains};

use crate::record::requests;
use crate::{DmeTuning, Installation, Powerplant, Ranges, Record, ServoSupply, Supplies};

/// X-Plane's datarefs, and what is fitted, by which it is asked. It reads those that it does not
/// have as zero.
#[derive(Debug, Clone)]
struct Datarefs(BTreeMap<String, f32>, Installation);

impl Datarefs {
    /// A light single on its way north-east over Delaware, as X-Plane 12.4.4 told of it, with
    /// the radios and buses that it did not tell of made up.
    fn flying() -> Self {
        let mut datarefs = Self(BTreeMap::new(), installation());
        let gauges = "sim/cockpit2/gauges/indicators";
        let radios = "sim/cockpit2/radios/actuators";
        for (path, value) in [
            ("sim/time/total_flight_time_sec", 81.25),
            ("sim/time/zulu_time_sec", 54_321.5),
            (&format!("{gauges}/pitch_AHARS_deg_pilot"), 2.5),
            (&format!("{gauges}/roll_AHARS_deg_pilot"), -10.0),
            (&format!("{gauges}/heading_AHARS_deg_mag_pilot"), 57.0),
            ("sim/flightmodel/position/Q", 0.4),
            ("sim/flightmodel/position/R", -3.0),
            ("sim/flightmodel/forces/g_side", 0.098),
            (&format!("{gauges}/airspeed_kts_pilot"), 104.0),
            (&format!("{gauges}/altitude_ft_stby"), 3_450.0),
            ("sim/cockpit2/temperature/outside_air_temp_degc", 11.5),
            (
                "sim/cockpit2/gauges/actuators/barometer_setting_in_hg_stby",
                29.921_26,
            ),
            ("sim/flightmodel/position/groundspeed", 50.0),
            ("sim/flightmodel/position/hpath", -319.0),
            ("sim/flightmodel/position/latitude", 39.125),
            ("sim/flightmodel/position/longitude", -75.5),
            ("sim/flightmodel/position/elevation", 1_000.0),
            ("sim/flightmodel/position/local_vy", -2.0),
            ("sim/flightmodel/position/theta", 2.5),
            ("sim/flightmodel/position/phi", -10.0),
            ("sim/flightmodel/position/true_psi", 45.5),
            ("sim/flightmodel/position/mag_psi", 57.0),
            (&format!("{radios}/com1_frequency_hz_833"), 118_005.0),
            (
                &format!("{radios}/com1_standby_frequency_hz_833"),
                121_500.0,
            ),
            (&format!("{radios}/com1_power"), 1.0),
            (&format!("{radios}/com2_frequency_hz_833"), 124_350.0),
            (&format!("{radios}/com2_power"), 1.0),
            (&format!("{radios}/nav1_frequency_hz"), 11_395.0),
            (&format!("{radios}/nav1_power"), 1.0),
            (&format!("{radios}/nav2_frequency_hz"), 10_995.0),
            (&format!("{radios}/nav2_power"), 1.0),
            ("sim/cockpit2/electrical/bus_volts[0]", 28.0),
            ("sim/cockpit2/electrical/bus_load_amps[0]", 17.5),
        ] {
            datarefs.set(path, value);
        }
        datarefs
    }

    fn set(&mut self, path: &str, value: f32) {
        self.0.insert(path.to_owned(), value);
    }

    fn get(&self, path: &str) -> f32 {
        self.0.get(path).copied().unwrap_or_default()
    }

    /// The datagram that X-Plane sends when it has taken all the requests.
    fn datagram(&self) -> Vec<u8> {
        let mut datagram = b"RREF,".to_vec();
        for request in requests(&self.1) {
            assert!(request.starts_with(b"RREF\0") && request.len() == 413);
            datagram.extend(&request[9..13]);
            datagram.extend(self.get(&text(&request[13..])).to_le_bytes());
        }
        datagram
    }

    fn record(&self) -> Record {
        Record::read(&self.datagram(), &self.1).unwrap()
    }
}

/// The text up to the first zero.
fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|byte| *byte == 0).unwrap();
    String::from_utf8(bytes[..end].to_vec()).unwrap()
}

/// Units of no aircraft there is: two radios of each kind, a transponder and one bus.
fn installation() -> Installation {
    Installation {
        ranges: Ranges {
            pitch: to(90.0),
            bank: to(180.0),
            side_force: to(2.0),
            load_factor: to(10.0),
            turn: to(100.0),
            bearing: Range::new(0.0, 360.0).unwrap(),
            airspeed: Range::new(0.0, 400.0).unwrap(),
            mach: Range::new(0.0, 1.0).unwrap(),
            outside_temperature: Range::new(-90.0, 70.0),
            pressure_altitude: Range::new(-1_500.0, 50_000.0).unwrap(),
            vertical_speed: to(10_000.0),
            ground_speed: Range::new(0.0, 1_000.0).unwrap(),
            latitude: to(90.0),
            longitude: to(180.0),
            height_above_sea: Range::new(-1_500.0, 60_000.0).unwrap(),
            variation: to(180.0),
            com: Range::new(118_000.0, 137_000.0).unwrap(),
            nav: Range::new(108_000.0, 118_000.0).unwrap(),
            volts: Range::new(0.0, 40.0).unwrap(),
            load: to(200.0),
        },
        coms: 2,
        navs: 2,
        transponder: true,
        dme: Some(DmeTuning::Radio(1)),
        markers: true,
        adf: false,
        letters: true,
        audio: false,
        buses: 1,
        supplies: Supplies::UNSAID,
        powerplant: Powerplant::NONE,
        pitch_trim: false,
        servos: None,
        least_speed_for_track: Knots(5.0),
    }
}

/// Gains of no aircraft there is. Its full aileron would roll it some 60 degrees a second.
fn gains() -> CheckedGains {
    let gains = Gains {
        at_kt: 100.0,
        by_speed: [0.4, 2.5],
        roll_rate: [1.2, 12.0],
        pitch_rate: [0.8, 4.0],
        roll: [0.02, 0.012],
        pitch: [0.03, 0.04],
        most: 0.6,
        greatest_push: 0.45,
        push_limit: 1.0,
        steady_over_s: 1.5,
        trim_between: [0.06, 0.015],
        trim_per_s: 0.03,
        switch_per_s: 0.06,
    };
    gains.checked().unwrap()
}

/// The same units, and servos.
fn with_servos() -> Installation {
    Installation {
        servos: Some(gains()),
        supplies: Supplies {
            servos: Some(ServoSupply::Autopilot),
            ..Supplies::UNSAID
        },
        ..installation()
    }
}

/// As much to both sides.
fn to<Q: Quantity>(greatest: f64) -> Range<Q> {
    Range::new(-greatest, greatest).unwrap()
}

fn close<Q: Quantity>(reading: Reading<Q>, expected: f64) {
    assert_eq!(reading.state(), State::Valid, "not {expected}");
    let is = reading.valid().unwrap().value();
    assert!((is - expected).abs() < 2e-3, "{is}, not {expected}");
}
