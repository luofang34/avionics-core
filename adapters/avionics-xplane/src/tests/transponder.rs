// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the transponder says.

use avionics_base::readings::{Failure, State, Transponder, UnitKind, Volts};
use avionics_base::time::Time;
use avionics_base::transponder::{Code, Mode, Working};

use super::{Datarefs, installation};
use crate::datarefs::all;
use crate::{Installation, Sensors, Supplies, Supply};

const AT: Time = Time::from_micros(5_000_000);
const CODE: &str = "sim/cockpit2/radios/actuators/transponder_code";
const MODE: &str = "sim/cockpit2/radios/actuators/transponder_mode";
const LIGHT: &str = "sim/cockpit/radios/transponder_light";
const IDENTIFIES: &str = "sim/cockpit2/radios/indicators/transponder_id";
const FAILS: &str = "sim/operation/failures/rel_xpndr";

/// What it says when these datarefs are `set`, with the code 4521 and the altitude chosen before.
fn says(set: &[(&str, f32)]) -> Transponder {
    says_with(installation(), set)
}

fn says_with(fitted: Installation, set: &[(&str, f32)]) -> Transponder {
    let mut datarefs = Datarefs::flying();
    datarefs.1 = fitted;
    for (path, value) in [(CODE, 4_521.0), (MODE, 3.0)].iter().chain(set) {
        datarefs.set(path, *value);
    }
    let sensed = Sensors::new(fitted).sense_at(&datarefs.record(), AT);
    let [transponder] = sensed.readings().transponders else {
        panic!("one is fitted");
    };
    let unit = transponder.from().unit();
    assert_eq!((unit.kind, unit.number), (UnitKind::Transponder, 1));
    transponder.read_at(AT)
}

fn states(says: &Transponder) -> [State; 7] {
    [
        says.code.state(),
        says.mode.state(),
        says.working.state(),
        says.replying.state(),
        says.identifying.state(),
        says.is_on.state(),
        says.testing.state(),
    ]
}

#[test]
fn its_code_is_four_digits_up_to_seven() {
    for (number, code) in [
        (4_521.0, Some(0o4521)),
        (1_200.0, Some(0o1200)),
        (21.0, Some(0o0021)),
        (0.0, Some(0)),
        (7_777.0, Some(0o7777)),
        (1_280.0, None),
        (9.0, None),
        (10_000.0, None),
        (-1.0, None),
        (1_200.5, None),
        (f32::NAN, None),
    ] {
        let says = says(&[(CODE, number)]);
        assert_eq!(says.code.known(), code.and_then(Code::new), "{number}");
        assert_eq!(says.mode.known(), Some(Mode::Altitude), "{number}");
    }
}

#[test]
fn what_is_chosen_and_what_it_does_come_from_one_number() {
    for (number, mode, working) in [
        (1.0, Mode::Standby, Working::Standby),
        (2.0, Mode::On, Working::On),
        (3.0, Mode::Altitude, Working::Altitude),
        (5.0, Mode::Altitude, Working::Ground),
        (6.0, Mode::Altitude, Working::Altitude),
        (7.0, Mode::Altitude, Working::Altitude),
    ] {
        let says = says(&[(MODE, number)]);
        assert_eq!(says.mode.known(), Some(mode), "{number}");
        assert_eq!(says.working.known(), Some(working), "{number}");
    }
}

#[test]
fn one_that_is_off_or_being_tested_says_so_separately_from_missing_data() {
    let off = says(&[(MODE, 0.0), (LIGHT, 1.0), (IDENTIFIES, 1.0)]);
    assert_eq!(off.is_on.known(), Some(false));
    assert_eq!(off.testing.known(), Some(false));
    assert_eq!(off.code.known(), Code::new(0o4521));
    assert_eq!(off.mode.state(), State::NoData);
    assert_eq!(off.working.state(), State::NoData);
    assert_eq!(off.replying.known(), Some(false));
    assert_eq!(off.identifying.known(), Some(false));

    let test = says(&[(MODE, 4.0), (LIGHT, 1.0), (IDENTIFIES, 1.0)]);
    assert_eq!(test.is_on.known(), Some(true));
    assert_eq!(test.testing.known(), Some(true));
    assert_eq!(test.code.known(), Code::new(0o4521));
    assert_eq!(test.mode.state(), State::NoData);
    assert_eq!(test.working.state(), State::NoData);
    assert_eq!(test.replying.known(), Some(true));
    assert_eq!(test.identifying.known(), Some(true));

    for number in [8.0, 2.5, f32::NAN] {
        let says = says(&[(MODE, number), (LIGHT, 1.0)]);
        assert_eq!(states(&says), [State::NoData; 7], "{number}");
    }
}

#[test]
fn it_says_when_it_answers_and_when_it_identifies() {
    let both = |set: &[(&str, f32)]| {
        let says = says(set);
        [says.replying.known(), says.identifying.known()]
    };
    assert_eq!(both(&[]), [Some(false), Some(false)]);
    assert_eq!(both(&[(LIGHT, 1.0)]), [Some(true), Some(false)]);
    assert_eq!(both(&[(IDENTIFIES, 1.0)]), [Some(false), Some(true)]);
}

#[test]
fn one_that_has_failed_says_so_of_all() {
    let failed = [State::Failed(Failure::Told); 7];
    assert_eq!(states(&says(&[(FAILS, 6.0)])), failed);
    assert_eq!(states(&says(&[(FAILS, 2.0)])), [State::Valid; 7]);
}

#[test]
fn without_power_it_says_nothing_and_has_not_failed() {
    let least = Volts(9.0);
    let fitted = Installation {
        supplies: Supplies {
            transponder: Some(Supply { buses: &[2], least }),
            ..Supplies::UNSAID
        },
        ..installation()
    };
    let with = |volts| {
        let volts = ("sim/cockpit2/electrical/bus_volts[1]", volts);
        states(&says_with(fitted, &[volts, (FAILS, 6.0)]))
    };
    assert_eq!(with(8.9), [State::NoData; 7]);
    assert_eq!(with(9.0), [State::Failed(Failure::Told); 7]);
}

#[test]
fn one_that_is_not_fitted_is_not_asked_for() {
    let without = Installation {
        transponder: false,
        ..installation()
    };
    let asked = all(&installation());
    for path in [CODE, MODE, LIGHT, IDENTIFIES, FAILS] {
        assert!(asked.iter().any(|asked| asked == path), "{path}");
        assert!(all(&without).iter().all(|asked| asked != path), "{path}");
    }
    let mut datarefs = Datarefs::flying();
    datarefs.1 = without;
    let sensed = Sensors::new(without).sense_at(&datarefs.record(), AT);
    assert!(sensed.readings().transponders.is_empty());
}
