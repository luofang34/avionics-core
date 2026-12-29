// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use std::num::NonZeroU8;

use avionics_base::readings::{Engine, Reading, State, UnitKind};
use sim_core::EngineReadout;
use sim_core::analog::auxiliary::EngineSources;

use super::*;

/// Everything that the simulator can tell of an engine, and two tanks.
fn all(engines: usize) -> Powerplant {
    Powerplant {
        engines,
        each: EngineSensors {
            speed: Some(range(0.0, 4_000.0)),
            fan_speed: Some(range(0.0, 130.0)),
            core_speed: Some(range(0.0, 130.0)),
            manifold_pressure: Some(range(0.0, 60.0)),
            turbine_temperature: Some(range(-60.0, 1_200.0)),
            oil_pressure: Some(range(0.0, 200.0)),
            oil_temperature: Some(range(-60.0, 200.0)),
            fuel_flow: Some(range(0.0, 3_000.0)),
            starter: true,
            cylinder: NonZeroU8::new(3),
            exhaust: Some(range(-60.0, 1_100.0)),
            head: Some(range(-60.0, 400.0)),
        },
        tanks: 2,
        fuel: Some(range(0.0, 400.0)),
    }
}

/// An engine with another figure in each place.
const RUNS: EngineReadout = EngineReadout {
    sources: EngineSources {
        rpm: true,
        egt: true,
        flow: true,
        pressure: true,
        temperature: true,
    },
    running: true,
    rpm: 2_400.0,
    manifold_pressure_pa: 84_659.725,
    fuel_flow_gph: 9.0,
    egt_deg_f: 1_400.0,
    cht_deg_f: 392.0,
    oil_temp_deg_f: 185.0,
    oil_pressure_psi: 71.0,
    power_hp: 111.0,
    itt_deg_c: 640.0,
    n1_pct: 81.0,
    n2_pct: 92.0,
    torque_ft_lb: 222.0,
};

fn world() -> World {
    let mut world = World::new();
    world.airframe.gauges.engines = [RUNS; 4];
    world.airframe.gauges.fuel_lb_per_gal = 6.7;
    world.airframe.gauges.fuel_tanks_lbs = [Some(120.0), Some(90.0), Some(7.0), None, None];
    world.airframe.starter_engaged = true;
    world
}

fn said(world: &World, fitted: Powerplant) -> Sensed {
    world.step(&mut world.sensors().with_powerplant(fitted))
}

fn engines(said: &Sensed) -> Vec<Engine> {
    said.readings().engines.iter().map(body).collect()
}

#[test]
fn each_gauge_goes_to_its_own_place_in_the_unit_of_that_place() {
    let said = said(&world(), all(1));
    let readings = said.readings();
    let [message] = readings.engines else {
        panic!("one engine, not {:?}", readings.engines);
    };
    assert_eq!(message.at(), ours(990));
    let from = message.from().unit();
    assert_eq!((from.kind, from.number), (UnitKind::EngineInterface, 1));
    let engine = body(message);
    assert_eq!(engine.engine.get(), 1);
    close(engine.speed.valid().map(|it| it.0), 2_400.0, 0.0);
    close(engine.manifold_pressure.valid().map(|it| it.0), 25.0, 1e-6);
    // Nine gallons of a fuel of 6.7 pounds.
    close(engine.fuel_flow.valid().map(|it| it.0), 60.3, 1e-9);
    close(engine.oil_temperature.valid().map(|it| it.0), 85.0, 1e-9);
    close(engine.oil_pressure.valid().map(|it| it.0), 71.0, 0.0);
    close(
        engine.turbine_temperature.valid().map(|it| it.0),
        640.0,
        0.0,
    );
    close(engine.fan_speed.valid().map(|it| it.0), 81.0, 0.0);
    close(engine.core_speed.valid().map(|it| it.0), 92.0, 0.0);
    assert_eq!(engine.starter.known(), Some(true));

    let cylinders: Vec<_> = readings.cylinders.iter().map(body).collect();
    let [cylinder] = cylinders.as_slice() else {
        panic!("one cylinder, not {cylinders:?}");
    };
    assert_eq!((cylinder.engine.get(), cylinder.cylinder.get()), (1, 3));
    close(cylinder.exhaust.valid().map(|it| it.0), 760.0, 1e-9);
    close(cylinder.head.valid().map(|it| it.0), 200.0, 1e-9);

    let tanks: Vec<_> = readings.tanks.iter().map(body).collect();
    let fuel = tanks
        .iter()
        .map(|tank| (tank.tank.get(), tank.fuel.valid().map(|it| it.0)));
    assert!(fuel.eq([(1, Some(120.0)), (2, Some(90.0))]));
}

#[test]
fn what_the_simulator_does_not_measure_has_no_data() {
    let said = said(&world(), all(1));
    for engine in engines(&said) {
        assert_eq!(engine.fuel_pressure, Reading::no_data());
        assert_eq!(engine.ignition, Reading::no_data());
        assert_eq!(engine.fire, Reading::no_data());
    }
    let readings = said.readings();
    let mut tanks = readings.tanks.iter().map(body);
    assert!(tanks.all(|tank| tank.temperature == Reading::no_data()));
    assert!(readings.batteries.is_empty() && readings.faults.is_empty());
}

#[test]
fn what_is_not_fitted_has_no_data_although_the_simulator_has_a_figure() {
    let world = world();
    let bare = Powerplant {
        engines: 1,
        tanks: 1,
        ..Powerplant::NONE
    };
    let said = said(&world, bare);
    assert_eq!(engines(&said), [Engine::of(NonZeroU8::MIN)]);
    let readings = said.readings();
    assert!(readings.cylinders.is_empty());
    let fuel: Vec<_> = readings.tanks.iter().map(|tank| body(tank).fuel).collect();
    assert_eq!(fuel, [Reading::no_data()]);
    // Without the unit nothing is said at all.
    let readings = world.said();
    let readings = readings.readings();
    assert!(readings.engines.is_empty() && readings.tanks.is_empty());
}

/// Which of the five the deck still hears of the first engine, of which there is no data otherwise: speed,
/// exhaust, flow, pressure and temperature of the oil. The second engine has them all.
fn heard(sources: EngineSources) -> [bool; 5] {
    let mut world = world();
    world.airframe.gauges.engine_count = 2;
    world.airframe.gauges.engines[0].sources = sources;
    let said = said(&world, all(2));
    let cylinders: Vec<_> = said.readings().cylinders.iter().map(body).collect();
    let both = engines(&said).into_iter().zip(cylinders);
    let told = both.map(|(engine, cylinder)| {
        // The simulator does not say of these whether they stand in for something.
        assert!(engine.manifold_pressure.valid().is_some());
        assert!(engine.turbine_temperature.valid().is_some());
        assert!(cylinder.head.valid().is_some());
        [
            engine.speed.state(),
            cylinder.exhaust.state(),
            engine.fuel_flow.state(),
            engine.oil_pressure.state(),
            engine.oil_temperature.state(),
        ]
    });
    let [first, second] = told.collect::<Vec<_>>().try_into().unwrap();
    assert_eq!(second, [State::Valid; 5]);
    first.map(|state| {
        assert!(matches!(state, State::Valid | State::NoData), "{state:?}");
        state == State::Valid
    })
}

/// An oil pressure of zero that the simulator puts where its aircraft has none would be a warning.
#[test]
fn a_figure_that_only_stands_in_for_a_gauge_is_no_data() {
    assert_eq!(heard(RUNS.sources), [true; 5]);
    let without = [
        (|all: &mut EngineSources| all.rpm = false) as fn(&mut EngineSources),
        |all| all.egt = false,
        |all| all.flow = false,
        |all| all.pressure = false,
        |all| all.temperature = false,
    ];
    for (which, take_out) in without.into_iter().enumerate() {
        let mut sources = RUNS.sources;
        take_out(&mut sources);
        let mut expected = [true; 5];
        expected[which] = false;
        assert_eq!(heard(sources), expected);
    }
}

#[test]
fn an_engine_or_a_tank_that_is_not_there_is_not_made_up() {
    let mut world = world();
    let fitted = Powerplant { tanks: 6, ..all(2) };
    let numbers = |said: &Sensed| -> Vec<u8> {
        let engines = engines(said);
        engines.iter().map(|engine| engine.engine.get()).collect()
    };
    // The simulator repeats a single engine in the second place.
    let one = said(&world, fitted);
    assert_eq!(numbers(&one), [1, 2]);
    assert_eq!(engines(&one).last().unwrap().speed, Reading::no_data());
    let second = body(one.readings().cylinders.last().unwrap());
    assert_eq!(
        (second.exhaust, second.head),
        (Reading::no_data(), Reading::no_data())
    );
    let tanks = one.readings().tanks;
    let tanks: Vec<_> = tanks
        .iter()
        .map(|tank| body(tank).fuel.valid().map(|it| it.0))
        .collect();
    assert_eq!(
        tanks,
        [Some(120.0), Some(90.0), Some(7.0), None, None, None]
    );

    world.airframe.gauges.engine_count = 2;
    world.airframe.gauges.engines[1].rpm = 1_000.0;
    let two = engines(&said(&world, fitted));
    let speeds: Vec<_> = two
        .iter()
        .map(|it| it.speed.valid().map(|it| it.0))
        .collect();
    assert_eq!(speeds, [Some(2_400.0), Some(1_000.0)]);
    // It tells of the starter of the first engine only.
    let starters: Vec<_> = two.iter().map(|it| it.starter.known()).collect();
    assert_eq!(starters, [Some(true), None]);
}

#[test]
fn a_figure_that_cannot_be_true_has_failed() {
    let mut world = world();
    let [engine, ..] = &mut world.airframe.gauges.engines;
    (engine.rpm, engine.oil_pressure_psi) = (5_000.0, -1.0);
    engine.cht_deg_f = f64::NAN;
    world.airframe.gauges.fuel_tanks_lbs = [Some(f64::INFINITY); 5];
    let said = said(&world, all(1));
    let engine = engines(&said).remove(0);
    assert_eq!(
        (engine.speed.state(), engine.oil_pressure.state()),
        (BEYOND, BEYOND)
    );
    let readings = said.readings();
    let head = body(readings.cylinders.first().unwrap()).head;
    let fuel = body(readings.tanks.first().unwrap()).fuel;
    assert!(matches!(head.state(), State::Failed(_)));
    assert!(matches!(fuel.state(), State::Failed(_)));
}
