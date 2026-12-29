// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How fast the switch on the yoke runs the pitch trim, and what the servos have to hold.

use avionics_base::readings::{TrimSwitch, TrimWay};

use super::flight::Flight;
use super::given;
use crate::demand::TrimDemand;
use crate::installation::tests::decks::FIRST;
use crate::installation::{TrimPoint, TrimRate};

const fn point(airspeed_kt: f64, rate: f64) -> TrimPoint {
    TrimPoint { airspeed_kt, rate }
}

/// 190-02177-03_b, section 7.5, "Pitch Axis and Trim": the speed of the trim goes by the airspeed.
#[test]
fn the_switch_runs_the_trim_as_fast_as_the_airspeed_allows() {
    let up = TrimSwitch {
        arm: true,
        up: true,
        down: false,
    };
    let points = [point(70.0, 1.0), point(110.0, 0.5), point(160.0, 0.25)];
    let mut slower = FIRST;
    slower.trim_rate = TrimRate::ByAirspeed(points);
    for (of, airspeed_kt, rate) in [
        (FIRST, Some(160.0), 1.0),
        (FIRST, None, 1.0),
        (slower, Some(40.0), 1.0),
        (slower, Some(70.0), 1.0),
        (slower, Some(90.0), 0.75),
        (slower, Some(110.0), 0.5),
        (slower, Some(130.0), 0.4),
        (slower, Some(160.0), 0.25),
        (slower, Some(200.0), 0.25),
        (slower, None, 0.25),
    ] {
        let mut flight = Flight::of(of);
        flight.inputs.yoke = given::switch(up);
        match airspeed_kt {
            Some(kt) => given::airs(&mut flight.inputs, [3_000.0, 0.0], [kt, 0.0]),
            None => flight.inputs.air = None,
        }
        flight.step();
        let demand = flight.autopilot.demand().trim;
        let TrimDemand::ByHand {
            way: TrimWay::NoseUp,
            rate: asked,
        } = demand
        else {
            panic!("{demand:?}");
        };
        assert!((asked - rate).abs() < 1e-9, "{airspeed_kt:?}: {asked}");
    }
}
