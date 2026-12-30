// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the servos do in flight.

use avionics_afcs::demand::ServoDemand;
use avionics_base::readings::Axis;

use super::{Deck, OVERRIDE, PITCH, ROLL, TRIM, follow, push};
use crate::FlyError;
use crate::tests::installation;

const ON_GROUND: &str = "sim/flightmodel/failures/onground_any";

/// The whole way round: what X-Plane tells, the law, what is written, and the aircraft that goes by it.
#[test]
fn the_aircraft_comes_to_the_attitude_that_is_asked_for() {
    for (bank, pitch) in [(20.0, 7.0), (-20.0, -3.0)] {
        let mut deck = Deck::flying();
        assert_eq!(deck.fly_for(&follow(bank, pitch), 40.0), Ok(()));
        let lies = [deck.stand_in.roll_deg, deck.stand_in.pitch_deg];
        let off = [lies[0] - bank, lies[1] - pitch].map(f64::abs);
        assert!(off[0] < 0.5 && off[1] < 0.5, "{lies:?}");
        // What the elevator had to hold the trim holds now, and no servo holds much.
        let trim = f64::from(deck.stand_in.get(TRIM));
        assert!(trim * (pitch - 2.0) > 0.0 && trim.abs() > 0.05, "{trim}");
        for axis in [Axis::Roll, Axis::Pitch] {
            let servo = deck.sensed.readings().servo(axis).unwrap();
            let effort = servo.read_at(deck.at).effort.valid().unwrap().0;
            assert!(effort.abs() < 0.11, "{axis:?}: {effort}");
        }
    }
}

#[test]
fn the_places_are_there_before_the_servos_are_held() {
    let mut deck = Deck::flying();
    assert_eq!(deck.written(), [], "nothing is written unasked");
    deck.fly(&follow(20.0, 7.0)).unwrap();
    let written = deck.written();
    let [(roll, right), (pitch, up), (held, on)] = &written[..] else {
        panic!("{written:?}");
    };
    assert_eq!([roll, pitch, held], [ROLL, PITCH, OVERRIDE]);
    assert!(*right > 0.01 && *up > 0.01 && *on == 1.0, "{written:?}");
}

/// A demand holds what is asked of the yaw as well. X-Plane has a servo for it that nobody moves here.
#[test]
fn nothing_else_is_moved() {
    let mut deck = Deck::flying();
    let mut asked = follow(20.0, 7.0);
    asked.yaw = true;
    deck.fly_for(&asked, 10.0).unwrap();
    let mut paths = deck.paths();
    paths.sort_unstable();
    paths.dedup();
    let mut let_be_moved = [OVERRIDE, ROLL, PITCH, TRIM];
    let_be_moved.sort_unstable();
    assert_eq!(paths, let_be_moved);
    let only = ServoDemand {
        power: true,
        yaw: true,
        ..Default::default()
    };
    deck.fly(&only).unwrap();
    deck.written();
    deck.frame();
    deck.fly(&only).unwrap();
    assert_eq!(
        deck.written(),
        [],
        "the yaw alone is nothing to hold them for"
    );
}

#[test]
fn a_push_is_held_while_it_is_felt() {
    let mut deck = Deck::flying();
    deck.fly_for(&push(-30.0, 1.0), 1.0).unwrap();
    assert_eq!(deck.stand_in.get(OVERRIDE), 1.0);
    assert!(deck.stand_in.get(ROLL) < 0.0);
    assert_eq!(
        deck.stand_in.get(PITCH),
        0.0,
        "the other axis is the pilot's"
    );
    assert_eq!(deck.stand_in.get(TRIM), 0.0);
    // The greatest is 0.45, and a five-hundredth of it is below a thousandth of the control.
    deck.fly_for(&push(-30.0, 0.003), 1.0).unwrap();
    assert_eq!(deck.stand_in.get(OVERRIDE), 1.0);
    deck.written();
    deck.frame();
    deck.fly(&push(-30.0, 0.002)).unwrap();
    assert_eq!(deck.written(), super::release());
}

#[test]
fn nothing_is_pushed_on_the_ground() {
    let mut deck = Deck::flying();
    deck.stand_in.set(ON_GROUND, 1.0);
    deck.fly_for(&push(-30.0, 1.0), 1.0).unwrap();
    assert_eq!(deck.written(), []);
    deck.stand_in.set(ON_GROUND, 0.0);
    deck.fly_for(&push(-30.0, 1.0), 1.0).unwrap();
    deck.written();
    deck.stand_in.set(ON_GROUND, 1.0);
    deck.frame();
    deck.fly(&push(-30.0, 1.0)).unwrap();
    assert_eq!(deck.written(), super::release());
}

#[test]
fn an_aircraft_without_servos_has_none_to_move() {
    let mut deck = Deck::with(installation());
    let flown = deck.fly(&follow(20.0, 7.0));
    assert_eq!(flown, Err(FlyError::NoServos));
    drop(deck.xplane);
    deck.stand_in.take().unwrap();
    assert_eq!(deck.stand_in.written, []);
}
