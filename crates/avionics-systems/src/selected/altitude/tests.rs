// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use super::*;

const BETWEEN: [i32; 2] = [-1_000, 45_000];

const fn by(clicks: i8, each_ft: i32) -> Clicks {
    Clicks { clicks, each_ft }
}

/// One with 5,000 ft.
fn selected() -> SelectedAltitude {
    let mut selected = SelectedAltitude::default();
    selected.turn(by(5, 1_000), BETWEEN, None);
    assert_eq!(selected.feet(), Some(5_000));
    selected
}

fn at(seconds: u64) -> Time {
    Time::from_micros(seconds * 1_000_000)
}

fn feet(altitude: i32) -> Option<Feet> {
    Some(Feet(f64::from(altitude)))
}

#[test]
fn a_knob_turns_it_in_its_steps_and_stops_at_both_ends() {
    let mut selected = selected();
    selected.turn(by(-2, 100), BETWEEN, feet(9_000));
    assert_eq!(
        selected.feet(),
        Some(4_800),
        "it is not counted from the altitude again"
    );
    selected.turn(by(i8::MAX, 1_000), BETWEEN, None);
    assert_eq!(selected.feet(), Some(45_000));
    selected.turn(by(i8::MIN, 1_000), BETWEEN, None);
    assert_eq!(selected.feet(), Some(-1_000));
}

#[test]
fn the_first_click_is_counted_from_the_hundred_next_to_the_altitude() {
    let first = |altitude, clicks| {
        let mut selected = SelectedAltitude::default();
        selected.turn(by(clicks, 100), BETWEEN, altitude);
        selected.feet()
    };
    assert_eq!(first(feet(2_349), 1), Some(2_400));
    assert_eq!(first(feet(2_350), 1), Some(2_500));
    assert_eq!(first(feet(-349), 1), Some(-200));
    assert_eq!(first(feet(-350), 1), Some(-300));
    assert_eq!(first(None, -1), Some(-100));
    assert_eq!(first(Some(Feet(f64::NAN)), 1), Some(100));
    assert_eq!(first(feet(2_349), 0), None);
}

#[test]
fn the_alerter_calls_at_each_of_its_marks_and_for_five_seconds() {
    let mut selected = selected();
    let mut after = |seconds, altitude| {
        selected.step(at(seconds), feet(altitude));
        (selected.stage(), selected.flashes())
    };
    assert_eq!(after(0, 3_999), (Stage::Far, false));
    assert_eq!(after(1, 4_000), (Stage::Approaching, true));
    assert_eq!(after(5, 4_100), (Stage::Approaching, true));
    assert_eq!(after(6, 4_200), (Stage::Approaching, false));
    assert_eq!(after(7, 4_800), (Stage::Reached, true));
    assert_eq!(after(20, 5_200), (Stage::Reached, false));
    assert_eq!(after(21, 5_201), (Stage::Left, true));
    assert_eq!(
        after(30, 9_000),
        (Stage::Left, false),
        "it says so until it is back"
    );
    assert_eq!(after(31, 5_000), (Stage::Reached, true));
}

#[test]
fn an_approach_that_is_given_up_is_far_again_and_does_not_flash() {
    let mut selected = selected();
    for (seconds, altitude, wanted) in [
        (0, 3_000, (Stage::Far, false)),
        (1, 4_500, (Stage::Approaching, true)),
        (2, 3_900, (Stage::Far, false)),
    ] {
        selected.step(at(seconds), feet(altitude));
        assert_eq!((selected.stage(), selected.flashes()), wanted);
    }
}

#[test]
fn where_the_aircraft_is_already_does_not_flash() {
    for (altitude, stage) in [(5_000, Stage::Reached), (5_500, Stage::Approaching)] {
        let mut selected = selected();
        selected.step(at(0), feet(altitude));
        assert_eq!((selected.stage(), selected.flashes()), (stage, false));
    }
}

#[test]
fn a_change_starts_it_anew_and_a_turn_against_the_end_does_not() {
    let mut selected = selected();
    selected.turn(by(40, 1_000), BETWEEN, None);
    selected.step(at(0), feet(44_000));
    selected.step(at(1), feet(45_000));
    let before = selected;
    assert_eq!((before.stage(), before.flashes()), (Stage::Reached, true));
    selected.turn(by(1, 1_000), BETWEEN, None);
    selected.turn(by(0, 1_000), BETWEEN, None);
    assert_eq!(selected, before);
    selected.turn(by(-1, 100), BETWEEN, None);
    assert_eq!((selected.stage(), selected.flashes()), (Stage::Far, false));
    selected.step(at(2), feet(45_000));
    assert_eq!(
        (selected.stage(), selected.flashes()),
        (Stage::Reached, false)
    );
}

#[test]
fn without_an_altitude_it_starts_anew() {
    for none in [None, Some(Feet(f64::NAN))] {
        let mut selected = selected();
        selected.step(at(0), feet(5_000));
        selected.step(at(1), none);
        assert_eq!((selected.stage(), selected.flashes()), (Stage::Far, false));
        selected.step(at(2), feet(9_000));
        assert_eq!((selected.stage(), selected.flashes()), (Stage::Far, false));
        assert_eq!(selected.feet(), Some(5_000));
    }
}

#[test]
fn a_clock_that_is_set_back_does_not_let_it_flash_for_ever() {
    let mut selected = selected();
    selected.step(at(100), feet(4_700));
    selected.step(at(101), feet(4_900));
    selected.step(at(10), feet(4_900));
    assert!(selected.flashes());
    selected.step(at(15), feet(4_900));
    assert!(!selected.flashes());
}

/// Another display takes it over at every moment of a flight past the altitude, and is never apart.
#[test]
fn one_that_is_handed_on_goes_on_as_the_other_does() {
    let mut own = selected();
    let climb = (0..60).map(|second| (second, 3_500 + 50 * second as i32));
    let away = (60..120).map(|second| (second, 6_450 - 25 * (second as i32 - 60)));
    let mut calls = 0;
    for (second, altitude) in climb.chain(away) {
        let mut other = SelectedAltitude::from(KeptAltitude::from(own));
        assert_eq!(other, own);
        other.step(at(second), feet(altitude));
        let flashed = own.flashes();
        own.step(at(second), feet(altitude));
        assert_eq!(other, own, "{altitude} ft");
        calls += u32::from(own.flashes() && !flashed);
    }
    assert_eq!(calls, 4, "near, there, left and there again");
}
