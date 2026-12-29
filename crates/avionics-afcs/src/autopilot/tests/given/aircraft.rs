// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How the aircraft flies in the tests.

use avionics_base::earth::wrap_360;
use avionics_base::readings::{AirData, Attitude, Message, Track, UnitKind};

use super::{EAST_DEG, LEVEL_FT, TRUE_AIRSPEED_KT, VARIATION_DEG, heads, reads, says, wheels};
use crate::inputs::{Inputs, WorkedOut};

/// Sets which way the aircraft heads, by the compass.
pub(in crate::autopilot::tests) fn heads_to(inputs: &mut Inputs, magnetic_deg: f64) {
    inputs.heading = heads(wrap_360(magnetic_deg));
}

/// Sets how far the aircraft is banked, which way it flies in still air, and how fast.
pub(in crate::autopilot::tests) fn turns(
    inputs: &mut Inputs,
    [bank_deg, true_deg]: [f64; 2],
    speed_kt: f64,
) {
    let attitude = Attitude {
        pitch: reads(2.0),
        bank: reads(bank_deg),
        ..Attitude::default()
    };
    let track = Track {
        true_track: reads(true_deg),
        ground_speed: reads(speed_kt),
    };
    let worked_out = WorkedOut {
        altitude: reads(LEVEL_FT),
        true_airspeed: reads(speed_kt),
        acceleration: reads(0.0),
    };
    inputs.attitude = says(UnitKind::Attitude, attitude);
    inputs.heading = heads(magnetic_deg(true_deg));
    inputs.worked_out = says(UnitKind::AirData, worked_out);
    inputs.ground = says(UnitKind::SatelliteReceiver, track);
}

/// The true direction `true_deg` as the compass has it.
pub(in crate::autopilot::tests) fn magnetic_deg(true_deg: f64) -> f64 {
    wrap_360(true_deg - VARIATION_DEG)
}

/// How the aircraft moves.
#[derive(Clone, Copy)]
pub(in crate::autopilot::tests) struct Motion {
    pub(in crate::autopilot::tests) pitch_deg: f64,
    pub(in crate::autopilot::tests) bank_deg: f64,
    pub(in crate::autopilot::tests) airspeed_kt: f64,
    pub(in crate::autopilot::tests) climb_fpm: f64,
    pub(in crate::autopilot::tests) altitude_ft: f64,
}

/// Sets how the aircraft moves, on the way that it goes.
pub(in crate::autopilot::tests) fn moves(inputs: &mut Inputs, motion: Motion) {
    climbs(inputs, motion.altitude_ft, motion.climb_fpm);
    let attitude = Attitude {
        pitch: reads(motion.pitch_deg),
        bank: reads(motion.bank_deg),
        ..Attitude::default()
    };
    let air = AirData {
        airspeed: reads(motion.airspeed_kt),
        vertical_speed: reads(motion.climb_fpm),
        ..AirData::default()
    };
    inputs.attitude = says(UnitKind::Attitude, attitude);
    inputs.air = says(UnitKind::AirData, air);
}

/// Sets how fast the aircraft rolls along the runway.
pub(in crate::autopilot::tests) fn rolls(inputs: &mut Inputs, airspeed_kt: f64) {
    let air = AirData {
        airspeed: reads(airspeed_kt),
        vertical_speed: reads(0.0),
        ..AirData::default()
    };
    let track = Track {
        true_track: reads(EAST_DEG),
        ground_speed: reads(airspeed_kt),
    };
    inputs.air = says(UnitKind::AirData, air);
    inputs.ground = says(UnitKind::SatelliteReceiver, track);
    inputs.airframe = wheels(true);
}

/// Sets how fast the aircraft flies over the ground, where that is known, and through the air.
pub(in crate::autopilot::tests) fn speeds(
    inputs: &mut Inputs,
    over_ground_kt: Option<f64>,
    through_air_kt: f64,
) {
    let worked_out = WorkedOut {
        altitude: reads(LEVEL_FT),
        true_airspeed: reads(through_air_kt),
        acceleration: reads(0.0),
    };
    inputs.worked_out = says(UnitKind::AirData, worked_out);
    inputs.ground = over_ground_kt.and_then(|speed_kt| {
        let track = Track {
            true_track: reads(EAST_DEG),
            ground_speed: reads(speed_kt),
        };
        says(UnitKind::SatelliteReceiver, track)
    });
}

/// Sets how high the aircraft is and how fast it climbs.
pub(in crate::autopilot::tests) fn climbs(inputs: &mut Inputs, altitude_ft: f64, vs_fpm: f64) {
    airs(inputs, [altitude_ft, vs_fpm], [100.0, 0.0]);
}

/// The same with the airspeed, and by how much that changes in a second.
pub(in crate::autopilot::tests) fn airs(
    inputs: &mut Inputs,
    [altitude_ft, vs_fpm]: [f64; 2],
    [airspeed_kt, change_kt_s]: [f64; 2],
) {
    let air = AirData {
        airspeed: reads(airspeed_kt),
        vertical_speed: reads(vs_fpm),
        ..AirData::default()
    };
    let worked_out = WorkedOut {
        altitude: reads(altitude_ft),
        true_airspeed: reads(TRUE_AIRSPEED_KT),
        acceleration: reads(change_kt_s),
    };
    inputs.air = says(UnitKind::AirData, air);
    inputs.worked_out = says(UnitKind::AirData, worked_out);
}

fn attitude(pitch_deg: f64, bank_deg: f64) -> Option<Message<Attitude>> {
    let body = Attitude {
        pitch: reads(pitch_deg),
        bank: reads(bank_deg),
        ..Attitude::default()
    };
    says(UnitKind::Attitude, body)
}

/// Sets how far the nose is up, with the wings level.
pub(in crate::autopilot::tests) fn noses(inputs: &mut Inputs, pitch_deg: f64) {
    inputs.attitude = attitude(pitch_deg, 0.0);
}

/// Sets how far the aircraft is banked, with the nose as it flies level.
pub(in crate::autopilot::tests) fn banks(inputs: &mut Inputs, bank_deg: f64) {
    inputs.attitude = attitude(2.0, bank_deg);
}
