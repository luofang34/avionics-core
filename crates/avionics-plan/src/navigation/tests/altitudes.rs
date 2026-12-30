// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! An altitude that is set while the plan is flown.

use avionics_base::navdata::AltitudeLimit::{self, At, AtOrAbove};
use avionics_base::navdata::PointKind;

use super::*;
use crate::CrewAltitude::{self, Level, Off, Own, Published};
use crate::plan::tests::point;
use crate::{Direct, PlanOutcome};

fn set(flown: &mut Small, place: usize, altitude: CrewAltitude) -> PlanOutcome {
    let leg = id(flown, place);
    let command = PlanCommand::SetAltitude { leg, altitude };
    carry_out(flown, &command, &NOWHERE).unwrap()
}

/// At the leg that is flown and at the same one of the plan.
fn both(flown: &Small) -> [Option<AltitudeLimit>; 2] {
    let place = flown.active_place().unwrap();
    let active = flown.active().unwrap();
    [
        active.leg().altitude(),
        flown.plan().legs()[place].altitude(),
    ]
}

#[test]
fn the_leg_that_is_flown_has_it_at_once() {
    let mut flown = small();
    activate(&mut flown, 2, NOWHERE);
    let from = flown.active().unwrap().from();
    let revision = flown.revision();
    for (altitude, counts) in [
        (Own(At(3_000.0)), Some(At(3_000.0))),
        (Off, None),
        (Published, None),
    ] {
        let outcome = set(&mut flown, 2, altitude);
        assert!(outcome.plan_changed);
        assert_eq!(both(&flown), [counts; 2]);
    }
    assert_ne!(flown.revision(), revision);
    assert_eq!(flown.active().unwrap().from(), from);
    // At another leg nothing changes for the one that is flown.
    let outcome = set(&mut flown, 1, Own(At(1_000.0)));
    assert!(outcome.plan_changed && !outcome.active_changed);
    assert_eq!(both(&flown), [None; 2]);
}

#[test]
fn it_takes_the_place_of_that_of_a_direct_course() {
    for altitude in [Own(AtOrAbove(2_000.0)), Off, Published] {
        let mut flown = small();
        let direct = Direct {
            course_deg: Some(40.0),
            altitude: Own(At(3_000.0)),
            before_nm: 5.0,
        };
        let leg = id(&flown, 2);
        let to_it = PlanCommand::DirectTo { leg, direct };
        let _done = carry_out(&mut flown, &to_it, &at(0.5)).unwrap();
        assert_eq!(both(&flown), [Some(At(3_000.0)), None]);
        // That at another leg does not.
        let _done = set(&mut flown, 3, altitude);
        assert_eq!(both(&flown)[0], Some(At(3_000.0)));
        let _done = set(&mut flown, 2, altitude);
        let counts = flown.plan().legs()[2].altitude();
        assert_eq!(both(&flown), [counts; 2]);
        // The course stays, and nothing brings the old altitude back. The new one is not told for a
        // place before the point.
        let left = flown.active().unwrap().direct().unwrap();
        assert_eq!(left.before_nm, 0.0);
        assert_eq!((left.course_deg, left.altitude), (Some(40.0), Published));
        let remove = PlanCommand::Remove(id(&flown, 1));
        let _done = carry_out(&mut flown, &remove, &at(0.5)).unwrap();
        assert_eq!(both(&flown), [counts; 2]);
    }
}

#[test]
fn what_is_refused_changes_nothing() {
    let mut flown = small();
    activate(&mut flown, 2, NOWHERE);
    let before = flown.clone();
    let origin = PlanCommand::SetAltitude {
        leg: id(&flown, 0),
        altitude: Off,
    };
    let refused = carry_out(&mut flown, &origin, &NOWHERE);
    assert_eq!(refused, Err(PlanRefusal::BeginsThere));
    assert!(flown == before);
}

/// The plan has none there, and a direct course back to it can.
#[test]
fn a_direct_course_to_where_the_plan_begins_has_its_own() {
    let mut flown = small();
    let leg = id(&flown, 0);
    activate(&mut flown, 1, NOWHERE);
    let set = |altitude| PlanCommand::SetAltitude { leg, altitude };
    let refused = can(&flown, &set(Off), &NOWHERE);
    assert_eq!(refused, Err(PlanRefusal::BeginsThere));
    let direct = Direct {
        course_deg: Some(40.0),
        altitude: Own(At(3_000.0)),
        before_nm: 5.0,
    };
    let to_it = PlanCommand::DirectTo { leg, direct };
    for (altitude, counts) in [
        (Own(At(2_000.0)), Some(At(2_000.0))),
        (Off, None),
        (Published, None),
    ] {
        let mut flown = flown.clone();
        let _done = carry_out(&mut flown, &to_it, &at(0.5)).unwrap();
        assert_eq!(both(&flown), [Some(At(3_000.0)), None]);
        let plan = flown.plan().clone();
        let outcome = carry_out(&mut flown, &set(altitude), &at(0.5)).unwrap();
        assert!(outcome.active_changed && !outcome.plan_changed);
        assert_eq!(*flown.plan(), plan);
        assert_eq!(both(&flown), [counts, None]);
        let left = flown.active().unwrap().direct().unwrap();
        assert_eq!((left.course_deg, left.before_nm), (Some(40.0), 0.0));
        assert_eq!(left.altitude, altitude);
        // Another change of the plan leaves it to the course.
        let remove = PlanCommand::Remove(id(&flown, 1));
        let _done = carry_out(&mut flown, &remove, &at(0.5)).unwrap();
        assert_eq!(both(&flown), [counts, None]);
        let unsound = can(&flown, &set(Level(1_000)), &at(0.5));
        assert_eq!(unsound, Err(PlanRefusal::NotSound));
        // Without the direct course the plan has none there again, also while it still leads there
        // because nobody knows which leg is near.
        for ends in [
            PlanCommand::CancelDirect,
            PlanCommand::Activate(id(&flown, 1)),
        ] {
            let _done = carry_out(&mut flown, &ends, &NOWHERE).unwrap();
            let refused = can(&flown, &set(altitude), &NOWHERE);
            assert_eq!(refused, Err(PlanRefusal::BeginsThere));
        }
    }
}

#[test]
fn a_point_outside_the_plan_that_is_flown_to_can_have_one() {
    let mut flown = small();
    let direct = Direct {
        course_deg: Some(40.0),
        altitude: Own(At(3_000.0)),
        before_nm: 5.0,
    };
    let point = point("ASIDE", PointKind::Fix, 1.5, 1.0);
    let command = PlanCommand::DirectToPoint { point, direct };
    let _done = carry_out(&mut flown, &command, &at(0.5)).unwrap();
    let plan = flown.plan().clone();
    let leg = flown.active().unwrap().leg().id();
    for (altitude, counts) in [(Level(120), Some(At(12_000.0))), (Off, None)] {
        let command = PlanCommand::SetAltitude { leg, altitude };
        let outcome = carry_out(&mut flown, &command, &at(0.5)).unwrap();
        assert!(outcome.active_changed && !outcome.plan_changed);
        let active = flown.active().unwrap();
        assert_eq!(active.leg().altitude(), counts);
        let direct = active.direct().unwrap();
        assert_eq!((direct.course_deg, direct.before_nm), (Some(40.0), 0.0));
        assert_eq!(direct.altitude, Published);
        assert_eq!(*flown.plan(), plan);
    }
    let altitude = Level(1_000);
    let command = PlanCommand::SetAltitude { leg, altitude };
    assert_eq!(can(&flown, &command, &at(0.5)), Err(PlanRefusal::NotSound));
    // Once another one is flown to it is gone.
    activate(&mut flown, 1, NOWHERE);
    let altitude = Off;
    let command = PlanCommand::SetAltitude { leg, altitude };
    assert_eq!(can(&flown, &command, &at(0.5)), Err(PlanRefusal::NoSuchLeg));
}
