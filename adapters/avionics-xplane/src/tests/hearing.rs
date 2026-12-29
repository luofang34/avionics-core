// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a deck asks of how the pilot listens to the radios.

use std::time::Instant;

use avionics_base::readings::{Percent, Unit, UnitKind};
use avionics_base::step::{Events, Pacer};
use avionics_base::tuning::Listen;

use super::tuning::{started, until};
use super::{close, installation};
use crate::{Installation, LATE, ListenError, Sensors, Simulation, StandIn, XPlane};

const ACTUATORS: &str = "sim/cockpit2/radios/actuators";
const REPLAY: &str = "sim/time/is_in_replay";

fn fitted() -> Installation {
    Installation {
        audio: true,
        ..installation()
    }
}

/// Nothing is asked of the radio yet.
fn of(kind: UnitKind, number: u8) -> Listen {
    Listen {
        radio: Unit { kind, number },
        volume: None,
        squelch_off: None,
        ident_audio: None,
    }
}

fn as_loud(percent: f64, listen: Listen) -> Listen {
    Listen {
        volume: Some(Percent(percent)),
        ..listen
    }
}

fn letters(are_heard: bool, listen: Listen) -> Listen {
    Listen {
        ident_audio: Some(are_heard),
        ..listen
    }
}

fn flying(fitted: Installation) -> (StandIn, XPlane) {
    let mut both = started(fitted);
    until(Simulation::Flies, &mut both);
    both
}

#[test]
fn a_radio_is_as_loud_as_it_was_asked_for_and_says_so() {
    let (mut stand_in, mut xplane) = flying(fitted());
    let com = as_loud(25.0, of(UnitKind::Com, 2));
    let nav = letters(true, as_loud(100.0, of(UnitKind::Nav, 1)));
    let other = letters(false, of(UnitKind::Nav, 2));
    for asked in [com, nav, other, of(UnitKind::Com, 1)] {
        assert_eq!(xplane.listen(&asked, Instant::now()), Ok(()), "{asked:?}");
    }
    stand_in.take().unwrap();
    let written = [
        (format!("{ACTUATORS}/audio_volume_com2"), 0.25),
        (format!("{ACTUATORS}/audio_volume_nav1"), 1.0),
        (format!("{ACTUATORS}/audio_selection_nav1"), 1.0),
        (format!("{ACTUATORS}/audio_selection_nav2"), 0.0),
    ];
    assert_eq!(stand_in.written, written);

    stand_in.fly(0.02);
    stand_in.send().unwrap();
    let turn = xplane.turn_blocking(Instant::now()).unwrap();
    let record = turn.record.unwrap();
    let mut pacer = Pacer::new(0);
    let _set = pacer.set_clock(record.clock().unwrap(), &mut Events::new());
    let sensed = Sensors::new(fitted()).sense(&record, &pacer).unwrap();
    let radios = sensed.readings().radios;
    let [_, talks, first, second] = [0, 1, 2, 3].map(|place| radios[place]);
    close(talks.read_at(talks.at()).volume, 25.0);
    let [first, second] = [first, second].map(|radio| radio.read_at(radio.at()));
    close(first.volume, 100.0);
    let heard = [first, second].map(|radio| radio.ident_audio.known());
    assert_eq!(heard, [Some(true), Some(false)]);
}

/// A part that is good does not go through beside one that is refused.
#[test]
fn what_no_radio_has_is_refused_whole() {
    let (mut stand_in, mut xplane) = flying(fitted());
    let com = |number| as_loud(50.0, of(UnitKind::Com, number));
    let nav = letters(true, of(UnitKind::Nav, 1));
    let squelch = |squelch_off, listen| Listen {
        squelch_off: Some(squelch_off),
        ..listen
    };
    for (asked, why) in [
        (com(0), ListenError::NoRadio),
        (com(3), ListenError::NoRadio),
        (as_loud(50.0, of(UnitKind::Dme, 1)), ListenError::NoRadio),
        (squelch(true, com(1)), ListenError::NoSwitch),
        (squelch(false, nav), ListenError::NoSwitch),
        (letters(true, com(1)), ListenError::NoSwitch),
        (as_loud(100.5, nav), ListenError::NoVolume),
        (as_loud(-0.5, nav), ListenError::NoVolume),
        (as_loud(f64::NAN, nav), ListenError::NoVolume),
        (as_loud(f64::INFINITY, nav), ListenError::NoVolume),
    ] {
        let done = xplane.listen(&asked, Instant::now());
        assert_eq!(done, Err(why), "{asked:?}");
    }
    stand_in.take().unwrap();
    assert_eq!(stand_in.written, []);
}

#[test]
fn what_is_not_fitted_or_not_read_is_not_changed() {
    let one = Installation {
        navs: 1,
        ..fitted()
    };
    let second = letters(true, of(UnitKind::Nav, 2));
    let unread = as_loud(50.0, of(UnitKind::Com, 1));
    for (fitted, asked, why) in [
        (one, second, ListenError::NoRadio),
        (installation(), unread, ListenError::NoPanel),
    ] {
        let (mut stand_in, mut xplane) = flying(fitted);
        assert_eq!(xplane.listen(&asked, Instant::now()), Err(why));
        stand_in.take().unwrap();
        assert_eq!(stand_in.written, []);
    }
}

#[test]
fn nothing_is_changed_while_x_plane_does_not_fly() {
    let asked = as_loud(50.0, of(UnitKind::Com, 1));
    let mut both = started(fitted());
    let ask = |both: &mut (StandIn, XPlane), now| both.1.listen(&asked, now);
    let refused = Err(ListenError::NoFlight);
    assert_eq!(ask(&mut both, Instant::now()), refused, "never heard");
    until(Simulation::Flies, &mut both);
    let late = Instant::now() + LATE * 2;
    assert_eq!(ask(&mut both, late), refused, "silent since");
    both.0.set(REPLAY, 1.0);
    until(Simulation::Replays, &mut both);
    assert_eq!(ask(&mut both, Instant::now()), refused, "it shows the past");
    both.0.take().unwrap();
    assert_eq!(both.0.written, []);
    both.0.set(REPLAY, 0.0);
    both.0.set("sim/time/paused", 1.0);
    until(Simulation::Paused, &mut both);
    let paused = ask(&mut both, Instant::now());
    assert_eq!(paused, Ok(()), "a pilot turns a volume in a pause too");
}
