// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the servos say.

use avionics_base::readings::{Axis, Failure, Servo, State, Volts};
use avionics_base::step::{Events, Pacer};
use avionics_base::time::Time;

use crate::datarefs::all;
use crate::tests::{Datarefs, close, installation, with_servos};
use crate::{Installation, Sensed, Sensors, ServoSupply, Supplies, Supply};

const AT: Time = Time::from_micros(5_000_000);
const POWER: &str = "sim/cockpit2/autopilot/autopilot_has_power";
const OVERRIDE: &str = "sim/operation/override/override_autopilot";
const ROLL: &str = "sim/joystick/servo_roll_ratio";
const PITCH: &str = "sim/joystick/servo_pitch_ratio";
const TRIM: &str = "sim/cockpit2/controls/elevator_trim";
const FAILS: &str = "sim/operation/failures";

const AXES: [Axis; 3] = [Axis::Roll, Axis::Pitch, Axis::PitchTrim];
const TOLD: State = State::Failed(Failure::Told);

/// X-Plane with servos and `values`.
fn datarefs(values: &[(&str, f32)]) -> Datarefs {
    let mut datarefs = Datarefs::flying();
    datarefs.1 = with_servos();
    for (path, value) in values {
        datarefs.set(path, *value);
    }
    datarefs
}

fn says(sensed: &Sensed, axis: Axis, at: Time) -> Servo {
    sensed.readings().servo(axis).unwrap().read_at(at)
}

/// Whether the three are ready.
fn ready(values: &[(&str, f32)]) -> [State; 3] {
    let sensed = Sensors::new(with_servos()).sense_at(&datarefs(values).record(), AT);
    AXES.map(|axis| {
        let servo = says(&sensed, axis, AT);
        assert_ne!(servo.is_ready.known(), Some(false), "it says nothing then");
        servo.is_ready.state()
    })
}

/// X-Plane sends zero for what it does not have. One that has no such power would look as if it had
/// none now, and either way it is not known that a servo could engage.
#[test]
fn servos_are_ready_with_power_and_say_nothing_without() {
    assert_eq!(ready(&[(POWER, 1.0)]), [State::Valid; 3]);
    for without in [&[][..], &[(POWER, 0.0)], &[(POWER, f32::NAN)]] {
        assert_eq!(ready(without), [State::NoData; 3], "{without:?}");
    }
}

#[test]
fn a_failure_is_told_by_the_servos_that_it_stops() {
    let [one, all] = [State::Valid, TOLD];
    for (fails, expected) in [
        ("rel_otto", [all; 3]),
        ("rel_auto_servos", [all; 3]),
        ("rel_servo_ailn", [TOLD, one, one]),
        ("rel_servo_elev", [one, TOLD, one]),
        ("rel_trim_elv", [one, one, TOLD]),
        ("rel_servo_rudd", [one; 3]),
    ] {
        let fails = format!("{FAILS}/{fails}");
        assert_eq!(ready(&[(POWER, 1.0), (&fails, 6.0)]), expected, "{fails}");
        // It may come after so many hours, and is not there yet.
        assert_eq!(ready(&[(POWER, 1.0), (&fails, 2.0)]), [one; 3], "{fails}");
    }
}

/// X-Plane counts the failure of the computer as no power. The crew is to hear of the failure.
#[test]
fn a_computer_that_has_failed_is_told_without_power_too() {
    let computer = format!("{FAILS}/rel_otto");
    assert_eq!(ready(&[(&computer, 6.0)]), [TOLD; 3]);
    let servos = format!("{FAILS}/rel_auto_servos");
    assert_eq!(ready(&[(&servos, 6.0)]), [State::NoData; 3]);
}

#[test]
fn servos_that_are_not_fitted_are_not_asked_for_and_say_nothing() {
    let mut datarefs = datarefs(&[(POWER, 1.0), (TRIM, 0.25)]);
    let sensed = Sensors::new(with_servos()).sense_at(&datarefs.record(), AT);
    assert_eq!(sensed.readings().servos.len(), 3);
    assert_eq!(
        sensed.readings().servo(Axis::Yaw),
        None,
        "nobody moves the rudder"
    );
    // The trim is read for its motor. That the airframe does not tell it stays so.
    let trim = |sensed: &Sensed| {
        let airframe = sensed.readings().airframe.unwrap();
        airframe.read_at(AT).pitch_trim
    };
    assert_eq!(trim(&sensed).state(), State::NoData);
    let fitted = Installation {
        pitch_trim: true,
        ..with_servos()
    };
    datarefs.1 = fitted;
    let sensed = Sensors::new(fitted).sense_at(&datarefs.record(), AT);
    close(trim(&sensed), 0.25);

    datarefs.1 = installation();
    let without = Sensors::new(installation()).sense_at(&datarefs.record(), AT);
    assert_eq!(without.readings().servos, []);
    assert_eq!(all(&with_servos()).len() - all(&installation()).len(), 10);
    let supplies = with_servos().supplies;
    let only_said = Installation {
        supplies,
        ..installation()
    };
    assert_eq!(all(&only_said), all(&installation()));
}

/// The aircraft may have no other autopilot, and an X-Plane before version 12 tells of no power for one.
#[test]
fn servos_that_hang_on_buses_go_by_them_alone() {
    let least = Volts(9.0);
    let supply = Supply {
        buses: &[1, 3],
        least,
    };
    let fitted = Installation {
        supplies: Supplies {
            servos: Some(ServoSupply::Buses(supply)),
            ..Supplies::UNSAID
        },
        ..with_servos()
    };
    let ready = |volts: [f32; 3], fails: &str| {
        let mut datarefs = datarefs(&[(POWER, 0.0), (&format!("{FAILS}/{fails}"), 6.0)]);
        datarefs.1 = fitted;
        for (bus, volts) in volts.into_iter().enumerate() {
            datarefs.set(&format!("sim/cockpit2/electrical/bus_volts[{bus}]"), volts);
        }
        let sensed = Sensors::new(fitted).sense_at(&datarefs.record(), AT);
        AXES.map(|axis| says(&sensed, axis, AT).is_ready.state())
    };
    let [works, silent] = [[State::Valid; 3], [State::NoData; 3]];
    assert_eq!(ready([28.0; 3], "rel_otto"), works, "another's computer");
    assert_eq!(ready([0.0, 0.0, 9.0], "rel_otto"), works, "one is enough");
    assert_eq!(ready([8.9, 28.0, 8.9], "rel_otto"), silent);
    assert_eq!(ready([28.0; 3], "rel_auto_servos"), [TOLD; 3]);
    assert_eq!(ready([0.0; 3], "rel_auto_servos"), silent);
    let asked = all(&fitted);
    for not_asked in [POWER, "sim/operation/failures/rel_otto"] {
        assert!(!asked.iter().any(|path| path == not_asked), "{not_asked}");
    }
}

/// As every other unit.
#[test]
fn servos_of_which_the_deck_says_no_supply_have_power_always() {
    let fitted = Installation {
        supplies: Supplies::UNSAID,
        ..with_servos()
    };
    let mut datarefs = datarefs(&[(POWER, 0.0)]);
    datarefs.1 = fitted;
    let sensed = Sensors::new(fitted).sense_at(&datarefs.record(), AT);
    let ready = AXES.map(|axis| says(&sensed, axis, AT).is_ready.state());
    assert_eq!(ready, [State::Valid; 3]);
    assert_eq!(all(&fitted).len() - all(&installation()).len(), 8);
}

/// The most that a servo holds is 0.6 of its control in this aircraft.
#[test]
fn the_effort_is_what_the_servos_hold_for_long() {
    let holds = [(POWER, 1.0), (OVERRIDE, 1.0), (ROLL, -0.3), (PITCH, 0.6)];
    let mut sensors = Sensors::new(with_servos());
    let mut after = |values: &[(&str, f32)], millis: u64| {
        let at = Time::from_micros(5_000_000 + millis * 1_000);
        let sensed = sensors.sense_at(&datarefs(values).record(), at);
        AXES.map(|axis| says(&sensed, axis, at).effort)
    };
    let [roll, pitch, trim] = after(&holds, 0);
    close(roll, 0.0);
    close(pitch, 0.0);
    assert_eq!(trim.state(), State::NoData, "X-Plane does not tell");
    let [roll, pitch, _] = after(&holds, 150);
    close(roll, -0.05);
    close(pitch, 0.1);
    let [roll, pitch, _] = after(&holds, 9_000);
    close(roll, -0.5);
    close(pitch, 1.0);

    // Nobody has them now, whatever they stand at, and they begin anew afterwards.
    let let_go = [(POWER, 1.0), (ROLL, -0.3), (PITCH, 0.6)];
    for effort in after(&let_go, 9_020) {
        assert_eq!(effort.state(), State::NoData);
    }
    let [roll, ..] = after(&holds, 9_040);
    assert!(roll.valid().unwrap().0.abs() < 0.01, "{roll:?}");
    let odd = [
        (POWER, 1.0),
        (OVERRIDE, 1.0),
        (ROLL, f32::NAN),
        (PITCH, 0.6),
    ];
    let [roll, pitch, _] = after(&odd, 20_000);
    assert_eq!(roll.state(), State::NoData);
    close(pitch, 1.0);
}

/// The servos hold something in the first record of it already.
#[test]
fn in_another_flight_the_effort_begins_anew() {
    let mut pacer = Pacer::new(0);
    let mut sensors = Sensors::new(with_servos());
    let mut effort = |clock_s: f32, is_set: bool| {
        let clock = "sim/time/total_flight_time_sec";
        let holds = [(POWER, 1.0), (OVERRIDE, 1.0), (ROLL, 0.3), (clock, clock_s)];
        let record = datarefs(&holds).record();
        if is_set {
            let _set = pacer.set_clock(record.clock().unwrap(), &mut Events::new());
        }
        let sensed = sensors.sense(&record, &pacer).unwrap();
        let at = sensed.readings().servo(Axis::Roll).unwrap().at();
        says(&sensed, Axis::Roll, at).effort
    };
    close(effort(100.0, true), 0.0);
    close(effort(109.0, false), 0.5);
    close(effort(0.5, true), 0.0);
}
