// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_base::readings::{Failure, Message, Quantity, Range, State, Told};
use avionics_base::step::{Events, Happening, Of};
use avionics_base::time::Time;
use glam::{DQuat, DVec3};
use sim_atmosphere::StandardAtmosphere;
use sim_avionics_bay::{
    AirData as Air, Attitude as Turned, Readings, SatelliteFix, SatelliteReceiver, ServoReport,
    Units,
};
use sim_core::{
    AirframeArticulation, SimInstant, SourceValidity, StampedReading, TICKS_PER_SECOND,
};
use sim_geo::{Geodetic, UtcTime};
use sim_gnss::{Bounds, SatelliteInView};
use sim_navaids::Listener;
use sim_rf::{OpenSea, RadarSurface, RfScene};

use super::*;

mod demand;
mod electrics;
mod equipment;
mod flight;
mod hands;
mod in_view;
mod lamps;
mod outlook;
mod powerplant;
mod radios;
mod satellites;
mod standby;
mod state;
mod transponder;
mod variation;
mod yoke;

fn range<Q: Quantity>(least: f64, greatest: f64) -> Range<Q> {
    Range::new(least, greatest).expect("a range")
}

fn ranges() -> Ranges {
    Ranges {
        side_force: range(-6.0, 6.0),
        load_factor: range(-10.0, 10.0),
        turn: range(-200.0, 200.0),
        airspeed: range(0.0, 450.0),
        mach: range(0.0, 1.0),
        pressure_altitude: range(-2_000.0, 60_000.0),
        vertical_speed: range(-20_000.0, 20_000.0),
        outside_temperature: range(-90.0, 70.0),
        height_above_sea: range(-2_000.0, 60_000.0),
        ground_speed: range(0.0, 1_000.0),
    }
}

/// The instant `millis` after the start, on the clock of the simulator.
fn sim(millis: u64) -> SimInstant {
    SimInstant::from_ticks_u128(u128::from(TICKS_PER_SECOND) / 1_000 * u128::from(millis))
}

/// The same instant on that of the avionics.
fn ours(millis: u64) -> Time {
    Time::from_micros(millis * 1_000)
}

fn at<T>(millis: u64, value: T) -> Option<StampedReading<T>> {
    Some(StampedReading::new(
        value,
        sim(millis),
        SourceValidity::Valid,
    ))
}

/// An aircraft of which each test sets what it is about.
struct World {
    now: u64,
    place: Geodetic,
    velocity: DVec3,
    ground: &'static dyn RadarSurface,
    attitudes: Vec<Option<StampedReading<Turned>>>,
    air: Vec<Option<StampedReading<Air>>>,
    fixes: Vec<Option<SatelliteFix>>,
    /// How far the scenery says that the sea stands over the ellipsoid, metres.
    scenery_geoid_m: f64,
    /// What each receiver has over its horizon; one that is not named has nothing there.
    in_view: Vec<Vec<SatelliteInView>>,
    airframe: AirframeArticulation,
    airframe_at: u64,
    servos: ServoReport,
    signals_at: Option<u64>,
}

impl World {
    fn new() -> Self {
        Self {
            now: 1_000,
            place: Geodetic::from_degrees(60.0, -30.0, 1_000.0),
            velocity: DVec3::ZERO,
            ground: &OpenSea,
            attitudes: Vec::new(),
            air: Vec::new(),
            fixes: Vec::new(),
            scenery_geoid_m: 60.0,
            in_view: Vec::new(),
            airframe: AirframeArticulation::default(),
            airframe_at: 990,
            servos: ServoReport::default(),
            signals_at: None,
        }
    }

    fn sensors(&self) -> Sensors {
        let units = Units {
            air: 2,
            ..Units::default()
        };
        Sensors::new(units, ranges())
    }

    fn step(&self, sensors: &mut Sensors) -> Sensed {
        let in_view = self.in_view.iter().map(Vec::as_slice);
        let in_view = in_view.chain(std::iter::repeat(&[][..]));
        let receivers: Vec<_> = (self.fixes.iter().copied().zip(in_view))
            .map(|(fix, satellites)| SatelliteReceiver { fix, satellites })
            .collect();
        let readings = Readings {
            now: sim(self.now),
            receivers: &receivers,
            attitudes: &self.attitudes,
            air: &self.air,
            standby: &[],
            airframe: &self.airframe,
            airframe_at: sim(self.airframe_at),
            antenna: Listener {
                at: sim(self.now),
                position: self.place,
                velocity_ecef_m_s: self.velocity,
                geoid_m: self.scenery_geoid_m,
                heading_rad: 0.0,
                pitch_rad: 0.0,
                roll_rad: 0.0,
                runway: None,
            },
            around: RfScene {
                air: &StandardAtmosphere,
                surface: self.ground,
                emitters: &[],
                utc: UtcTime::from_unix_seconds(0.0),
            },
            traffic: &[],
            weather: &StandardAtmosphere,
            sky: UtcTime::from_unix_seconds(0.0),
            servos: self.servos,
            signals: &[],
            signals_at: self.signals_at.map(sim),
        };
        sensors.sense(&readings).clone()
    }

    fn said(&self) -> Sensed {
        self.step(&mut self.sensors())
    }
}

/// The body of a message, read when it was measured.
fn body<T: Told>(message: &Message<T>) -> T {
    message.read_at(message.at())
}

fn close(value: Option<f64>, wanted: f64, by: f64) {
    let value = value.expect("a valid value");
    assert!((value - wanted).abs() <= by, "{value} is not {wanted}");
}

const BEYOND: State = State::Failed(Failure::OutOfRange);

#[test]
fn a_unit_that_gives_nothing_says_nothing() {
    let mut world = World::new();
    world.attitudes = vec![None];
    world.air = vec![None];
    world.fixes = vec![None];
    let said = world.said();
    let airframe = said.airframe;
    assert!(airframe.is_some());
    let alone = Sensed {
        airframe,
        ..Sensed::default()
    };
    assert_eq!(said, alone);
}

#[test]
fn an_instant_of_the_simulator_is_the_same_instant_here() {
    for millis in [0, 1, 20, 3_600_000] {
        assert_eq!(instant(sim(millis)), ours(millis));
    }
    let end = SimInstant::from_ticks_u128(u128::MAX);
    assert_eq!(instant(end), Time::from_micros(u64::MAX / 1_000));
}

/// An aircraft whose two units of each kind measure at `millis`, as far as they are `heard`.
fn sound(millis: u64, heard: [bool; 2]) -> World {
    let turned = Turned {
        body_to_level: DQuat::IDENTITY,
        rates_body_rad_s: DVec3::ZERO,
        specific_force_m_s2: None,
    };
    let air = Air {
        static_pa: Some(90_000.0),
        impact_pa: Some(1_000.0),
        temperature_k: None,
    };
    let mut world = World::new();
    world.now = millis;
    world.attitudes = heard
        .map(|heard| at(millis, turned).filter(|_| heard))
        .to_vec();
    world.air = heard
        .map(|heard| at(millis, air).filter(|_| heard))
        .to_vec();
    world
}

#[test]
fn a_unit_that_falls_silent_keeps_its_last_message_and_its_place() {
    let mut sensors = World::new().sensors();
    // The second units are heard first, and stand behind the first ones all the same.
    sound(1_000, [false, true]).step(&mut sensors);
    let said = sound(1_020, [true, false]).step(&mut sensors);
    let readings = said.readings();
    let said_at = |unit: &Message<_>| (unit.from().unit().number, unit.at());
    let wanted = [(1, ours(1_020)), (2, ours(1_000))];
    let air: Vec<_> = readings.air.iter().map(said_at).collect();
    assert_eq!(air, wanted);
    let lies = readings.attitude.iter().map(Message::at);
    let headings = readings.heading.iter().map(Message::at);
    let instants = wanted.map(|(_, at)| at);
    assert!(lies.eq(instants) && headings.eq(instants));
}

#[test]
fn what_was_said_before_a_rewind_is_forgotten_when_the_event_comes() {
    let (mut events, mut sensors) = (Events::new(), World::new().sensors());
    sound(9_000, [true; 2]).step(&mut sensors);
    let silent = sound(2_000, [false; 2]);
    sensors.hear(&events.happen(ours(2_000), Of::Deck, Happening::ClockSet));
    assert_eq!(silent.step(&mut sensors).air.len(), 2, "no rewind");
    sensors.hear(&events.happen(ours(2_000), Of::Deck, Happening::Rewind));
    let said = silent.step(&mut sensors);
    assert!(said.air.is_empty() && said.attitude.is_empty() && said.heading.is_empty());
}

#[test]
fn a_run_after_a_rewind_equals_one_that_begins_there() {
    let (mut events, start) = (Events::new(), World::new().sensors());
    let run = |sensors: &mut Sensors| {
        for millis in [100, 120, 140] {
            sound(millis, [true; 2]).step(sensors);
        }
    };
    let (mut first, mut again) = (start.clone(), start);
    run(&mut first);
    sound(9_000, [true; 2]).step(&mut again);
    assert_ne!(again, first);
    again.hear(&events.happen(ours(100), Of::Deck, Happening::Rewind));
    run(&mut again);
    assert_eq!(again, first);

    let (mut other, mut same) = (first.clone(), first.clone());
    let mut lower = sound(160, [true, false]);
    for air in lower.air.iter_mut().flatten() {
        air.value.static_pa = Some(90_010.0);
    }
    lower.step(&mut other);
    sound(160, [true, false]).step(&mut same);
    assert_ne!(other, same);
}

/// No value that is no number is kept, or sensors would not equal themselves.
#[test]
fn sensors_equal_their_copy_after_a_value_that_is_no_number() {
    let mut sensors = World::new().sensors();
    let mut world = sound(100, [true; 2]);
    let mut broken = |millis| {
        world.now = millis;
        for air in world.air.iter_mut().flatten() {
            air.timestamp = sim(millis);
            air.value = Air {
                static_pa: Some(f64::NAN),
                impact_pa: Some(f64::NAN),
                temperature_k: Some(f64::NAN),
            };
        }
        for lie in world.attitudes.iter_mut().flatten() {
            lie.timestamp = sim(millis);
            lie.value.body_to_level = DQuat::from_xyzw(f64::NAN, 0.0, 0.0, 1.0);
            lie.value.specific_force_m_s2 = Some(DVec3::NAN);
        }
        world.step(&mut sensors);
        assert_eq!(sensors, sensors.clone());
    };
    broken(100);
    broken(120);
}
