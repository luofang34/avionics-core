// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the transponder says, and what a deck asks of it.

use avionics_base::readings::{Failure, Reading, Transponder, Unit, UnitKind};
use avionics_base::transponder::{Code, Mode, Squawk, Working};

use super::tuning::Both;
use super::*;
use crate::simulator::{Event, NotSent};
use crate::{LATE, SquawkError};

const TOLD: State = State::Failed(Failure::Told);
const ONE: Unit = Unit {
    kind: UnitKind::Transponder,
    number: 1,
};

fn code(digits: [u8; 4]) -> Option<Code> {
    Some(Code::from_digits(digits).unwrap())
}

fn says(change: impl FnOnce(&mut StandIn)) -> Transponder {
    let sensed = sensed(installation(), change);
    let told = sensed.readings().transponders;
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].from().unit(), ONE);
    told[0].read_at(AT)
}

#[test]
fn it_says_its_code_and_its_mode() {
    let told = says(|_| {});
    assert_eq!(told.code.known(), Some(Code::VISUAL));
    assert_eq!(told.mode.known(), Some(Mode::Altitude));
    assert_eq!(told.working.known(), Some(Working::Altitude));
    assert_eq!(told.identifying.known(), Some(false));
    assert_eq!(told.replying, Reading::no_data(), "nothing tells it");
    let told = says(|stand_in| set(stand_in, "TRANSPONDER IDENT", 1.0));
    assert_eq!(told.identifying.known(), Some(true));
}

#[test]
fn each_state_is_a_mode_or_none() {
    let off = says(|stand_in| {
        set(stand_in, "TRANSPONDER STATE", 0.0);
        set(stand_in, "TRANSPONDER IDENT", 1.0);
    });
    assert_eq!(off.is_on.known(), Some(false));
    assert_eq!(off.testing.known(), Some(false));
    assert_eq!(off.code.known(), Some(Code::VISUAL));
    assert_eq!(off.mode.state(), State::NoData);
    assert_eq!(off.working.state(), State::NoData);
    assert_eq!(off.identifying.known(), Some(false));

    let test = says(|stand_in| {
        set(stand_in, "TRANSPONDER STATE", 2.0);
        set(stand_in, "TRANSPONDER IDENT", 1.0);
    });
    assert_eq!(test.is_on.known(), Some(true));
    assert_eq!(test.testing.known(), Some(true));
    assert_eq!(test.code.known(), Some(Code::VISUAL));
    assert_eq!(test.mode.state(), State::NoData);
    assert_eq!(test.working.state(), State::NoData);
    assert_eq!(test.identifying.known(), Some(true));

    for (state, expected) in [
        (1.0, Some((Mode::Standby, Working::Standby))),
        (3.0, Some((Mode::On, Working::On))),
        (4.0, Some((Mode::Altitude, Working::Altitude))),
        (5.0, Some((Mode::Altitude, Working::Ground))),
        (6.0, None),
        (3.5, None),
        (f64::NAN, None),
    ] {
        let told = says(|stand_in| set(stand_in, "TRANSPONDER STATE", state));
        assert_eq!(
            told.mode.known().zip(told.working.known()),
            expected,
            "{state}"
        );
        if expected.is_none() {
            assert_eq!(told, Transponder::default(), "{state}");
        }
    }
}

#[test]
fn a_number_that_is_no_code_is_none() {
    let said = |number| says(|stand_in| set(stand_in, "TRANSPONDER CODE:1", number)).code;
    for (number, digits) in [
        (0.0, [0, 0, 0, 0]),
        (f64::from(0x0001), [0, 0, 0, 1]),
        (f64::from(0x4521), [4, 5, 2, 1]),
        (f64::from(0x7777), [7, 7, 7, 7]),
    ] {
        assert_eq!(said(number).known(), code(digits), "{number}");
    }
    for number in [
        f64::from(0x1280),
        f64::from(0x8000),
        f64::from(0x1_1200),
        -1.0,
        0.5,
        f64::NAN,
        f64::INFINITY,
    ] {
        assert_eq!(said(number), Reading::no_data(), "{number}");
    }
}

#[test]
fn one_that_has_failed_or_is_not_there_says_nothing() {
    let states = |name: &str, value| {
        let told = says(|stand_in| {
            set(stand_in, name, value);
            set(stand_in, "TRANSPONDER IDENT", 1.0);
        });
        [
            told.code.state(),
            told.mode.state(),
            told.working.state(),
            told.replying.state(),
            told.identifying.state(),
            told.is_on.state(),
            told.testing.state(),
        ]
    };
    assert_eq!(states("PARTIAL PANEL TRANSPONDER", 1.0), [TOLD; 7]);
    assert_eq!(states("PARTIAL PANEL TRANSPONDER", 2.0), [State::NoData; 7]);
    assert_eq!(states("TRANSPONDER AVAILABLE", 0.0), [State::NoData; 7]);
}

#[test]
fn what_the_simulator_does_not_know_has_no_data() {
    let without = |names: &[&str]| {
        says(|stand_in| {
            for name in names {
                stand_in.forget(name);
            }
        })
    };
    let all = says(|_| {});
    let faults = ["TRANSPONDER AVAILABLE", "PARTIAL PANEL TRANSPONDER"];
    assert_eq!(without(&faults), all, "nothing says that it is broken");
    assert_eq!(without(&["TRANSPONDER STATE"]), Transponder::default());
    let expected = Transponder {
        code: Reading::no_data(),
        identifying: Reading::no_data(),
        ..all
    };
    let told = without(&["TRANSPONDER CODE:1", "TRANSPONDER IDENT"]);
    assert_eq!(told, expected);
}

#[test]
fn without_one_nothing_of_it_is_asked_told_or_sent() {
    let fitted = Installation {
        transponder: false,
        ..installation()
    };
    let wanted = fitted.wanted();
    let about = |name: &str| name.contains("TRANSPONDER") || name.contains("XPNDR");
    assert!(!wanted.variables.iter().any(|asked| about(&asked.name)));
    assert!(!wanted.events.iter().any(|name| about(name)));
    assert!(sensed(fitted, |_| {}).readings().transponders.is_empty());
    let mut both = Both::start(fitted);
    both.frame();
    let asked = Squawk {
        ident: true,
        ..Squawk::nothing(ONE)
    };
    let refused = Err(SquawkError::NoTransponder);
    assert_eq!(both.msfs.squawk(&asked, both.now), refused);
    assert_eq!(both.stand_in.events(), []);
}

#[test]
fn a_code_and_a_press_are_sent_once() {
    let mut both = Both::flying();
    let event = |name, value| Event { name, value };
    let nothing = Squawk::nothing(ONE);
    assert_eq!(both.msfs.squawk(&nothing, both.now), Ok(()));
    assert_eq!(both.stand_in.events(), []);
    let asked = Squawk {
        code: code([4, 5, 2, 1]),
        ident: true,
        ..nothing
    };
    assert_eq!(both.msfs.squawk(&asked, both.now), Ok(()));
    let sent = [event("XPNDR_SET", 0x4521), event("XPNDR_IDENT_ON", 0)];
    assert_eq!(both.stand_in.events(), sent);
    let mut hears = || {
        let record = both.record();
        let sensed = Sensors::new(installation()).sense_at(&record, AT);
        let told = sensed.readings().transponders[0].read_at(AT);
        (told.code.known(), told.identifying.known())
    };
    assert_eq!(hears(), (Some(Code::VISUAL), Some(false)));
    assert_eq!(hears(), (code([4, 5, 2, 1]), Some(true)));
    assert_eq!(both.stand_in.events(), sent, "nothing is sent twice");
}

#[test]
fn a_mode_or_another_unit_is_refused_whole() {
    let mut both = Both::flying();
    let with_code = |transponder| Squawk {
        code: code([4, 5, 2, 1]),
        ident: true,
        ..Squawk::nothing(transponder)
    };
    let mode = Squawk {
        mode: Some(Mode::Standby),
        ..with_code(ONE)
    };
    let second = Unit { number: 2, ..ONE };
    let com = Unit {
        kind: UnitKind::Com,
        number: 1,
    };
    for (asked, why) in [
        (mode, SquawkError::NoMode),
        (with_code(second), SquawkError::NoTransponder),
        (with_code(com), SquawkError::NoTransponder),
    ] {
        assert_eq!(both.msfs.squawk(&asked, both.now), Err(why), "{asked:?}");
    }
    assert_eq!(both.stand_in.events(), []);
}

#[test]
fn nothing_is_sent_to_it_without_a_flight_or_a_connection() {
    let asked = Squawk {
        ident: true,
        ..Squawk::nothing(ONE)
    };
    let mut both = Both::flying();
    let late = both.now + LATE * 2;
    assert_eq!(both.msfs.squawk(&asked, late), Err(SquawkError::NoFlight));
    both.stand_in.end();
    let refused = Err(SquawkError::NotSent(NotSent));
    assert_eq!(both.msfs.squawk(&asked, both.now), refused);
    both.stand_in.come_again();
    both.frame();
    assert_eq!(both.stand_in.events(), []);
}
