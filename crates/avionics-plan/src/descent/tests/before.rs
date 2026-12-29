// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! With a direct course the crew can say that its altitude is to be reached so far before the point.

use avionics_base::navdata::PointKind;

use super::*;
use crate::Direct;
use crate::plan::tests::point;

const FIVE: Direct = Direct {
    altitude: CrewAltitude::Own(At(4_000.0)),
    before_nm: 5.0,
    ..Direct::STRAIGHT
};

fn go(flown: &mut Small, command: &PlanCommand) {
    let _done = carry_out(flown, command, &at(0.5)).unwrap();
}

/// So far before the second point, and as high above its altitude.
fn before_two(nm: f64, ft: f64) -> Aircraft {
    aircraft(2.0 - nm / degree_nm(), 4_000.0 + ft)
}

#[test]
fn the_path_ends_so_far_before_the_point() {
    let to_leg = |flown: &Small| PlanCommand::DirectTo {
        leg: id(flown, 2),
        direct: FIVE,
    };
    let elsewhere = PlanCommand::DirectToPoint {
        point: point("ELSE", PointKind::Fix, 2.0, 0.0),
        direct: FIVE,
    };
    for is_in_plan in [true, false] {
        let mut flown = north(&[(1, 9_000.0), (2, 3_000.0)]);
        let command = if is_in_plan {
            to_leg(&flown)
        } else {
            elsewhere.clone()
        };
        go(&mut flown, &command);
        let mut path = path();
        let descent = path
            .step(&flown, &before_two(35.0, 2_000.0), wanted)
            .unwrap();
        assert_eq!(descent.crossing.ft, 4_000.0);
        near(descent.to_go_nm * 100.0, 3_000.0);
        near(descent.top_nm, 30.0 - 2_000.0 / USUAL_FT_NM);
        // Both the steepest path and one that begins at once end there too.
        assert!(path.step(&flown, &before_two(6.0, 880.0), wanted).is_ok());
        let high = path.step(&flown, &before_two(6.0, 900.0), wanted);
        assert!(matches!(high, Err(NoDescent::Unable(_))), "{high:?}");
        let leg = flown.active().unwrap().leg().id();
        let here = before_two(15.0, 2_000.0);
        path.fly_direct(leg, &flown, &here, wanted).unwrap();
        let descent = path.step(&flown, &here, wanted).unwrap();
        near(descent.path_fpm.unwrap(), 400.0);
    }
}

/// The altitude counts up to the point, and the way down to the next one begins there: nowhere before the point does
/// it lead below the altitude there, however near the next one is.
#[test]
fn behind_that_place_the_altitude_still_counts_at_the_point() {
    let mut flown = small();
    let ahead = at(2.0 + 10.0 / degree_nm()).at.unwrap();
    let near_by = point("NEAR", PointKind::Fix, ahead.lat_deg, ahead.lon_deg);
    let insert = PlanCommand::Insert {
        point: near_by,
        before: Some(id(&flown, 3)),
    };
    go(&mut flown, &insert);
    set(&mut flown, 3, 1_000.0);
    let direct = FIVE;
    let leg = id(&flown, 2);
    go(&mut flown, &PlanCommand::DirectTo { leg, direct });
    let mut path = path();
    let on_it = path.step(&flown, &before_two(6.0, 100.0), wanted).unwrap();
    assert_eq!(on_it.crossing.leg, leg);
    near(on_it.to_go_nm * 100.0, 100.0);
    let next = on_it.next.unwrap();
    assert_eq!(next.leg, id(&flown, 3));
    // Three thousand feet in the ten miles behind the point are steeper than the usual path, and in fifteen not.
    let angle = angle_deg(3_000.0, 10.0);
    assert!(angle > 2.5 && angle_deg(3_000.0, 15.0) < 2.5);
    near(next.angle_deg * 100.0, angle * 100.0);
    for nm in [4.9, 4.0, 0.5] {
        let behind = path.step(&flown, &before_two(nm, 0.0), wanted).unwrap();
        assert_eq!((behind.crossing.leg, behind.crossing.ft), (leg, 4_000.0));
        near(behind.to_go_nm * 100.0, nm * 100.0);
        assert_eq!(behind.next, Some(next));
    }
}

/// An aircraft that begins there is led to the point, and so is one that was too high for the place.
#[test]
fn within_that_distance_the_altitude_is_reached_at_the_point() {
    let mut flown = small();
    let (leg, direct) = (id(&flown, 2), FIVE);
    go(&mut flown, &PlanCommand::DirectTo { leg, direct });
    let mut path = path();
    let high = path.step(&flown, &before_two(5.5, 900.0), wanted);
    assert!(matches!(high, Err(NoDescent::Unable(_))), "{high:?}");
    for nm in [4.9, 3.0] {
        let here = before_two(nm, 900.0);
        let descent = path.step(&flown, &here, wanted).unwrap();
        assert_eq!((descent.crossing.leg, descent.unable), (leg, None));
        near(descent.to_go_nm * 100.0, nm * 100.0);
        path.fly_direct(leg, &flown, &here, wanted).unwrap();
    }
    let beyond = path.step(&flown, &before_two(-0.5, 900.0), wanted);
    assert!(beyond.is_err(), "{beyond:?}");
}
