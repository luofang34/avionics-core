// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! An aircraft that comes down along its plan.

use super::*;
use crate::navigation::tests::underway::{Flight, STEP_NM, corner};

/// Round a right angle, with an altitude at the corner and one behind it. The aircraft does what the path says,
/// as an autopilot would.
#[test]
fn an_aircraft_that_keeps_to_the_path_crosses_each_point_at_its_altitude() {
    let mut plan = corner();
    for (place, ft) in [(1, 4_000.0), (2, 2_000.0), (3, 1_500.0)] {
        set(&mut plan, place, ft);
    }
    activate(&mut plan, 1, NOWHERE);
    let mut flight = Flight::new(plan, 0.0, 0.0, 0.0);
    let (mut path, mut altitude_ft) = (path(), 6_000.0);
    let (mut crossed, mut last) = (Vec::new(), None);
    for _ in 0..2_000 {
        flight.fly(STEP_NM);
        let here = Aircraft {
            at: Some(flight.at),
            altitude_ft: Some(altitude_ft),
            ground_kt: Some(120.0),
        };
        let Ok(descent) = path.step(&flight.plan, &here, wanted) else {
            break;
        };
        let leg = descent.crossing.leg;
        if last.replace(leg).is_some_and(|before| before != leg) {
            crossed.push(altitude_ft);
        }
        if descent.top_nm <= 0.0 {
            let down_ft = STEP_NM * feet_per_nm(descent.crossing.angle_deg);
            // It closes on the path by no more than half as fast again.
            altitude_ft -= down_ft + descent.above_path_ft.clamp(0.0, down_ft / 2.0);
        }
        // A turn is shorter than the two sides of its corner, and no more.
        assert!(descent.above_path_ft < 60.0, "{descent:?} at {altitude_ft}");
    }
    crossed.push(altitude_ft);
    let wanted = [4_000.0, 2_000.0, 1_500.0];
    assert_eq!(crossed.len(), wanted.len(), "{crossed:?}");
    for (is, wanted) in crossed.iter().zip(wanted) {
        assert!((is - wanted).abs() < 30.0, "{crossed:?}");
    }
}
