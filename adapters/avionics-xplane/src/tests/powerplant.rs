// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What is told of the engines, the tanks and the batteries.

use avionics_base::readings::{
    Battery, Cylinder, Engine, Failure, Message, Range, Reading, State, Tank, UnitKind, Volts,
};
use avionics_base::time::Time;

use super::{Datarefs, close, gains, installation, to};
use crate::datarefs::all;
use crate::{
    EngineSensors, Installation, LinkError, Powerplant, Sensed, Sensors, ServoSupply, Supplies,
    Supply, XPlane,
};

const AT: Time = Time::from_micros(5_000_000);
const FAILS: &str = "sim/operation/failures/rel";
const ENGINE: &str = "sim/cockpit2/engine/indicators";

/// Everything that there is a sensor for.
fn all_sensors(cylinders: usize) -> EngineSensors {
    EngineSensors {
        speed: Range::new(0.0, 4_000.0),
        fan_speed: Range::new(0.0, 130.0),
        core_speed: Range::new(0.0, 130.0),
        manifold_pressure: Range::new(0.0, 40.0),
        turbine_temperature: Range::new(-60.0, 1_200.0),
        oil_pressure: Range::new(0.0, 200.0),
        oil_temperature: Range::new(-60.0, 200.0),
        fuel_pressure: Range::new(0.0, 100.0),
        fuel_flow: Range::new(0.0, 5_000.0),
        starter: true,
        ignition: true,
        fire: true,
        cylinders,
        exhaust: Range::new(-60.0, 1_100.0),
        head: Range::new(-60.0, 400.0),
    }
}

/// So many engines, with twice as many tanks and batteries.
fn with(engines: usize, each: EngineSensors) -> Installation {
    Installation {
        powerplant: Powerplant {
            engines,
            each,
            tanks: engines * 2,
            fuel: Range::new(0.0, 10_000.0),
            fuel_temperature: Some(to(80.0)),
            batteries: engines * 2,
        },
        pitch_trim: true,
        ..installation()
    }
}

/// X-Plane with `set` in it, asked by an aircraft like this.
fn sensed(fitted: Installation, set: &[(&str, f32)]) -> Sensed {
    let mut datarefs = Datarefs::flying();
    datarefs.1 = fitted;
    for (path, value) in set {
        datarefs.set(path, *value);
    }
    Sensors::new(fitted).sense_at(&datarefs.record(), AT)
}

fn engines(sensed: &Sensed) -> Vec<Engine> {
    read(sensed.readings().engines)
}

fn cylinders(sensed: &Sensed) -> Vec<Cylinder> {
    read(sensed.readings().cylinders)
}

fn read<T: avionics_base::readings::Told>(all: &[Message<T>]) -> Vec<T> {
    for told in all {
        assert_eq!(told.from().unit().kind, UnitKind::EngineInterface);
        assert_eq!((told.from().unit().number, told.at()), (1, AT));
    }
    all.iter().map(|told| told.read_at(AT)).collect()
}

#[test]
fn an_engine_tells_all_that_is_fitted_in_the_units_of_the_core() {
    let sensed = sensed(
        with(1, all_sensors(0)),
        &[
            (&format!("{ENGINE}/engine_speed_rpm[0]"), 2_350.0),
            (&format!("{ENGINE}/N1_percent[0]"), 88.5),
            (&format!("{ENGINE}/N2_percent[0]"), 93.25),
            (&format!("{ENGINE}/MPR_in_hg[0]"), 24.5),
            (&format!("{ENGINE}/ITT_deg_cel[0]"), 1_202.0),
            (&format!("{ENGINE}/oil_pressure_psi[0]"), 71.0),
            (&format!("{ENGINE}/oil_temperature_deg_C[0]"), 185.0),
            (&format!("{ENGINE}/fuel_pressure_psi[0]"), 25.0),
            (&format!("{ENGINE}/fuel_flow_kg_sec[0]"), 0.01),
            ("sim/cockpit2/engine/actuators/starter_hit[0]", 1.0),
            ("sim/cockpit2/annunciators/engine_fires[0]", 1.0),
            ("sim/cockpit2/controls/elevator_trim", -0.25),
        ],
    );
    let [engine] = engines(&sensed)[..] else {
        panic!("one engine");
    };
    assert_eq!(engine.engine.get(), 1);
    close(engine.speed, 2_350.0);
    close(engine.fan_speed, 88.5);
    close(engine.core_speed, 93.25);
    close(engine.manifold_pressure, 24.5);
    // Without the flags of the aircraft these two are in Fahrenheit.
    close(engine.turbine_temperature, 650.0);
    close(engine.oil_temperature, 85.0);
    close(engine.oil_pressure, 71.0);
    close(engine.fuel_pressure, 25.0);
    close(engine.fuel_flow, 79.366);
    assert_eq!(engine.starter.known(), Some(true));
    assert_eq!(engine.ignition.known(), Some(false));
    assert_eq!(engine.fire.known(), Some(true));
    let airframe = sensed.readings().airframe.unwrap().read_at(AT);
    close(airframe.pitch_trim, -0.25);
}

/// Oil in Fahrenheit without its flag, and cylinders in Celsius whatever the flags say, are as
/// measured in a flight. The rest is assumed; `temperature.rs` says which.
#[test]
fn each_temperature_is_read_in_its_unit() {
    let warm = [
        (&*format!("{ENGINE}/ITT_deg_cel[0]"), 100.0),
        (&*format!("{ENGINE}/oil_temperature_deg_C[0]"), 100.0),
        (&*format!("{ENGINE}/EGT_CYL_deg_cel[0]"), 100.0),
        (&*format!("{ENGINE}/CHT_CYL_deg_cel[0]"), 100.0),
    ];
    let hot = |flags: &[(&str, f32)]| {
        let sensed = sensed(with(1, all_sensors(1)), &[&warm[..], flags].concat());
        let (engine, cylinder) = (engines(&sensed)[0], cylinders(&sensed)[0]);
        [
            engine.turbine_temperature,
            engine.oil_temperature,
            cylinder.exhaust,
            cylinder.head,
        ]
        .map(|told| told.valid().unwrap().0.round())
    };
    assert_eq!(hot(&[]), [38.0, 38.0, 100.0, 100.0]);
    let turbine = ("sim/aircraft/engine/acf_ITT_is_C", 1.0);
    let oil = ("sim/aircraft/engine/acf_oilT_is_C", 1.0);
    assert_eq!(hot(&[turbine]), [100.0, 38.0, 100.0, 100.0]);
    assert_eq!(hot(&[oil]), [38.0, 100.0, 100.0, 100.0]);
}

#[test]
fn cylinders_tanks_and_batteries_say_which_they_are() {
    let electrical = "sim/cockpit2/electrical";
    let sensed = sensed(
        with(2, all_sensors(6)),
        &[
            // The third cylinder of the second engine.
            (&format!("{ENGINE}/EGT_CYL_deg_cel[14]"), 720.0),
            (&format!("{ENGINE}/CHT_CYL_deg_cel[14]"), 190.0),
            ("sim/cockpit2/fuel/fuel_quantity[3]", 100.0),
            ("sim/cockpit2/fuel/fuel_temp_at_fuel_tank[3]", -12.0),
            (
                &format!("{electrical}/battery_voltage_indicated_volts[1]"),
                25.5,
            ),
            (&format!("{electrical}/battery_amps[1]"), -11.0),
        ],
    );
    let all = cylinders(&sensed);
    let numbers: Vec<_> = all
        .iter()
        .map(|its| (its.engine.get(), its.cylinder.get()))
        .collect();
    let expected = (1..=2).flat_map(|engine| (1..=6).map(move |cylinder| (engine, cylinder)));
    assert!(numbers.iter().copied().eq(expected));
    close(all[8].exhaust, 720.0);
    close(all[8].head, 190.0);
    let tanks: Vec<Tank> = read(sensed.readings().tanks);
    assert!(tanks.iter().map(|tank| tank.tank.get()).eq(1..=4));
    close(tanks[3].fuel, 220.462);
    close(tanks[3].temperature, -12.0);
    let batteries: Vec<Battery> = read(sensed.readings().batteries);
    let numbers = batteries.iter().map(|battery| battery.battery.get());
    assert!(numbers.eq(1..=4));
    close(batteries[1].volts, 25.5);
    close(batteries[1].current, -11.0);
}

/// Each indicator takes its own value along and no other, of its own engine alone.
#[test]
fn an_indicator_fails_by_itself() {
    let fitted = with(2, all_sensors(1));
    for (nth, name) in [
        "RPM_ind_",
        "N1_ind",
        "N2_ind",
        "MP_ind_",
        "ITTind",
        "oilp_ind_",
        "oilt_ind_",
        "fp_ind_",
        "FF_ind",
        "EGT_ind_",
        "CHT_ind_",
    ]
    .into_iter()
    .enumerate()
    {
        let sensed = sensed(fitted, &[(&format!("{FAILS}_{name}1"), 6.0)]);
        let told = |engine: usize| {
            let (its, cylinder) = (engines(&sensed)[engine], cylinders(&sensed)[engine]);
            [
                its.speed.state(),
                its.fan_speed.state(),
                its.core_speed.state(),
                its.manifold_pressure.state(),
                its.turbine_temperature.state(),
                its.oil_pressure.state(),
                its.oil_temperature.state(),
                its.fuel_pressure.state(),
                its.fuel_flow.state(),
                cylinder.exhaust.state(),
                cylinder.head.state(),
            ]
        };
        let mut second = [State::Valid; 11];
        second[nth] = State::Failed(Failure::Told);
        assert_eq!((told(0), told(1)), ([State::Valid; 11], second), "{name}");
        assert!(sensed.readings().faults.is_empty());
    }
}

/// X-Plane has such failures for two engines alone. The third has none, and not that of another.
#[test]
fn a_third_engine_has_no_failure_of_an_indicator() {
    let speed_and_fire = EngineSensors {
        speed: Range::new(0.0, 4_000.0),
        fire: true,
        ..EngineSensors::NONE
    };
    let fitted = with(3, speed_and_fire);
    let failed = [0, 1, 2].map(|engine| format!("{FAILS}_RPM_ind_{engine}"));
    let sensed = sensed(fitted, &failed.each_ref().map(|path| (&**path, 6.0)));
    let failed = State::Failed(Failure::Told);
    let speeds = engines(&sensed).into_iter().map(|its| its.speed.state());
    assert!(speeds.eq([failed, failed, State::Valid]));
    let last = engines(&self::sensed(with(9, speed_and_fire), &[]))[8];
    assert_eq!(
        last.fire,
        Reading::no_data(),
        "nobody tells of a fire there"
    );
}

#[test]
fn the_sensors_in_the_tanks_fail_together() {
    let fails = (&*format!("{FAILS}_g_fuel"), 6.0);
    let sensed = sensed(with(1, all_sensors(0)), &[fails]);
    for tank in read(sensed.readings().tanks) {
        assert_eq!(tank.fuel.state(), State::Failed(Failure::Told));
        assert_eq!(tank.temperature.state(), State::Valid);
    }
}

#[test]
fn all_that_the_unit_hears_fails_with_it() {
    let sensed = sensed(
        with(1, all_sensors(1)),
        &[(crate::names::ENGINE_INTERFACE_FAILS, 6.0)],
    );
    let its = engines(&sensed)[0];
    let cylinder = cylinders(&sensed)[0];
    let mut states = vec![
        its.speed.state(),
        its.fan_speed.state(),
        its.core_speed.state(),
        its.manifold_pressure.state(),
        its.turbine_temperature.state(),
        its.oil_pressure.state(),
        its.oil_temperature.state(),
        its.fuel_pressure.state(),
        its.fuel_flow.state(),
        its.starter.state(),
        its.ignition.state(),
        its.fire.state(),
        cylinder.exhaust.state(),
        cylinder.head.state(),
    ];
    let readings = sensed.readings();
    for tank in read(readings.tanks) {
        states.extend([tank.fuel.state(), tank.temperature.state()]);
    }
    for battery in read(readings.batteries) {
        states.extend([battery.volts.state(), battery.current.state()]);
    }
    assert_eq!(states, [State::Failed(Failure::Told); 22]);
    let bus = readings.buses[0].read_at(AT);
    assert_eq!(bus.volts.state(), State::Valid, "another tells of it");
}

/// X-Plane has zeros for all of it.
#[test]
fn what_is_not_fitted_is_not_asked_for_and_has_no_data() {
    let bare = Installation {
        pitch_trim: false,
        ..installation()
    };
    let fitted = with(1, EngineSensors::NONE);
    let sensed = sensed(fitted, &[]);
    let engine = engines(&sensed)[0];
    assert_eq!(engine, Engine::of(engine.engine));
    let none = self::sensed(bare, &[]);
    let readings = none.readings();
    assert!(readings.engines.is_empty() && readings.tanks.is_empty());
    assert!(readings.batteries.is_empty() && readings.faults.is_empty());
    let trim = readings.airframe.unwrap().read_at(AT).pitch_trim;
    assert_eq!(trim.state(), State::NoData);
    let more = |fitted: &Installation| all(fitted).len() - all(&bare).len();
    // The trim, two tanks and two batteries in two values each, the sensor in the tanks and the
    // failure of the unit.
    assert_eq!(more(&fitted), 1 + 4 + 4 + 1 + 1);
    let only_speed = EngineSensors {
        speed: Range::new(0.0, 4_000.0),
        ..EngineSensors::NONE
    };
    assert_eq!(more(&with(1, only_speed)), 11 + 2);
}

/// The numbers stand in the text of [`Installation`] too. What is too much for one datagram, by one
/// value even, is refused at once instead of never being heard.
#[test]
fn what_is_fitted_has_to_fit_one_datagram() {
    let address = ([127, 0, 0, 1], 9).into();
    let pistons = |cylinders| EngineSensors {
        fan_speed: None,
        core_speed: None,
        turbine_temperature: None,
        ..all_sensors(cylinders)
    };
    let turbines = EngineSensors {
        manifold_pressure: None,
        ..all_sensors(0)
    };
    let twin = with(2, pistons(6));
    let mut without_thermometer = twin;
    without_thermometer.ranges.outside_temperature = None;
    let without_letters = Installation {
        letters: false,
        ..twin
    };
    let least = Volts(9.0);
    let bus = ServoSupply::Buses(Supply { buses: &[1], least });
    let moved = |fitted: Installation, supply| Installation {
        servos: Some(gains()),
        supplies: Supplies {
            servos: Some(supply),
            ..fitted.supplies
        },
        ..fitted
    };
    let heard = |fitted| Installation {
        audio: true,
        ..fitted
    };
    let without_trim = Installation {
        pitch_trim: false,
        ..with(1, pistons(4))
    };
    for (fitted, values) in [
        (with(1, pistons(4)), 147),
        (moved(with(1, pistons(4)), bus), 154),
        (moved(with(1, pistons(4)), ServoSupply::Autopilot), 156),
        (without_trim, 146),
        (moved(without_trim, bus), 154),
        (moved(without_trim, ServoSupply::Autopilot), 156),
        (moved(with(2, turbines), ServoSupply::Autopilot), 178),
        (heard(with(2, turbines)), 180),
        (
            heard(moved(with(1, all_sensors(4)), ServoSupply::Autopilot)),
            174,
        ),
        (heard(moved(with(2, turbines), bus)), 187),
        (with(1, all_sensors(4)), 154),
        (with(2, turbines), 169),
        (without_letters, 176),
        (without_thermometer, 186),
        (twin, 188),
    ] {
        let mut paths = all(&fitted);
        assert_eq!(paths.len(), values);
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), values, "each once");
        match XPlane::open(address, fitted) {
            Ok(_) => assert!(values <= 183, "{values}"),
            Err(LinkError::TooMuch { asked, most }) => {
                assert_eq!((asked, most), (values, 183));
                assert!(values > 183, "{values}");
            }
            Err(other) => panic!("{other}"),
        }
    }
    let refused = XPlane::open(address, with(8, all_sensors(12)));
    assert!(matches!(refused, Err(LinkError::TooMuch { most: 183, .. })));
}
