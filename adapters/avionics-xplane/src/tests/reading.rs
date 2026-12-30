// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the avionics get from a datagram.

use avionics_base::readings::{
    AirData, Airframe, Attitude, Failure, Heading, Kind, Readings, Source, State, Track, UnitKind,
};
use avionics_base::time::Time;

use super::{Datarefs, close, installation};
use crate::{Sensed, Sensors};

const GAUGES: &str = "sim/cockpit2/gauges/indicators";
const AT: Time = Time::from_micros(5_000_000);

fn sensed(datarefs: &Datarefs) -> Sensed {
    Sensors::new(installation()).sense_at(&datarefs.record(), AT)
}

/// The one message of each of the lists that have one.
fn read(readings: Readings<'_>) -> (Attitude, Heading, AirData, Track) {
    (
        readings.attitude[0].read_at(AT),
        readings.heading[0].read_at(AT),
        readings.air[0].read_at(AT),
        readings.track[0].read_at(AT),
    )
}

#[test]
fn every_value_finds_its_place_unit_and_sign() {
    let mut datarefs = Datarefs::flying();
    datarefs.set("sim/flightmodel/failures/onground_any", 1.0);
    let sensed = sensed(&datarefs);
    let readings = sensed.readings();
    let (attitude, heading, air, track) = read(readings);
    close(attitude.pitch, 2.5);
    close(attitude.bank, -10.0);
    close(attitude.side_force, 0.098);
    close(heading.magnetic, 57.0);
    assert_eq!(heading.magnetometer, State::Valid);
    close(air.airspeed, 104.0);
    close(air.pressure_altitude, 3_450.0);
    close(air.outside_temperature, 11.5);
    close(track.true_track, 41.0);
    close(track.ground_speed, 97.192);
    let position = readings.position[0].read_at(AT);
    close(position.latitude, 39.125);
    close(position.longitude, -75.5);
    close(position.height_above_sea, 3_280.840);
    close(position.vertical_speed, -393.701);
    let variation = readings.variation.unwrap().read_at(AT);
    close(variation.east, -11.5);
    let airframe = readings.airframe.unwrap().read_at(AT);
    assert_eq!(airframe.on_ground.known(), Some(true));
    let frequencies = [
        (UnitKind::Com, 1, 118_005.0),
        (UnitKind::Com, 2, 124_350.0),
        (UnitKind::Nav, 1, 113_950.0),
        (UnitKind::Nav, 2, 109_950.0),
    ];
    assert_eq!(readings.radios.len(), frequencies.len());
    for (radio, (kind, number, khz)) in readings.radios.iter().zip(frequencies) {
        let unit = radio.from().unit();
        assert_eq!((unit.kind, unit.number), (kind, number));
        close(radio.read_at(AT).active, khz);
    }
    close(readings.radios[0].read_at(AT).standby, 121_500.0);
    let [bus] = readings.buses else {
        panic!("{readings:?}")
    };
    close(bus.read_at(AT).volts, 28.0);
    close(bus.read_at(AT).load, 17.5);
}

#[test]
fn each_message_is_of_the_instant_of_its_record_and_of_its_unit() {
    let sensed = sensed(&Datarefs::flying());
    let readings = sensed.readings();
    let heading = readings.heading[0];
    assert_eq!((heading.at(), readings.air[0].at()), (AT, AT));
    assert_eq!(heading.from().unit().kind, UnitKind::Attitude);
    let position = readings.position[0];
    assert_eq!(position.at(), AT);
    assert_eq!(position.from(), readings.track[0].from(), "one receiver");
    let variation = readings.variation.unwrap();
    assert!(matches!(variation.from(), Source::Part { .. }));
    assert_eq!(variation.from().unit().kind, UnitKind::SatelliteReceiver);
    let late = AT.after(Kind::Attitude.limits().failed_after * 2);
    let pitch = readings.attitude[0].read_at(late).pitch;
    assert_eq!(pitch.state(), State::Failed(Failure::Silent));
}

/// As it was worked out by another program, of the airspeed and the pressure altitude.
#[test]
fn the_mach_number_goes_by_the_airspeed_and_the_pressure() {
    let mach = |knots, feet| {
        let mut datarefs = Datarefs::flying();
        datarefs.set(&format!("{GAUGES}/airspeed_kts_pilot"), knots);
        datarefs.set(&format!("{GAUGES}/altitude_ft_stby"), feet);
        sensed(&datarefs).readings().air[0].read_at(AT).mach
    };
    for (knots, feet, wanted) in [
        (104.0, 3_450.0, 0.167_393),
        (330.7, 0.0, 0.499_941),
        (0.0, 3_450.0, 0.0),
        (-4.0, 3_450.0, 0.0),
    ] {
        let shown = mach(knots, feet).valid().unwrap().0;
        assert!((shown - wanted).abs() < 2e-6, "{shown} is not {wanted}");
    }
    let beyond = State::Failed(Failure::OutOfRange);
    for (knots, feet) in [(700.0, 0.0), (600.0, 30_000.0), (104.0, 90_000.0)] {
        assert_eq!(mach(knots, feet).state(), beyond, "{knots} {feet}");
    }
    let mut datarefs = Datarefs::flying();
    datarefs.set(&format!("{GAUGES}/airspeed_kts_pilot"), 700.0);
    datarefs.set("sim/operation/failures/rel_g_asi", 6.0);
    let failed = sensed(&datarefs).readings().air[0].read_at(AT).mach;
    assert_eq!(failed.state(), State::Failed(Failure::Told));
}

/// X-Plane has a temperature for an aircraft without a thermometer too.
#[test]
fn without_a_thermometer_there_is_no_temperature() {
    let mut fitted = installation();
    fitted.ranges.outside_temperature = None;
    let mut datarefs = Datarefs::flying();
    datarefs.1 = fitted;
    let sensed = Sensors::new(fitted).sense_at(&datarefs.record(), AT);
    let air = sensed.readings().air[0].read_at(AT);
    assert_eq!(air.outside_temperature.state(), State::NoData);
    assert_eq!(air.mach.state(), State::Valid);
}

/// X-Plane has more than is read, and what is not read is not zero.
#[test]
fn what_xplane_does_not_give_has_no_data() {
    let sensed = sensed(&Datarefs::flying());
    let readings = sensed.readings();
    let Airframe {
        gear_down, flaps, ..
    } = readings.airframe.unwrap().read_at(AT);
    assert_eq!([gear_down.state(), flaps.state()], [State::NoData; 2]);
    // The second radio to talk with has no other frequency yet.
    let second = readings.radios[1].read_at(AT);
    assert_eq!(second.standby.state(), State::NoData);
    // How sure the receiver is of its place is told by nobody, and is not made up.
    let position = readings.position[0].read_at(AT);
    let unsaid = [
        position.accuracy.state(),
        position.height_accuracy.state(),
        position.is_corrected.state(),
        position.is_vouched_for.state(),
    ];
    assert_eq!(unsaid, [State::NoData; 4]);
    assert!(readings.servos.is_empty());
    assert!(readings.displays.is_empty() && readings.yokes.is_empty());
}

/// A map in the wrong place looks as sound as one in the right place.
#[test]
fn a_place_without_both_of_its_numbers_is_none() {
    let place = |datarefs: &Datarefs| sensed(datarefs).readings().position[0].read_at(AT).place();
    assert!(place(&Datarefs::flying()).is_some());
    for (path, value) in [
        ("latitude", f32::NAN),
        ("latitude", 90.5),
        ("longitude", f32::INFINITY),
        ("longitude", -180.5),
    ] {
        let mut datarefs = Datarefs::flying();
        datarefs.set(&format!("sim/flightmodel/position/{path}"), value);
        assert_eq!(place(&datarefs), None, "{path} {value}");
    }
}

/// Whether an aircraft without a receiver of X-Plane's has this switch off was not measured, so
/// it must not take the map away.
#[test]
fn the_switch_of_xplanes_own_receiver_does_not_take_the_place() {
    let mut datarefs = Datarefs::flying();
    datarefs.set("sim/cockpit2/radios/actuators/gps_power", 0.0);
    let sensed = sensed(&datarefs);
    assert!(sensed.readings().position[0].read_at(AT).place().is_some());
}

#[test]
fn only_what_is_fitted_says_anything() {
    let mut fitted = installation();
    (fitted.coms, fitted.navs, fitted.buses) = (1, 0, 9);
    let sensed = Sensors::new(fitted).sense_at(&Datarefs::flying().record(), AT);
    let readings = sensed.readings();
    assert_eq!(readings.radios.len(), 1);
    assert_eq!(readings.buses.len(), 6, "X-Plane has no more");
    let numbers = readings.buses.iter().map(|bus| bus.from().unit().number);
    assert!(numbers.eq(1..=6));
    // A bus that is fitted and dead has no volts, and that is known.
    close(readings.buses[5].read_at(AT).volts, 0.0);
}

#[test]
fn a_value_that_is_no_number_has_failed_and_takes_no_other_with_it() {
    let failed = State::Failed(Failure::NotFinite);
    for not_a_number in [f32::NAN, f32::INFINITY] {
        let mut datarefs = Datarefs::flying();
        for path in [
            "pitch_AHARS_deg_pilot",
            "heading_AHARS_deg_mag_pilot",
            "airspeed_kts_pilot",
            "altitude_ft_stby",
        ] {
            datarefs.set(&format!("{GAUGES}/{path}"), not_a_number);
        }
        datarefs.set("sim/flightmodel/position/hpath", not_a_number);
        let outside = "sim/cockpit2/temperature/outside_air_temp_degc";
        datarefs.set(outside, not_a_number);
        datarefs.set("sim/flightmodel/failures/onground_any", f32::NAN);
        let sensed = sensed(&datarefs);
        let (attitude, heading, air, track) = read(sensed.readings());
        let states = [
            attitude.pitch.state(),
            attitude.turn.state(),
            heading.magnetic.state(),
            air.airspeed.state(),
            air.mach.state(),
            air.outside_temperature.state(),
            air.pressure_altitude.state(),
            air.vertical_speed.state(),
            track.true_track.state(),
        ];
        assert_eq!(states, [failed; 9]);
        close(attitude.bank, -10.0);
        close(track.ground_speed, 97.192);
        let airframe = sensed.readings().airframe.unwrap().read_at(AT);
        assert_eq!(airframe.on_ground.known(), None);
    }
}

#[test]
fn a_bearing_of_360_is_north() {
    for (sent, bearing) in [(360.0, 0.0), (-0.5, 359.5), (720.0, 0.0), (0.0, 0.0)] {
        let mut datarefs = Datarefs::flying();
        datarefs.set(&format!("{GAUGES}/heading_AHARS_deg_mag_pilot"), sent);
        datarefs.set("sim/flightmodel/position/hpath", sent);
        let sensed = sensed(&datarefs);
        let (_, heading, _, track) = read(sensed.readings());
        close(heading.magnetic, bearing);
        close(track.true_track, bearing);
    }
}

#[test]
fn the_variation_is_right_on_both_sides_of_north() {
    for (truly, magnetic, east) in [(355.0, 6.5, -11.5), (4.0, 350.0, 14.0)] {
        let mut datarefs = Datarefs::flying();
        datarefs.set("sim/flightmodel/position/true_psi", truly);
        datarefs.set("sim/flightmodel/position/mag_psi", magnetic);
        let sensed = sensed(&datarefs);
        close(sensed.readings().variation.unwrap().read_at(AT).east, east);
    }
}
