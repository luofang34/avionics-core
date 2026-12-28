// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a radio is asked for, and what is shown until it answers.

use super::*;
use crate::readings::{Range, Reading, UnitKind};
use crate::time::STEP;

const COM: Channels = Channels::COM_25;
const NAV: Channels = Channels::NAV;

/// What the radio is asked for: the active and the standby frequency.
type Asked = Option<[Option<u32>; 2]>;

/// A radio, and what tunes it.
struct Set {
    radio: Tunable,
    now: Time,
    /// What the radio has.
    has: [u32; 2],
    /// Whether it says so.
    speaks: bool,
}

impl Set {
    fn new(has: [u32; 2]) -> Self {
        let mut set = Self {
            radio: Tunable::default(),
            now: Time::START,
            has,
            speaks: true,
        };
        assert_eq!(set.step(|_, _| ()), None);
        set
    }

    /// Takes a step in which the crew does `work`.
    fn step(&mut self, work: impl FnOnce(&mut Tunable, Time)) -> Asked {
        self.now = self.now.after(STEP);
        let says = if self.speaks {
            let [active, standby] = self.has.map(|khz| f64::from(khz).into_reading());
            Radio {
                active,
                standby,
                ..Radio::default()
            }
        } else {
            Radio::default()
        };
        self.radio.hear(&says, self.now);
        work(&mut self.radio, self.now);
        self.asked()
    }

    fn asked(&self) -> Asked {
        let unit = Unit {
            kind: UnitKind::Com,
            number: 2,
        };
        let tune = self.radio.asks(unit)?;
        assert_eq!(tune.radio, unit);
        Some([tune.active, tune.standby].map(|khz| khz.map(|khz| khz.0 as u32)))
    }

    /// Takes as many steps as there are in this time, in which nothing is asked for.
    fn wait(&mut self, time: Duration) {
        for _ in 0..time.as_micros().div_euclid(STEP.as_micros()) {
            assert_eq!(self.step(|_, _| ()), None);
        }
    }

    /// Lets the radio do what it is asked for.
    fn obey(&mut self, asked: Asked) {
        let [active, standby] = asked.unwrap();
        let [had, waited] = self.has;
        self.has = [active.unwrap_or(had), standby.unwrap_or(waited)];
    }

    fn shown(&self) -> Option<[u32; 2]> {
        let shown = self.radio.frequencies()?;
        Some([shown.active, shown.standby])
    }
}

trait IntoReading {
    fn into_reading(self) -> Reading<Kilohertz>;
}

impl IntoReading for f64 {
    fn into_reading(self) -> Reading<Kilohertz> {
        Reading::measured(self, Range::new(100_000.0, 140_000.0).unwrap())
    }
}

#[test]
fn a_knob_turns_the_standby_frequency_only() {
    const NARROW: Channels = Channels::COM_833;
    let com = || Set::new([118_000, 121_800]);
    let asked = com().step(|radio, now| radio.turn_large(COM, 1, now));
    assert_eq!(asked, Some([None, Some(122_800)]));
    let asked = com().step(|radio, now| radio.turn_small(COM, -1, now));
    assert_eq!(asked, Some([None, Some(121_775)]));
    let asked = com().step(|radio, now| radio.turn_small(NARROW, 1, now));
    assert_eq!(asked, Some([None, Some(121_805)]));
    let nav = || Set::new([108_000, 110_500]);
    let asked = nav().step(|radio, now| radio.turn_large(NAV, -1, now));
    assert_eq!(asked, Some([None, Some(109_500)]));
    let asked = nav().step(|radio, now| radio.turn_small(NAV, 1, now));
    assert_eq!(asked, Some([None, Some(110_550)]));
}

/// Both rings in one step make one frequency.
#[test]
fn what_is_done_in_one_step_adds_up() {
    let mut set = Set::new([118_000, 136_975]);
    let asked = set.step(|radio, now| {
        radio.turn_large(COM, 1, now);
        radio.turn_small(COM, 1, now);
    });
    assert_eq!(asked, Some([None, Some(118_000)]));
    let asked = set.step(|radio, now| {
        radio.set_standby(119_100, now);
        radio.transfer(now);
        radio.turn_small(COM, 1, now);
    });
    assert_eq!(asked, Some([Some(119_100), Some(118_025)]));
}

/// Ten fast clicks end ten steps on, though the radio has said nothing new between them.
#[test]
fn it_goes_on_from_what_it_has_asked_for() {
    let mut set = Set::new([118_000, 121_800]);
    for click in 1..=10 {
        let standby = 121_000 + (800 + 25 * click) % 1_000;
        let asked = set.step(|radio, now| radio.turn_small(COM, 1, now));
        assert_eq!(asked, Some([None, Some(standby)]));
    }
    assert_eq!(set.shown(), Some([118_000, 121_050]));
}

/// The radio answers with a click that is no longer the last one.
#[test]
fn a_late_answer_does_not_take_a_click_back() {
    let mut set = Set::new([118_000, 121_800]);
    let first = set.step(|radio, now| radio.turn_small(COM, 1, now));
    let back = set.step(|radio, now| radio.turn_small(COM, -1, now));
    // What it has said all along is what was asked for last, but the first is still on its way.
    set.wait(STEP);
    set.obey(first);
    set.wait(STEP);
    assert_eq!(set.shown(), Some([118_000, 121_800]));
    set.obey(back);
    set.wait(Duration::from_millis(500));
    // Then the radio is heard again, whoever tunes it.
    set.has = [118_300, 119_900];
    set.wait(STEP);
    assert_eq!(set.shown(), Some(set.has));
}

#[test]
fn what_a_radio_does_not_take_is_shown_for_a_second_and_not_asked_again() {
    let mut set = Set::new([118_000, 121_800]);
    set.step(Tunable::transfer);
    assert_eq!(set.shown(), Some([121_800, 118_000]));
    set.wait(PATIENCE - STEP);
    assert_eq!(set.shown(), Some([121_800, 118_000]));
    set.wait(STEP);
    assert_eq!(set.shown(), Some([118_000, 121_800]));
}

#[test]
fn a_transfer_changes_both_places_once() {
    let mut set = Set::new([108_000, 110_500]);
    let asked = set.step(Tunable::transfer);
    assert_eq!(asked, Some([Some(110_500), Some(108_000)]));
    set.obey(asked);
    set.wait(Duration::from_secs(3));
    assert_eq!(set.shown(), Some([110_500, 108_000]));
}

#[test]
fn a_frequency_that_is_set_leaves_the_other_place_alone() {
    let mut set = Set::new([118_000, 121_800]);
    let asked = set.step(|radio, now| radio.set_active(121_500, now));
    assert_eq!(asked, Some([Some(121_500), None]));
    assert_eq!(set.shown(), Some([121_500, 121_800]));
    let asked = set.step(|radio, now| radio.set_standby(119_100, now));
    assert_eq!(asked, Some([None, Some(119_100)]));
    assert_eq!(set.shown(), Some([121_500, 119_100]));
}

#[test]
fn a_radio_that_says_nothing_is_not_tuned() {
    let mut set = Set::new([118_000, 121_800]);
    set.step(|radio, now| radio.turn_large(COM, 1, now));
    set.speaks = false;
    let asked = set.step(|radio, now| {
        radio.turn_large(COM, 1, now);
        radio.set_active(121_500, now);
        radio.set_standby(121_500, now);
        radio.transfer(now);
    });
    assert_eq!((asked, set.shown()), (None, None));
    // What was asked for before is not there when it speaks again.
    set.speaks = true;
    set.wait(STEP);
    assert_eq!(set.shown(), Some([118_000, 121_800]));
}

#[test]
fn it_forgets_what_was_asked_for_when_told_and_when_the_clock_goes_back() {
    let turned = || {
        let mut set = Set::new([118_000, 121_800]);
        set.wait(Duration::from_millis(500));
        set.step(|radio, now| radio.turn_large(COM, 1, now));
        set
    };
    let mut told = turned();
    told.radio.forget();
    assert_eq!(told.asked(), None);
    assert_eq!(told.shown(), Some([118_000, 121_800]));
    let mut back = turned();
    back.now = Time::START;
    back.wait(STEP);
    assert_eq!(back.shown(), Some([118_000, 121_800]));
}

/// A radio may have a channel between those that the knob knows, and says a little more or less.
#[test]
fn a_frequency_is_named_by_whole_kilohertz() {
    let mut radio = Radio {
        active: 118_004.999_9.into_reading(),
        standby: 117_000.000_1.into_reading(),
        ..Radio::default()
    };
    let expected = Frequencies {
        active: 118_005,
        standby: 117_000,
    };
    assert_eq!(Frequencies::of(&radio), Some(expected));
    radio.standby = Reading::no_data();
    assert_eq!(Frequencies::of(&radio), None);
}
