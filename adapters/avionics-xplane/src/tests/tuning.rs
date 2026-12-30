// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a deck asks of the radios.

use std::net::UdpSocket;
use std::time::Instant;

use avionics_base::readings::{Kilohertz, Unit, UnitKind};
use avionics_base::step::{Events, Pacer};
use avionics_base::tuning::Tune;

use super::installation;
use crate::{
    Installation, LATE, Sensors, Simulation, StandIn, StandInError, TuneError, XPlane, wire,
};

const COM_1: &str = "sim/cockpit2/radios/actuators/com1";
const NAV_2: &str = "sim/cockpit2/radios/actuators/nav2";
const REPLAY: &str = "sim/time/is_in_replay";

fn tune(kind: UnitKind, number: u8, active: Option<f64>, standby: Option<f64>) -> Tune {
    Tune {
        radio: Unit { kind, number },
        active: active.map(Kilohertz),
        standby: standby.map(Kilohertz),
    }
}

pub(super) fn started(fitted: Installation) -> (StandIn, XPlane) {
    let stand_in = StandIn::start().unwrap();
    let xplane = XPlane::open(stand_in.address(), fitted).unwrap();
    (stand_in, xplane)
}

/// Goes on until the simulation is as it is `wanted`.
pub(super) fn until(wanted: Simulation, (stand_in, xplane): &mut (StandIn, XPlane)) {
    for _ in 0..400 {
        stand_in.fly(0.02);
        stand_in.take().unwrap();
        stand_in.send().unwrap();
        if xplane.turn_blocking(Instant::now()).unwrap().simulation == wanted {
            return;
        }
    }
    panic!("it never was {wanted:?}");
}

#[test]
fn a_radio_is_tuned_and_says_so() {
    let mut both = started(installation());
    until(Simulation::Flies, &mut both);
    let (mut stand_in, mut xplane) = both;
    assert_eq!(stand_in.written, [], "nothing is written unasked");
    let com = tune(UnitKind::Com, 1, Some(121_500.0), Some(118_005.0));
    let nav = tune(UnitKind::Nav, 2, None, Some(113_950.0));
    for asked in [com, nav] {
        let done = xplane.tune(&asked, Instant::now());
        assert_eq!(done, Ok(()));
    }
    stand_in.take().unwrap();
    let written = [
        (format!("{COM_1}_frequency_hz_833"), 121_500.0),
        (format!("{COM_1}_standby_frequency_hz_833"), 118_005.0),
        (format!("{NAV_2}_standby_frequency_hz"), 11_395.0),
    ];
    assert_eq!(stand_in.written, written);

    stand_in.fly(0.02);
    stand_in.send().unwrap();
    let turn = xplane.turn_blocking(Instant::now()).unwrap();
    let record = turn.record.unwrap();
    let mut pacer = Pacer::new(0);
    let _set = pacer.set_clock(record.clock().unwrap(), &mut Events::new());
    let sensed = Sensors::new(installation()).sense(&record, &pacer).unwrap();
    let first = sensed.readings().radios[0];
    let first = first.read_at(first.at());
    assert_eq!(first.active.valid(), Some(Kilohertz(121_500.0)));
    assert_eq!(first.standby.valid(), Some(Kilohertz(118_005.0)));
}

#[test]
fn what_no_radio_has_is_refused_whole() {
    let mut both = started(installation());
    until(Simulation::Flies, &mut both);
    let (mut stand_in, mut xplane) = both;
    let good = Some(121_500.0);
    let com = |number, standby| tune(UnitKind::Com, number, good, standby);
    let odd = tune(UnitKind::Nav, 1, None, Some(113_955.0));
    for (asked, why) in [
        (com(0, None), TuneError::NoRadio),
        (com(3, None), TuneError::NoRadio),
        (tune(UnitKind::Bus, 1, good, None), TuneError::NoRadio),
        (com(1, Some(140_000.0)), TuneError::NoFrequency),
        (com(1, Some(f64::NAN)), TuneError::NoFrequency),
        (com(1, Some(118_000.5)), TuneError::NoFrequency),
        (odd, TuneError::NoFrequency),
    ] {
        let done = xplane.tune(&asked, Instant::now());
        assert_eq!(done, Err(why), "{asked:?}");
    }
    stand_in.take().unwrap();
    assert_eq!(stand_in.written, []);
}

#[test]
fn a_radio_that_is_not_fitted_is_not_tuned() {
    let mut both = started(Installation {
        coms: 1,
        ..installation()
    });
    until(Simulation::Flies, &mut both);
    let (mut stand_in, mut xplane) = both;
    let second = tune(UnitKind::Com, 2, Some(121_500.0), None);
    let done = xplane.tune(&second, Instant::now());
    assert_eq!(done, Err(TuneError::NoRadio));
    stand_in.take().unwrap();
    assert_eq!(stand_in.written, []);
}

#[test]
fn nothing_is_written_while_x_plane_does_not_fly() {
    let asked = tune(UnitKind::Com, 1, Some(121_500.0), None);
    let mut both = started(installation());
    let ask = |both: &mut (StandIn, XPlane), now| both.1.tune(&asked, now);
    let refused = Err(TuneError::NoFlight);
    assert_eq!(ask(&mut both, Instant::now()), refused, "never heard");
    until(Simulation::Flies, &mut both);
    let late = Instant::now() + LATE * 2;
    assert_eq!(ask(&mut both, late), refused, "silent since");
    both.0.set(REPLAY, 1.0);
    until(Simulation::Replays, &mut both);
    assert_eq!(ask(&mut both, Instant::now()), refused, "it shows the past");
    both.0.set(REPLAY, 0.0);
    both.0.set("sim/time/paused", 1.0);
    until(Simulation::Paused, &mut both);
    assert_eq!(both.0.written, []);
    let paused = ask(&mut both, Instant::now());
    assert_eq!(paused, Ok(()), "a pilot tunes in a pause too");
}

/// So a program that writes anything else is found out by its tests.
#[test]
fn the_stand_in_lets_no_other_dataref_be_written() {
    let mut stand_in = StandIn::start().unwrap();
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let brakes = "sim/cockpit2/controls/parking_brake_ratio";
    let datagram = wire::write(brakes, 1.0);
    socket.send_to(&datagram, stand_in.address()).unwrap();
    let refused = stand_in.take();
    assert!(matches!(refused, Err(StandInError::NotWritten { path }) if path == brakes));
    assert_eq!((stand_in.get(brakes), stand_in.written.len()), (0.0, 0));
}

#[test]
fn an_adf_is_tuned_only_when_fitted_and_on_a_whole_channel() {
    let unfitted = tune(UnitKind::Adf, 1, Some(350.0), None);
    let mut off = started(installation());
    until(Simulation::Flies, &mut off);
    assert_eq!(
        off.1.tune(&unfitted, Instant::now()),
        Err(TuneError::NoRadio)
    );

    let fitted = Installation {
        adf: true,
        ..installation()
    };
    let mut both = started(fitted);
    until(Simulation::Flies, &mut both);
    let (mut stand_in, mut xplane) = both;
    let good = tune(UnitKind::Adf, 1, Some(350.0), Some(1_750.0));
    assert_eq!(xplane.tune(&good, Instant::now()), Ok(()));
    stand_in.take().unwrap();
    assert_eq!(
        stand_in.written,
        [
            (
                "sim/cockpit2/radios/actuators/adf1_frequency_hz".to_owned(),
                350.0
            ),
            (
                "sim/cockpit2/radios/actuators/adf1_standby_frequency_hz".to_owned(),
                1_750.0
            ),
        ]
    );
    for (bad, why) in [
        (
            tune(UnitKind::Adf, 2, Some(350.0), None),
            TuneError::NoRadio,
        ),
        (
            tune(UnitKind::Adf, 1, Some(189.0), None),
            TuneError::NoFrequency,
        ),
        (
            tune(UnitKind::Adf, 1, Some(1_751.0), None),
            TuneError::NoFrequency,
        ),
        (
            tune(UnitKind::Adf, 1, Some(350.5), None),
            TuneError::NoFrequency,
        ),
        (
            tune(UnitKind::Adf, 1, Some(f64::NAN), None),
            TuneError::NoFrequency,
        ),
    ] {
        assert_eq!(xplane.tune(&bad, Instant::now()), Err(why), "{bad:?}");
    }
}
