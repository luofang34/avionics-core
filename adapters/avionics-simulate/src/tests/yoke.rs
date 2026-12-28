// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use cockpit_link::{Yoke, YokeChange, YokeInput, YokeSide};
use sim_avionics_bay::{PanelControl, PanelUse, Signal};

use super::*;

/// What the aircraft tells: a voltage of its own, and then the yoke.
fn told() -> Vec<Signal> {
    let own = Signal::quantity("elec.bus.main.voltage", "V");
    let yoke = OnYoke::controls();
    [own]
        .into_iter()
        .chain(yoke.iter().map(PanelControl::signal))
        .collect()
}

/// The values at a step where the disconnect button, both ways of the trim and the go-around button
/// stand so.
fn values(yoke: [f64; 4]) -> Vec<Option<f64>> {
    [28.0].into_iter().chain(yoke).map(Some).collect()
}

fn yoke(input: YokeInput, change: YokeChange) -> Yoke {
    Yoke {
        side: YokeSide::Unknown,
        input,
        change,
    }
}

#[test]
fn the_keyboard_finds_the_buttons_in_every_aircraft() {
    let controls = OnYoke::controls();
    let named = controls.iter().map(|it| (it.id(), it.used_as));
    let expected = [
        ("yoke.disconnect", Some(PanelUse::Disconnect)),
        ("yoke.trim_up", None),
        ("yoke.trim_down", None),
        ("yoke.go_around", Some(PanelUse::GoAround)),
    ];
    let expected = expected.map(|(id, used_as)| (id.to_owned(), used_as));
    assert_eq!(named.collect::<Vec<_>>(), expected);
    assert_eq!(PanelControl::first_repeated(&controls), None);
}

#[test]
fn a_hold_lasts_as_long_as_the_button_is_in() {
    let mut on_yoke = OnYoke::new(&told());
    assert_eq!(on_yoke.untold(), []);
    assert_eq!(on_yoke.since_last(&values([0.0; 4])), []);
    let held = values([1.0, 0.0, 1.0, 0.0]);
    let pressed = [YokeInput::Disconnect, YokeInput::TrimDown];
    let pressed = pressed.map(|input| yoke(input, YokeChange::Pressed));
    assert_eq!(on_yoke.since_last(&held), pressed);
    assert_eq!(on_yoke.since_last(&held), []);
    let holds = YokeInput::ALL.map(|input| on_yoke.holds(input));
    assert_eq!(holds, [true, false, true, false]);
    let released = yoke(YokeInput::Disconnect, YokeChange::Released);
    assert_eq!(
        on_yoke.since_last(&values([0.0, 0.0, 1.0, 0.0])),
        [released]
    );
    assert!(!on_yoke.holds(YokeInput::Disconnect));
}

#[test]
fn what_is_no_longer_told_of_is_let_go() {
    let mut on_yoke = OnYoke::new(&told());
    on_yoke.since_last(&values([1.0, 0.0, 0.0, 0.0]));
    let released = yoke(YokeInput::Disconnect, YokeChange::Released);
    assert_eq!(on_yoke.since_last(&[Some(28.0)]), [released]);
}

#[test]
fn an_aircraft_that_tells_of_no_yoke_holds_nothing() {
    let mut on_yoke = OnYoke::new(&[]);
    assert_eq!(on_yoke.untold().len(), YokeInput::ALL.len());
    assert_eq!(on_yoke.since_last(&[]), []);
    assert!(YokeInput::ALL.iter().all(|input| !on_yoke.holds(*input)));
}
