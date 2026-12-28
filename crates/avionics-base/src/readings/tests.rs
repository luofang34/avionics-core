// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
mod engine;
mod satellite;
mod signal;
mod utc;

use core::time::Duration;

use super::*;
use crate::cause::FaultKind;
use crate::time::{STEP, Time};
use crate::transponder::{Code, Mode, Working};

const AT: Time = Time::from_micros(10_000_000);
const ALL_ROUND: (f64, f64) = (0.0, 360.0);

fn range<Q: Quantity>((least, greatest): (f64, f64)) -> Range<Q> {
    Range::new(least, greatest).expect("a range")
}

fn knots(value: f64) -> Reading<Knots> {
    Reading::measured(value, range((0.0, 450.0)))
}

fn after(age: Duration) -> Time {
    Time::from_micros(AT.micros() + u64::try_from(age.as_micros()).expect("a short time"))
}

const FROM: Source = Source::Unit(attitude_unit(1));

const fn attitude_unit(number: u8) -> Unit {
    Unit {
        kind: UnitKind::Attitude,
        number,
    }
}

fn message<T>(body: T) -> Message<T> {
    Message::measured(AT, UnitKind::Attitude, 1, body)
}

#[test]
fn a_value_that_cannot_have_been_measured_has_failed_and_is_not_cut() {
    for good in [0.0, 251.5, 450.0] {
        assert_eq!(knots(good).valid(), Some(Knots(good)));
        assert_eq!(knots(good).state(), State::Valid);
    }
    for (bad, why) in [
        (-0.1, Failure::OutOfRange),
        (450.1, Failure::OutOfRange),
        (f64::NAN, Failure::NotFinite),
        (f64::INFINITY, Failure::NotFinite),
        (f64::NEG_INFINITY, Failure::NotFinite),
    ] {
        let test = Reading::test(bad, range::<Knots>((0.0, 450.0)));
        assert_eq!(knots(bad), Reading::failed(why), "{bad}");
        assert_eq!(test, Reading::failed(why), "{bad}");
        assert_eq!(knots(bad).state(), State::Failed(why), "{bad}");
    }
}

#[test]
fn north_is_nought_and_never_360() {
    let bearing = |value| Reading::<Bearing>::measured(value, range(ALL_ROUND));
    assert_eq!(bearing(0.0).valid(), Some(Bearing(0.0)));
    assert_eq!(bearing(359.999).valid(), Some(Bearing(359.999)));
    let beyond = State::Failed(Failure::OutOfRange);
    assert_eq!(bearing(360.0).state(), beyond);
}

#[test]
fn a_range_has_two_ends_in_order() {
    let none = [(1.0, 0.0), (f64::NAN, 1.0), (0.0, f64::INFINITY)];
    for (least, greatest) in none {
        assert_eq!(Range::<Feet>::new(least, greatest), None);
    }
}

#[test]
fn a_test_gives_no_value_but_to_the_page_that_shows_it() {
    let test = Reading::test(120.0, range::<Knots>((0.0, 450.0)));
    assert_eq!((test.state(), test.valid()), (State::Test, None));
    assert_eq!(test.figure_of_test(), Some(Knots(120.0)));
    assert_eq!(knots(120.0).figure_of_test(), None);
}

#[test]
fn what_is_worked_out_keeps_the_state_and_is_measured_again() {
    let to = range::<Mach>((0.0, 1.0));
    let mach = |reading: Reading<Knots>| reading.map(to, |knots| knots.value() / 400.0);
    assert_eq!(mach(knots(200.0)).valid(), Some(Mach(0.5)));
    assert_eq!(mach(Reading::no_data()), Reading::no_data());
    let failed = Reading::failed(Failure::Told);
    assert_eq!(mach(failed), Reading::failed(Failure::Told));
    let test = Reading::test(200.0, range((0.0, 450.0)));
    assert_eq!(mach(test).figure_of_test(), Some(Mach(0.5)));
    let beyond = Reading::failed(Failure::OutOfRange);
    assert_eq!(mach(knots(440.0)), beyond);
    let divided = knots(0.0).map(to, |zero| 1.0 / zero.value());
    assert_eq!(divided, Reading::failed(Failure::NotFinite));
}

#[test]
fn each_kind_is_given_anew_before_it_is_old_and_is_old_before_it_has_failed() {
    for kind in Kind::ALL {
        let limits = kind.limits();
        assert!(limits.new_after < limits.no_data_after, "{kind:?}");
        assert!(limits.no_data_after < limits.failed_after, "{kind:?}");
    }
}

/// Every reading of `body`, by `states`, is valid up to the first limit, without data up to
/// the second, and failed after it.
fn grows_old<T: Told, const N: usize>(body: T, states: impl Fn(T) -> [State; N]) {
    let Limits {
        no_data_after,
        failed_after,
        ..
    } = T::KIND.limits();
    let moment = Duration::from_micros(1);
    for (age, state) in [
        (Duration::ZERO, State::Valid),
        (no_data_after, State::Valid),
        (no_data_after + moment, State::NoData),
        (failed_after, State::NoData),
        (failed_after + moment, State::Failed(Failure::Silent)),
    ] {
        let message = message(body);
        assert_eq!((message.at(), message.from()), (AT, FROM));
        assert_eq!(
            states(message.read_at(after(age))),
            [state; N],
            "{:?}, {age:?}",
            T::KIND
        );
    }
}

fn whole<Q: Quantity>() -> Reading<Q> {
    Reading::measured(1.0, range(ALL_ROUND))
}

#[test]
fn every_reading_of_every_body_grows_old() {
    let attitude = Attitude {
        pitch: whole(),
        bank: whole(),
        side_force: whole(),
        load_factor: whole(),
        turn: whole(),
    };
    grows_old(attitude, |told| {
        [
            told.pitch.state(),
            told.bank.state(),
            told.side_force.state(),
            told.load_factor.state(),
            told.turn.state(),
        ]
    });
    let heading = Heading {
        magnetic: whole(),
        magnetometer: State::Valid,
    };
    grows_old(heading, |told| [told.magnetic.state(), told.magnetometer]);
    let track = Track {
        true_track: whole(),
        ground_speed: whole(),
    };
    grows_old(track, |told| {
        [told.true_track.state(), told.ground_speed.state()]
    });
    let air = AirData {
        airspeed: whole(),
        mach: whole(),
        pressure_altitude: whole(),
        vertical_speed: whole(),
        outside_temperature: whole(),
    };
    grows_old(air, |told| {
        [
            told.airspeed.state(),
            told.mach.state(),
            told.pressure_altitude.state(),
            told.vertical_speed.state(),
            told.outside_temperature.state(),
        ]
    });
}

#[test]
fn every_reading_of_the_place_grows_old() {
    let position = Position {
        latitude: whole(),
        longitude: whole(),
        height_above_sea: whole(),
        vertical_speed: whole(),
        accuracy: whole(),
        is_corrected: Reading::told(true),
        is_vouched_for: Reading::told(true),
    };
    grows_old(position, |told| {
        [
            told.latitude.state(),
            told.longitude.state(),
            told.height_above_sea.state(),
            told.vertical_speed.state(),
            told.accuracy.state(),
            told.is_corrected.state(),
            told.is_vouched_for.state(),
        ]
    });
    grows_old(Variation { east: whole() }, |told| [told.east.state()]);
}

#[test]
fn every_reading_of_the_equipment_grows_old() {
    let airframe = Airframe {
        on_ground: Reading::told(false),
        gear_down: Reading::told(true),
        flaps: whole(),
        pitch_trim: whole(),
    };
    grows_old(airframe, |told| {
        let (gear, trim) = (told.gear_down.state(), told.pitch_trim.state());
        [told.on_ground.state(), gear, told.flaps.state(), trim]
    });
    let servo = Servo {
        is_ready: Reading::told(true),
        effort: whole(),
    };
    grows_old(servo, |told| [told.is_ready.state(), told.effort.state()]);
    let yoke = Yoke {
        disconnect: Reading::told(false),
        steering: Reading::told(false),
        go_around: Reading::told(true),
        trim: Reading::told(TrimSwitch::default()),
    };
    grows_old(yoke, |told| {
        let (steering, go_around) = (told.steering.state(), told.go_around.state());
        let trim = told.trim.state();
        [told.disconnect.state(), steering, go_around, trim]
    });
    let display = Display {
        picture: Reading::told(Picture::Shown),
        supply: whole(),
    };
    grows_old(display, |told| [told.picture.state(), told.supply.state()]);
    let transponder = Transponder {
        code: Reading::told(Code::VISUAL),
        mode: Reading::told(Mode::Altitude),
        working: Reading::told(Working::Ground),
        replying: Reading::told(true),
        identifying: Reading::told(false),
    };
    grows_old(transponder, |told| {
        let (mode, working) = (told.mode.state(), told.working.state());
        let (replying, identifying) = (told.replying.state(), told.identifying.state());
        [told.code.state(), mode, working, replying, identifying]
    });
    let bus = Bus {
        volts: whole(),
        load: whole(),
    };
    grows_old(bus, |told| [told.volts.state(), told.load.state()]);
    let fault = Reading::told(FaultKind::Temperature);
    grows_old(Report { fault }, |told| [told.fault.state()]);
}

#[test]
fn every_reading_of_a_radio_grows_old() {
    let radio = Radio::default();
    assert_eq!(
        [
            radio.active.state(),
            radio.standby.state(),
            radio.selected_to_transmit.state(),
            radio.transmitting.state(),
            radio.receiving.state(),
            radio.squelch_off.state(),
            radio.ident_audio.state(),
            radio.volume.state(),
        ],
        [State::NoData; 8]
    );
    let radio = Radio {
        active: whole(),
        standby: whole(),
        selected_to_transmit: Reading::told(true),
        transmitting: Reading::told(false),
        receiving: Reading::told(true),
        squelch_off: Reading::told(false),
        ident_audio: Reading::told(true),
        volume: whole(),
    };
    grows_old(radio, |told| {
        let (sel, tx) = (told.selected_to_transmit.state(), told.transmitting.state());
        let (rx, sq) = (told.receiving.state(), told.squelch_off.state());
        let (id, vol) = (told.ident_audio.state(), told.volume.state());
        [
            told.active.state(),
            told.standby.state(),
            sel,
            tx,
            rx,
            sq,
            id,
            vol,
        ]
    });
}

#[test]
fn a_trim_switch_asks_for_something_only_with_both_halves_and_one_way() {
    let asks = |arm, up, down| TrimSwitch { arm, up, down }.asks();
    assert_eq!(asks(true, true, false), Some(TrimWay::NoseUp));
    assert_eq!(asks(true, false, true), Some(TrimWay::NoseDown));
    assert_eq!(asks(false, false, false), None, "let go");
    assert_eq!(asks(true, false, false), None, "armed alone");
    assert_eq!(asks(false, true, false), None, "up without arming");
    assert_eq!(asks(false, false, true), None, "down without arming");
    assert_eq!(asks(true, true, true), None, "both ways");
    assert_eq!(asks(false, true, true), None, "both ways without arming");
}

#[test]
fn what_is_not_known_is_not_no() {
    assert_eq!(Reading::told(false).known(), Some(false));
    let unknown = [Reading::no_data(), Reading::failed(Failure::Told)];
    assert_eq!(unknown.map(Reading::<bool>::known), [None, None]);
}

#[test]
fn a_place_needs_both_of_its_numbers() {
    let position = Position {
        latitude: whole(),
        longitude: whole(),
        ..Position::default()
    };
    let place = position.place().expect("a place");
    assert_eq!((place.lat_deg, place.lon_deg), (1.0, 1.0));
    let without = [
        Position {
            latitude: Reading::no_data(),
            ..position
        },
        Position {
            longitude: Reading::no_data(),
            ..position
        },
    ];
    assert!(without.iter().all(|position| position.place().is_none()));
}

#[test]
fn a_servo_is_found_by_its_axis() {
    let servo = |axis, number| {
        let kind = UnitKind::Servo(axis);
        Message::measured(AT, kind, number, Servo::default())
    };
    let servos = [
        servo(Axis::Roll, 1),
        servo(Axis::Pitch, 1),
        servo(Axis::Pitch, 2),
    ];
    let readings = Readings {
        servos: &servos,
        ..Readings::NONE
    };
    assert_eq!(readings.servo(Axis::Pitch), Some(servos[1]));
    assert_eq!(readings.servo(Axis::Yaw), None);
}

/// Of three displays the first reports that it is dark and the second is silent: only of the
/// first is it known that another has to take over its part.
#[test]
fn a_silent_display_is_told_from_a_dark_one() {
    let now = after(Duration::from_secs(2));
    let displays = [
        (1, now, Picture::Dark),
        (2, AT, Picture::Shown),
        (3, now, Picture::Shown),
    ]
    .map(|(number, at, picture)| {
        let display = Display {
            picture: Reading::told(picture),
            supply: whole(),
        };
        Message::measured(at, UnitKind::Display, number, display)
    });
    let known = displays.map(|display| display.read_at(now).picture.known());
    assert_eq!(known, [Some(Picture::Dark), None, Some(Picture::Shown)]);
    let numbers = displays.map(|display| display.from().unit().number);
    assert_eq!(numbers, [1, 2, 3]);
}

#[test]
fn what_is_worked_out_is_as_old_as_the_oldest_in_it() {
    let track = Track {
        true_track: whole(),
        ground_speed: whole(),
    };
    let age = Kind::Position.limits().no_data_after + Duration::from_micros(1);
    let now = after(age);
    for (first, others) in [(AT, [now, now]), (now, [AT, now]), (now, [now, AT])] {
        let message = Message::worked_out(Part::Sources, attitude_unit(1), first, others, track);
        assert_eq!(message.at(), AT);
        assert_eq!(message.read_at(now).ground_speed.valid(), None);
    }
    let alone = Message::worked_out(Part::Sources, attitude_unit(1), now, [], track);
    assert_eq!(alone.read_at(now), track);
}

/// Otherwise the difference of two units would look like a turn within one step.
#[test]
fn another_unit_chosen_is_another_source() {
    let [first, second] = [1, 2].map(|number| {
        let unit = attitude_unit(number);
        Message::worked_out(Part::Sources, unit, AT, [], whole::<Degrees>())
    });
    assert_ne!(first.from(), second.from());
    let unit = attitude_unit(2);
    let part = Part::Sources;
    assert_eq!(second.from(), Source::Part { part, unit });
}

/// Reading it early or copying it does not keep a value alive.
#[test]
fn an_old_message_gives_no_value_whatever_was_done_with_it_before() {
    let track = Track {
        true_track: whole(),
        ground_speed: whole(),
    };
    let message = message(track);
    let copy = message;
    assert_eq!(message.read_at(AT).ground_speed.valid(), Some(Knots(1.0)));
    let limits = Kind::Position.limits();
    for age in [limits.no_data_after, limits.failed_after] {
        let read = copy.read_at(after(age + Duration::from_micros(1)));
        assert_eq!(read.true_track.valid(), None);
        assert_eq!(read.ground_speed.valid(), None);
        assert_eq!(
            read.ground_speed
                .map(range(ALL_ROUND), |knots| knots.value())
                .valid(),
            None::<Knots>
        );
    }
}

#[test]
fn a_failure_keeps_its_cause_and_does_not_turn_into_missing_data_with_age() {
    let heading = Heading {
        magnetic: Reading::failed(Failure::Told),
        magnetometer: State::NoData,
    };
    let read = |age| message(heading).read_at(after(Duration::from_millis(age)));
    assert_eq!(read(0), heading);
    assert_eq!(read(300), heading);
    let silent = State::Failed(Failure::Silent);
    assert_eq!(read(600).magnetometer, silent);
    assert_eq!(read(600).magnetic, heading.magnetic);
}

#[test]
fn a_message_from_the_future_is_new_for_a_step_and_then_its_unit_has_failed() {
    let state = |now| Kind::Position.limits().state(after(STEP), now);
    assert_eq!(state(AT), State::Valid);
    let early = Message::measured(after(STEP), UnitKind::Attitude, 1, Heading::default());
    assert_eq!(early.at(), after(STEP), "rates divide by it");
    let ahead = State::Failed(Failure::Ahead);
    assert_eq!(state(Time::from_micros(AT.micros() - 1)), ahead);
}
