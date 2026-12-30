// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When the servos are let go of. X-Plane would hold them where they are for as long as it flies.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use avionics_afcs::demand::ServoDemand;
use avionics_base::readings::{Reading, Yoke};
use avionics_base::time::STEP;

use super::{Deck, NO_HANDS, OVERRIDE, PITCH, POWER, ROLL, TRIM, follow, push, release};
use crate::{FlyError, LATE, LinkError, Simulation, StandIn, XPlane};

const HELD: Yoke = Yoke {
    disconnect: Reading::told(true),
    ..NO_HANDS
};

/// The servos fly, and what they have written until now is forgotten. The trim has been moved.
fn flown() -> Deck {
    let mut deck = Deck::flying();
    deck.fly_for(&follow(20.0, 7.0), 5.0).unwrap();
    assert_eq!(deck.stand_in.get(OVERRIDE), 1.0);
    assert_ne!(deck.stand_in.get(TRIM), 0.0);
    deck.written();
    deck
}

/// They have been let go of, once, in the right order, and the trim has been left where it was.
fn is_let_go(deck: &mut Deck, why: &str) {
    assert_eq!(deck.written(), release(), "{why}");
}

#[test]
fn servos_that_are_asked_for_nothing_let_go() {
    let without_power = ServoDemand {
        power: false,
        ..follow(20.0, 7.0)
    };
    for (asked, yoke, why) in [
        (ServoDemand::default(), NO_HANDS, "nothing is asked"),
        (without_power, NO_HANDS, "it has no power"),
        (follow(20.0, 7.0), HELD, "the button is held"),
        (push(-30.0, 1.0), HELD, "the button is held against a push"),
        (follow(f64::NAN, 7.0), NO_HANDS, "it is no number"),
    ] {
        let mut deck = flown();
        deck.frame();
        assert_eq!(deck.fly_with(&asked, &yoke), Ok(()), "{why}");
        is_let_go(&mut deck, why);
        // X-Plane has heard it, and is told no more.
        for _ in 0..20 {
            deck.frame();
            deck.fly_with(&asked, &yoke).unwrap();
        }
        assert_eq!(deck.written(), [], "{why}");
    }
}

#[test]
fn servos_without_an_attitude_to_go_by_let_go() {
    let mut deck = flown();
    deck.frame();
    let mut blind = deck.seen();
    blind.attitude = None;
    let flown = (deck.xplane).fly(&follow(20.0, 7.0), &NO_HANDS, &blind, deck.now);
    assert_eq!(flown, Ok(()));
    is_let_go(&mut deck, "blind");
}

#[test]
fn servos_without_power_let_go_and_engage_when_it_is_back() {
    let mut deck = flown();
    deck.stand_in.set(POWER, 0.0);
    deck.frame();
    assert_eq!(deck.fly(&follow(20.0, 7.0)), Err(FlyError::NoPower));
    is_let_go(&mut deck, "no power");
    let [mut without_power, mut only_yaw] = [follow(20.0, 7.0), ServoDemand::default()];
    without_power.power = false;
    (only_yaw.power, only_yaw.yaw) = (true, true);
    for (asked, yoke) in [
        (ServoDemand::default(), NO_HANDS),
        (follow(20.0, 7.0), HELD),
        (without_power, NO_HANDS),
        (only_yaw, NO_HANDS),
    ] {
        assert_eq!(
            deck.fly_with(&asked, &yoke),
            Ok(()),
            "it needs none: {asked:?}"
        );
    }
    deck.stand_in.set(POWER, 1.0);
    deck.frame();
    assert_eq!(deck.fly(&follow(20.0, 7.0)), Ok(()));
    assert_eq!(deck.stand_in.get(OVERRIDE), 0.0);
    deck.frame();
    assert_eq!(deck.stand_in.get(OVERRIDE), 1.0);
}

/// Nobody asks: the turn alone does it.
#[test]
fn servos_let_go_while_x_plane_does_not_fly() {
    for (path, simulation) in [
        ("sim/time/paused", Simulation::Paused),
        ("sim/time/is_in_replay", Simulation::Replays),
    ] {
        let mut deck = flown();
        deck.stand_in.set(path, 1.0);
        assert_eq!(deck.say().simulation, simulation);
        is_let_go(&mut deck, path);
        assert_eq!(deck.fly(&follow(20.0, 7.0)), Err(FlyError::NoFlight));
        assert_eq!(deck.written(), [], "{path}");
        deck.stand_in.set(path, 0.0);
        deck.frame();
        assert_eq!(deck.fly(&follow(20.0, 7.0)), Ok(()), "it goes on: {path}");
    }
}

#[test]
fn servos_let_go_in_a_silence() {
    let mut deck = flown();
    assert_eq!(deck.wait(LATE).simulation, Simulation::Flies);
    assert_eq!(deck.written(), [], "it may be a late frame");
    let turn = deck.wait(Duration::from_millis(1));
    assert_eq!(turn.simulation, Simulation::StandsStill);
    is_let_go(&mut deck, "a silence");

    // The deck may notice it between two turns.
    let mut deck = flown();
    deck.now += LATE + Duration::from_millis(1);
    assert_eq!(deck.fly(&follow(20.0, 7.0)), Err(FlyError::NoFlight));
    is_let_go(&mut deck, "a silence between two turns");
}

#[test]
fn servos_let_go_when_another_flight_begins() {
    let mut deck = flown();
    deck.stand_in.clock_s = 0.5;
    let turn = deck.frame();
    assert_eq!(
        (turn.simulation, turn.is_new_flight),
        (Simulation::Flies, true)
    );
    is_let_go(&mut deck, "another flight");
}

/// A deck that goes on listening and has forgotten the servos would leave the aircraft with them.
#[test]
fn servos_that_nobody_flies_any_more_let_go() {
    let mut deck = flown();
    for _ in 0..LATE.as_millis() / STEP.as_millis() {
        deck.frame();
    }
    assert_eq!(deck.written(), [], "a deck may be late, too");
    deck.frame();
    is_let_go(&mut deck, "forgotten");
}

/// The end of the program, by itself or by an error.
#[test]
fn servos_let_go_when_the_program_ends() {
    let end: [fn(XPlane) -> Result<(), LinkError>; 3] = [
        |xplane| {
            drop(xplane);
            Ok(())
        },
        |_xplane| {
            let address = "192.0.2.1:49000".parse().unwrap();
            Err(LinkError::Elsewhere { address })?;
            Ok(())
        },
        |_xplane| panic!("the deck has a mistake in it"),
    ];
    for (nth, end) in end.into_iter().enumerate() {
        let Deck {
            mut stand_in,
            xplane,
            ..
        } = flown();
        let ended = catch_unwind(AssertUnwindSafe(|| end(xplane)));
        assert_eq!(ended.is_err(), nth == 2);
        stand_in.take().unwrap();
        assert_eq!(stand_in.written, release(), "{nth}");
        assert!(!stand_in.is_asked(), "it listens no more, either");
    }
}

#[test]
fn a_program_that_has_let_go_long_ago_writes_nothing_at_its_end() {
    let mut deck = flown();
    deck.fly(&ServoDemand::default()).unwrap();
    for _ in 0..5 {
        deck.frame();
    }
    deck.written();
    let mut stand_in = deck.stand_in;
    drop(deck.xplane);
    stand_in.take().unwrap();
    assert_eq!(stand_in.written, []);
}

/// It is said again until X-Plane says so, for a datagram can be lost. Not for ever: somebody else may
/// have them.
#[test]
fn letting_go_that_x_plane_has_not_heard_is_said_again() {
    let mut deck = flown();
    deck.fly(&ServoDemand::default()).unwrap();
    is_let_go(&mut deck, "nothing is asked");
    let mut said = 0;
    for _ in 0..30 {
        deck.stand_in.set(OVERRIDE, 1.0);
        deck.frame();
        said += deck.written().len();
    }
    assert_eq!(said, 10 * release().len());
}

/// It ends before X-Plane has said that it has heard it, so it is said again.
#[test]
fn a_program_that_has_just_let_go_says_so_once_more_at_its_end() {
    let mut deck = flown();
    deck.fly(&ServoDemand::default()).unwrap();
    is_let_go(&mut deck, "nothing is asked");
    let mut stand_in = deck.stand_in;
    drop(deck.xplane);
    stand_in.take().unwrap();
    assert_eq!(stand_in.written, release());
}

/// What the servos held before a pause was for the flight as it was then.
#[test]
fn servos_that_have_let_go_begin_anew() {
    for asked in [follow(20.0, 2.0), push(-30.0, 1.0)] {
        let begins = |deck: &mut Deck| {
            deck.written();
            deck.fly(&asked).unwrap();
            let written = deck.written();
            [ROLL, PITCH].map(|path| {
                let place = written.iter().find(|(its, _)| its == path);
                place.unwrap().1
            })
        };
        let mut deck = Deck::flying();
        let first = begins(&mut deck);
        deck.fly_for(&asked, 3.0).unwrap();
        deck.stand_in.set("sim/time/paused", 1.0);
        assert_eq!(deck.say().simulation, Simulation::Paused);
        deck.stand_in.set("sim/time/paused", 0.0);
        deck.stand_in.take().unwrap();
        (deck.stand_in.roll_deg, deck.stand_in.pitch_deg) = (0.0, 2.0);
        deck.frame();
        for (place, first) in begins(&mut deck).into_iter().zip(first) {
            assert!(
                (place - first).abs() < 1e-5,
                "{asked:?}: {place}, not {first}"
            );
        }
    }
}

/// A program that was killed has left them held. The button takes them from whoever has them, and nothing
/// else does.
#[test]
fn servos_that_somebody_else_left_held_are_let_go_of_by_the_button() {
    let mut deck = Deck::flying();
    deck.stand_in.set(OVERRIDE, 1.0);
    deck.stand_in.set(ROLL, 0.3);
    deck.frame();
    deck.fly(&ServoDemand::default()).unwrap();
    assert_eq!(deck.written(), [], "they may be another program's");
    deck.fly_with(&ServoDemand::default(), &HELD).unwrap();
    is_let_go(&mut deck, "the button is held");
    for _ in 0..5 {
        deck.frame();
        deck.fly_with(&ServoDemand::default(), &HELD).unwrap();
    }
    assert_eq!(deck.written(), []);
}

/// What X-Plane does not have it sends as zero, and it says nothing of what is written there.
#[test]
fn servos_that_x_plane_does_not_have_are_not_flown() {
    for lacks in [OVERRIDE, ROLL, PITCH, TRIM] {
        let mut deck = Deck::flying();
        deck.stand_in.lacks.insert(lacks.to_owned());
        let asked = follow(20.0, 7.0);
        assert_eq!(deck.fly_for(&asked, 0.7), Ok(()), "{lacks}: it may be late");
        assert_eq!(
            deck.fly_for(&asked, 20.0),
            Err(FlyError::NotTaken),
            "{lacks}"
        );
        deck.stand_in.take().unwrap();
        let last = deck.stand_in.written.iter().rev().take(3).rev();
        assert!(last.eq(&release()), "{lacks}");
        deck.written();
        // It is not tried again and again.
        deck.frame();
        for _ in 0..50 {
            deck.frame();
            assert_eq!(deck.fly(&asked), Err(FlyError::NotTaken), "{lacks}");
        }
        assert!(!deck.paths().contains(&TRIM.to_owned()), "{lacks}");
        assert_eq!(deck.stand_in.get(OVERRIDE), 0.0, "{lacks}");
        // Whoever engages it again may have loaded another aircraft.
        deck.stand_in.lacks.clear();
        deck.fly(&ServoDemand::default()).unwrap();
        assert_eq!(deck.fly(&asked), Ok(()), "{lacks}");
        assert_eq!(deck.fly_for(&asked, 20.0), Ok(()), "{lacks}");
    }
}

/// An aircraft that lies as it is to lie needs nothing of its servos. That they stand at zero is right then,
/// and that nobody holds them is not.
#[test]
fn servos_that_have_nothing_to_do_are_held_all_the_same() {
    let asked = follow(0.0, 2.0);
    let mut deck = Deck::flying();
    assert_eq!(deck.fly_for(&asked, 5.0), Ok(()));
    let places = [ROLL, PITCH].map(|path| deck.stand_in.get(path).abs());
    assert!(places.iter().all(|place| *place < 0.001), "{places:?}");
    let mut deck = Deck::flying();
    deck.stand_in.lacks.insert(OVERRIDE.to_owned());
    assert_eq!(deck.fly_for(&asked, 5.0), Err(FlyError::NotTaken));
    // Whoever asks anew is not refused for what was before.
    deck.fly(&ServoDemand::default()).unwrap();
    assert_eq!(deck.fly(&asked), Ok(()));
}

/// So it is in an X-Plane that is older than the dataref.
#[test]
fn servos_of_whose_power_x_plane_does_not_tell_are_not_flown() {
    let mut deck = Deck::flying();
    deck.stand_in.lacks.insert(POWER.to_owned());
    deck.frame();
    assert_eq!(deck.fly(&follow(20.0, 7.0)), Err(FlyError::NoPower));
    assert_eq!(deck.written(), []);
}

#[test]
fn servos_that_stand_nowhere_are_not_flown() {
    for odd in [ROLL, PITCH, TRIM] {
        let mut deck = flown();
        deck.stand_in.set(odd, f32::NAN);
        deck.frame();
        assert_eq!(
            deck.fly(&follow(20.0, 7.0)),
            Err(FlyError::NotKnown),
            "{odd}"
        );
        is_let_go(&mut deck, odd);
    }
}

/// The record that is there may still tell where they stood before they were let go of.
#[test]
fn servos_that_have_just_let_go_begin_at_nothing() {
    let mut deck = flown();
    deck.stand_in.set(ROLL, 0.4);
    deck.stand_in.set(PITCH, 0.4);
    deck.frame();
    deck.fly(&ServoDemand::default()).unwrap();
    deck.written();
    deck.at = deck.at.after(STEP);
    let lies = [deck.stand_in.roll_deg, deck.stand_in.pitch_deg];
    deck.fly(&follow(lies[0], lies[1])).unwrap();
    for (path, value) in deck.written().iter().take(2) {
        assert!(value.abs() < 0.05, "{path}: {value}");
    }
}

/// X-Plane keeps where they were put, and nothing of it is flown while nobody holds them.
#[test]
fn servos_that_nobody_holds_begin_at_nothing() {
    let mut deck = Deck::flying();
    deck.stand_in.set(ROLL, 0.4);
    deck.stand_in.set(PITCH, 0.4);
    deck.frame();
    deck.fly(&follow(0.0, 2.0)).unwrap();
    for (path, value) in deck.written().iter().take(2) {
        assert!(value.abs() < 0.05, "{path}: {value}");
    }
}

/// So a program that writes anything else is found out by its tests.
#[test]
fn a_stand_in_lets_no_other_servo_be_moved() {
    let mut stand_in = StandIn::start().unwrap();
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let datagram = crate::wire::write("sim/joystick/servo_heading_ratio", 0.1);
    socket.send_to(&datagram, stand_in.address()).unwrap();
    assert!(stand_in.take().is_err());
    assert_eq!(stand_in.written, []);
}
