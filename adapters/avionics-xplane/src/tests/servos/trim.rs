// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The trim, which the motor and the pilot's hand move by the same wheel.

use avionics_afcs::demand::{ServoDemand, TrimDemand};
use avionics_base::readings::TrimWay;
use avionics_base::time::STEP;

use super::{Deck, OVERRIDE, TRIM, by_hand, follow};

/// What the motor moves the trim by in a step, when the crew runs it.
const BY: f64 = 0.06 * 0.02;

/// The deck goes on by a step without a word of X-Plane, as between two of its frames.
fn step(deck: &mut Deck, asked: &ServoDemand) {
    deck.at = deck.at.after(STEP);
    deck.fly(asked).unwrap();
}

/// Where the trim was sent last.
fn sent(deck: &mut Deck) -> Option<f64> {
    let written = deck.written();
    let mut trims = written.iter().filter(|(path, _)| path == TRIM);
    trims.next_back().map(|(_, value)| f64::from(*value))
}

fn close(is: Option<f64>, expected: f64) {
    let is = is.unwrap();
    assert!((is - expected).abs() < 1e-6, "{is} is not {expected}");
}

/// The servos of the ailerons and the elevator are not held for it.
#[test]
fn the_motor_alone_moves_nothing_but_the_trim() {
    for (way, sign) in [(TrimWay::NoseUp, 1.0), (TrimWay::NoseDown, -1.0)] {
        let mut deck = Deck::flying();
        deck.fly(&by_hand(way)).unwrap();
        assert_eq!(deck.written(), [], "no time has gone by yet");
        deck.fly_for(&by_hand(way), 1.0).unwrap();
        assert!(deck.paths().iter().all(|path| path == TRIM));
        close(Some(f64::from(deck.stand_in.get(TRIM))), sign * 0.06);
        assert_eq!(deck.stand_in.get(OVERRIDE), 0.0);
    }
}

/// X-Plane tells of it a frame or two later, and a deck has several steps in one frame. By what is told
/// alone the motor would run slower than it does.
#[test]
fn while_the_motor_runs_the_trim_goes_on_from_what_was_sent() {
    let mut deck = Deck::flying();
    let asked = by_hand(TrimWay::NoseUp);
    deck.stand_in.set(TRIM, 0.1);
    deck.frame();
    deck.fly(&asked).unwrap();
    for _ in 0..10 {
        step(&mut deck, &asked);
    }
    close(sent(&mut deck), 0.1 + 10.0 * BY);
    // The same step again moves nothing, and what was sent stays known.
    deck.fly(&asked).unwrap();
    close(sent(&mut deck), 0.1 + 10.0 * BY);
    step(&mut deck, &asked);
    close(sent(&mut deck), 0.1 + 11.0 * BY);
}

#[test]
fn a_wheel_that_was_put_elsewhere_is_gone_on_from() {
    for (turned, goes_on_from) in [
        (0.019, 0.0),
        (-0.019, 0.0),
        (0.021, 0.021),
        (-0.021, -0.021),
    ] {
        let mut deck = Deck::flying();
        let asked = by_hand(TrimWay::NoseUp);
        deck.stand_in.set(TRIM, 0.1);
        deck.frame();
        deck.fly(&asked).unwrap();
        step(&mut deck, &asked);
        let motor = sent(&mut deck).unwrap();
        deck.stand_in.set(TRIM, (motor + turned) as f32);
        deck.frame();
        deck.fly(&asked).unwrap();
        close(sent(&mut deck), motor + goes_on_from + BY);
    }
}

/// A frame of X-Plane, which is as long as two steps of the deck, and the first of these. What it tells
/// of the trim is two frames old, while the wheel stands where it was written.
fn late(deck: &mut Deck, before: &mut [f32; 2]) {
    deck.stand_in.fly(2.0 * STEP.as_secs_f64());
    deck.stand_in.take().unwrap();
    let is = deck.stand_in.get(TRIM);
    let [told, next] = std::mem::replace(before, [before[1], is]);
    assert!((told - next).abs() < 0.01, "{told} {next}");
    deck.stand_in.set(TRIM, told);
    deck.stand_in.send().unwrap();
    deck.stand_in.set(TRIM, is);
    deck.wait(STEP);
}

/// The motor runs on against the end. By what X-Plane still tells from before, the trim would go back
/// from there again and again.
#[test]
fn a_trim_that_has_come_to_its_end_stays_there_while_the_motor_runs() {
    for (asked, sign) in [
        (by_hand(TrimWay::NoseUp), 1.0),
        (by_hand(TrimWay::NoseDown), -1.0),
        // The elevator has to hold the nose even with all of the trim.
        (follow(0.0, 60.0), 1.0),
        (follow(0.0, -60.0), -1.0),
    ] {
        let mut deck = Deck::flying();
        let begun = (sign * 0.97) as f32;
        deck.stand_in.set(TRIM, begun);
        deck.stand_in.pitch_deg = sign * 50.0;
        let mut before = [begun; 2];
        let mut trims = Vec::new();
        for _ in 0..100 {
            late(&mut deck, &mut before);
            deck.fly(&asked).unwrap();
            trims.extend(sent(&mut deck).map(|trim| trim * sign));
            step(&mut deck, &asked);
            trims.extend(sent(&mut deck).map(|trim| trim * sign));
        }
        assert!(trims.is_sorted(), "{asked:?}: it went back: {trims:?}");
        assert!(trims[0] < 0.98 && trims.ends_with(&[1.0; 20]), "{trims:?}");

        // The motor stands, and the wheel is the pilot's there too.
        let stands = ServoDemand {
            trim: TrimDemand::Off,
            ..asked
        };
        let turned = (sign * 0.99) as f32;
        step(&mut deck, &stands);
        assert_eq!(sent(&mut deck), None, "{asked:?}");
        deck.stand_in.set(TRIM, turned);
        for _ in 0..5 {
            late(&mut deck, &mut before);
            deck.fly(&stands).unwrap();
            assert_eq!(sent(&mut deck), None, "{asked:?}");
        }
        assert_eq!(deck.stand_in.get(TRIM), turned);
    }
}

/// The motor stands, and what it left is worth nothing any more.
#[test]
fn a_wheel_whose_motor_stands_is_the_pilots() {
    let mut deck = Deck::flying();
    let asked = by_hand(TrimWay::NoseUp);
    deck.fly_for(&asked, 1.0).unwrap();
    // The autopilot flies level with nothing to trim.
    deck.stand_in.set(TRIM, 0.0);
    deck.fly_for(&follow(0.0, 2.0), 1.0).unwrap();
    deck.written();
    for turned in [0.01, 0.015] {
        deck.stand_in.set(TRIM, turned);
        deck.frame();
        deck.fly(&follow(0.0, 2.0)).unwrap();
        assert_eq!(sent(&mut deck), None);
        assert_eq!(deck.stand_in.get(TRIM), turned);
    }
    deck.frame();
    deck.fly(&asked).unwrap();
    close(sent(&mut deck), 0.015 + BY);
}

/// Its last step is not held against the wheel.
#[test]
fn the_trim_is_left_where_it_is_when_the_servos_let_go() {
    let mut deck = Deck::flying();
    deck.fly_for(&by_hand(TrimWay::NoseUp), 1.0).unwrap();
    deck.frame();
    let before = deck.stand_in.get(TRIM);
    assert!(before > 0.05);
    deck.written();
    deck.fly(&ServoDemand::default()).unwrap();
    assert_eq!(deck.written(), [], "nothing is held");
    deck.stand_in.set(TRIM, before - 0.01);
    deck.frame();
    deck.fly(&by_hand(TrimWay::NoseUp)).unwrap();
    deck.frame();
    deck.fly(&by_hand(TrimWay::NoseUp)).unwrap();
    close(sent(&mut deck), f64::from(before) - 0.01 + BY);
}

/// In the next flight the trim stands at zero. That X-Plane tells so does not mean that it took nothing.
#[test]
fn a_motor_that_ran_in_the_flight_before_is_not_missed() {
    let mut deck = Deck::flying();
    let asked = by_hand(TrimWay::NoseUp);
    deck.fly_for(&asked, 0.2).unwrap();
    deck.stand_in.clock_s = 0.5;
    deck.stand_in.set(TRIM, 0.0);
    assert!(deck.frame().is_new_flight);
    for _ in 0..50 {
        deck.frame();
    }
    assert_eq!(deck.fly_for(&asked, 0.2), Ok(()));
}

/// Nor is one that the deck has forgotten.
#[test]
fn a_motor_that_nobody_runs_any_more_is_not_missed() {
    let mut deck = Deck::flying();
    let asked = by_hand(TrimWay::NoseUp);
    deck.fly_for(&asked, 0.2).unwrap();
    deck.stand_in.take().unwrap();
    deck.stand_in.set(TRIM, 0.0);
    for _ in 0..80 {
        deck.frame();
    }
    assert_eq!(deck.fly_for(&asked, 0.2), Ok(()));
}
