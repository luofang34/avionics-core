// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the audio panel does with the radios.

use avionics_base::readings::{Failure, Radio, State};
use avionics_base::time::Time;

use super::{Datarefs, close, installation};
use crate::datarefs::all;
use crate::{Installation, Sensors};

const AT: Time = Time::from_micros(5_000_000);
const ACTUATORS: &str = "sim/cockpit2/radios/actuators";

fn fitted() -> Installation {
    Installation {
        audio: true,
        ..installation()
    }
}

/// The aircraft of the other tests, with its audio panel.
fn flying() -> Datarefs {
    let mut datarefs = Datarefs::flying();
    datarefs.1 = fitted();
    datarefs
}

/// The two radios to talk with and the two to navigate by.
fn radios(datarefs: &Datarefs) -> [Radio; 4] {
    let sensed = Sensors::new(fitted()).sense_at(&datarefs.record(), AT);
    let radios = sensed.readings().radios;
    [0, 1, 2, 3].map(|place| radios[place].read_at(AT))
}

#[test]
fn the_panel_says_which_radio_transmits_and_what_is_heard() {
    let mut datarefs = flying();
    let panel = format!("{ACTUATORS}/audio_com_selection");
    for (selected, known) in [
        (6.0, [Some(true), Some(false)]),
        (7.0, [Some(false), Some(true)]),
        // Neither number is one of the two radios.
        (0.0, [None; 2]),
        (f32::NAN, [None; 2]),
    ] {
        datarefs.set(&panel, selected);
        let [first, second, ..] = radios(&datarefs);
        let is = [first, second].map(|radio| radio.selected_to_transmit.known());
        assert_eq!(is, known, "{selected}");
    }
    datarefs.set("sim/atc/com1_tx", 1.0);
    datarefs.set("sim/atc/com2_rx", 1.0);
    datarefs.set(&format!("{ACTUATORS}/audio_selection_nav2"), 1.0);
    let [first, second, one, two] = radios(&datarefs);
    let talks = [first, second].map(|radio| (radio.transmitting.known(), radio.receiving.known()));
    let yes_and_no = (Some(true), Some(false));
    assert_eq!(talks, [yes_and_no, (Some(false), Some(true))]);
    let heard = [one, two].map(|radio| radio.ident_audio.known());
    assert_eq!(heard, [Some(false), Some(true)]);
    // X-Plane has no squelch to switch off.
    assert_eq!(first.squelch_off.state(), State::NoData);
}

#[test]
fn each_radio_has_its_own_volume() {
    let mut datarefs = flying();
    let names = ["com1", "com2", "nav1", "nav2"];
    let shares = [0.0, 0.25, 0.5, 1.0];
    for (name, share) in names.into_iter().zip(shares) {
        datarefs.set(&format!("{ACTUATORS}/audio_volume_{name}"), share);
    }
    for (radio, percent) in radios(&datarefs).into_iter().zip([0.0, 25.0, 50.0, 100.0]) {
        close(radio.volume, percent);
    }
}

#[test]
fn a_radio_that_is_off_or_has_failed_says_nothing_of_its_audio() {
    let mut datarefs = flying();
    datarefs.set(&format!("{ACTUATORS}/audio_com_selection"), 6.0);
    let states = |datarefs: &Datarefs| {
        let [first, ..] = radios(datarefs);
        [
            first.selected_to_transmit.state(),
            first.transmitting.state(),
            first.receiving.state(),
            first.volume.state(),
        ]
    };
    assert_eq!(states(&datarefs), [State::Valid; 4]);
    datarefs.set(&format!("{ACTUATORS}/com1_power"), 0.0);
    assert_eq!(states(&datarefs), [State::NoData; 4]);
    datarefs.set("sim/operation/failures/rel_com1", 6.0);
    assert_eq!(states(&datarefs), [State::Failed(Failure::Told); 4]);
}

/// Without the panel nothing of it is asked for, and nothing is made up.
#[test]
fn what_is_not_read_is_not_told() {
    let (with, without) = (all(&fitted()), all(&installation()));
    assert_eq!(with.len() - without.len(), 11);
    let mut datarefs = Datarefs::flying();
    for tuned in [State::Valid, State::Failed(Failure::Told)] {
        let sensed = Sensors::new(installation()).sense_at(&datarefs.record(), AT);
        let radio = sensed.readings().radios[0].read_at(AT);
        assert_eq!(radio.active.state(), tuned);
        assert_eq!(radio.volume.state(), State::NoData);
        assert_eq!(radio.selected_to_transmit.state(), State::NoData);
        assert_eq!(radio.transmitting.state(), State::NoData);
        datarefs.set("sim/operation/failures/rel_com1", 6.0);
    }
}
