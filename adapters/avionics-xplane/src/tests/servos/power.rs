// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the servos hang on. Whether they are moved goes by the same as what they say.

use avionics_base::readings::{Axis, Failure, State, Volts};

use super::{Deck, OVERRIDE, POWER, follow, release};
use crate::tests::with_servos;
use crate::{FlyError, Installation, ServoSupply, Supplies, Supply};

const COMPUTER_FAILS: &str = "sim/operation/failures/rel_otto";

fn hang_on(servos: Option<ServoSupply>) -> Installation {
    Installation {
        supplies: Supplies {
            servos,
            ..Supplies::UNSAID
        },
        ..with_servos()
    }
}

/// They are flown for a second, and it is told whether they are ready.
fn flown(deck: &mut Deck) -> (State, Result<(), FlyError>) {
    let flown = deck.fly_for(&follow(20.0, 7.0), 1.0);
    let readings = deck.sensed.readings();
    let servo = readings.servo(Axis::Roll).unwrap().read_at(deck.at);
    (servo.is_ready.state(), flown)
}

/// X-Plane has no autopilot in this aircraft, or is too old to tell of one.
#[test]
fn servos_on_a_bus_need_no_autopilot_of_x_plane() {
    let least = Volts(9.0);
    let bus = Supply { buses: &[2], least };
    let mut deck = Deck::with(hang_on(Some(ServoSupply::Buses(bus))));
    deck.stand_in.lacks.insert(POWER.to_owned());
    deck.stand_in.set(COMPUTER_FAILS, 6.0);
    assert_eq!(flown(&mut deck), (State::Valid, Ok(())));
    assert_eq!(deck.stand_in.get(OVERRIDE), 1.0);

    deck.stand_in.volts = [28.0, 8.0];
    deck.written();
    assert_eq!(flown(&mut deck), (State::NoData, Err(FlyError::NoPower)));
    assert_eq!(deck.written(), release(), "once");

    deck.stand_in.volts = [0.0, 24.0];
    assert_eq!(flown(&mut deck), (State::Valid, Ok(())));
}

#[test]
fn servos_on_the_autopilot_of_x_plane_work_no_longer_than_it() {
    let autopilot = Some(ServoSupply::Autopilot);
    let failed = State::Failed(Failure::Told);
    for (power, fails, says) in [(0.0, 0.0, State::NoData), (1.0, 6.0, failed)] {
        let mut deck = Deck::with(hang_on(autopilot));
        assert_eq!(flown(&mut deck), (State::Valid, Ok(())));
        deck.stand_in.set(POWER, power);
        deck.stand_in.set(COMPUTER_FAILS, fails);
        deck.written();
        assert_eq!(flown(&mut deck), (says, Err(FlyError::NoPower)));
        assert_eq!(deck.written(), release(), "once");
    }
}

/// As every other unit of which the deck says nothing.
#[test]
fn servos_of_which_no_supply_is_said_are_moved_whatever_has_power() {
    let mut deck = Deck::with(hang_on(None));
    deck.stand_in.set(POWER, 0.0);
    deck.stand_in.volts = [0.0; 2];
    assert_eq!(flown(&mut deck), (State::Valid, Ok(())));
}
