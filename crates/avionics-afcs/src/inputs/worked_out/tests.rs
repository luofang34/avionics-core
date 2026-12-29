// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use core::time::Duration;

use avionics_base::readings::{Failure, Message, Part, Range, Unit, UnitKind};
use avionics_base::time::Time;

use super::*;

fn reading<Q: Quantity>(value: f64) -> Reading<Q> {
    Reading::measured(value, Range::new(-10_000.0, 10_000.0).unwrap())
}

/// What a deck works out grows old like what a unit measures: each of its readings, after its
/// time and not before.
#[test]
fn what_is_worked_out_is_not_read_when_it_is_too_old() {
    let made = Time::from_micros(5_000_000);
    let unit = Unit {
        kind: UnitKind::AirData,
        number: 1,
    };
    let of_air = WorkedOut {
        altitude: reading(3_000.0),
        true_airspeed: reading(120.0),
        acceleration: reading(-0.5),
    };
    let of_ground = AboveGround {
        height: reading(800.0),
    };
    let of_air = Message::worked_out(Part::AirData, unit, made, [], of_air);
    let of_ground = Message::worked_out(Part::Terrain, unit, made, [], of_ground);
    let warning = Stall {
        warns: Reading::told(true),
    };
    let warning = Message::measured(made, UnitKind::EngineInterface, 1, warning);
    let states = |millis| {
        let now = made.after(Duration::from_millis(millis));
        let air = of_air.read_at(now);
        let air = [
            air.altitude.state(),
            air.true_airspeed.state(),
            air.acceleration.state(),
        ];
        let height = of_ground.read_at(now).height.state();
        (air, height, warning.read_at(now).warns.state())
    };
    let silent = State::Failed(Failure::Silent);
    let (valid, no_data) = (State::Valid, State::NoData);
    assert_eq!(states(500), ([valid; 3], valid, valid));
    assert_eq!(states(501), ([no_data; 3], valid, no_data));
    assert_eq!(states(1_001), ([silent; 3], valid, silent));
    assert_eq!(states(2_001), ([silent; 3], no_data, silent));
    assert_eq!(states(4_001), ([silent; 3], silent, silent));
}
