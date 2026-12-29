// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Altitudes of the crew at the legs of a plan.

use avionics_base::navdata::AltitudeLimit::{self, At, AtOrAbove, AtOrBelow, Between};

use super::*;
use crate::CrewAltitude::{self, Level, Off, Own, Published};
use crate::{Inverting, StoredAltitude, StoredPlan};

fn altitudes(plan: &Small) -> Vec<Option<AltitudeLimit>> {
    plan.legs().iter().map(PlanLeg::altitude).collect()
}

fn set(plan: &mut Small, place: usize, altitude: CrewAltitude) {
    plan.set_altitude(plan.legs()[place].id(), altitude)
        .unwrap();
}

/// An arrival to BBBB with a published altitude at its second point.
fn arrival(plan: &mut Small, numbers: &mut Numbers) {
    let mut legs = [leg("IN", 3.0), leg("LOW", 3.5)];
    legs[1].leg.altitude = Some(AtOrAbove(5_000.0));
    let arrival = procedure(ProcedureKind::Arrival, "BBBB", "STAR");
    plan.load(arrival, &legs, numbers).unwrap();
}

#[test]
fn an_altitude_of_the_crew_counts_before_the_published_one() {
    let numbers = &mut numbers();
    let mut plan = small(numbers);
    arrival(&mut plan, numbers);
    let published = [None, None, None, None, Some(AtOrAbove(5_000.0)), None];
    assert_eq!(altitudes(&plan), published);
    let before = plan.clone();
    for (altitude, counts) in [
        (Own(At(4_000.0)), Some(At(4_000.0))),
        (Level(45), Some(At(4_500.0))),
        (Off, None),
        (Published, Some(AtOrAbove(5_000.0))),
    ] {
        set(&mut plan, 4, altitude);
        assert_eq!(altitudes(&plan)[4], counts);
        assert_eq!(plan.legs()[4].crew_altitude(), altitude);
        // What is published is still known.
        assert_eq!(plan.legs()[4].leg().altitude, published[4]);
        assert_eq!(altitudes(&plan)[..4], published[..4]);
    }
    assert_eq!(plan, before);
    assert!(!plan.procedure(ProcedureKind::Arrival).unwrap().is_changed);
}

#[test]
fn it_goes_where_the_leg_goes_and_away_with_it() {
    let numbers = &mut numbers();
    let mut plan = small(numbers);
    set(&mut plan, 2, Own(At(3_000.0)));
    set(&mut plan, 3, Own(AtOrBelow(1_000.0)));
    let first = plan.legs()[1].id();
    plan.remove(first).unwrap();
    // The leg to the destination is made anew.
    arrival(&mut plan, numbers);
    set(&mut plan, 3, Off);
    let (two, end) = (Some(At(3_000.0)), Some(AtOrBelow(1_000.0)));
    assert_eq!(altitudes(&plan), [None, two, None, None, end]);
    // Another runway of the airport takes nothing away, another airport does.
    let runway = Some(runway("36", 4.0));
    plan.remove_part(Part::Arrival).unwrap();
    let mut place = airport("BBBB", 4.0);
    place.runway = runway;
    plan.set_destination(Some(place), numbers).unwrap();
    assert_eq!(altitudes(&plan), [None, two, end]);
    // An arrival that is loaded again has the published one.
    arrival(&mut plan, numbers);
    let published = Some(AtOrAbove(5_000.0));
    assert_eq!(altitudes(&plan), [None, two, None, published, end]);
    plan.remove_part(Part::Arrival).unwrap();
    plan.set_destination(Some(airport("CCCC", 5.0)), numbers)
        .unwrap();
    assert_eq!(altitudes(&plan), [None, two, None]);
}

#[test]
fn turned_round_the_plan_has_none_of_them() {
    let numbers = &mut numbers();
    let rules = PlanRules {
        inverting: Inverting::LeavesThemOut,
        ..RULES
    };
    let mut plan = small_by(rules, numbers);
    for place in 1..4 {
        set(&mut plan, place, Own(At(3_000.0)));
    }
    plan.invert().unwrap();
    assert_eq!(altitudes(&plan), [None; 4]);
    // The airport that was the destination has none either when its leg is made anew.
    let departure = procedure(ProcedureKind::Departure, "BBBB", "OUT");
    plan.load(departure, &[leg("OUT", 3.9)], numbers).unwrap();
    assert_eq!(altitudes(&plan), [None; 5]);
    plan.invert().unwrap();
    assert_eq!(altitudes(&plan), [None; 4]);
}

#[test]
fn what_cannot_have_one_is_refused() {
    let numbers = &mut numbers();
    let mut plan = small(numbers);
    let gone = plan.legs()[1].id();
    plan.remove(gone).unwrap();
    let before = plan.clone();
    let (origin, two) = (plan.legs()[0].id(), plan.legs()[1].id());
    for (id, altitude, why) in [
        (gone, Off, PlanRefusal::NoSuchLeg),
        (origin, Own(At(1_000.0)), PlanRefusal::BeginsThere),
        (two, Own(At(f64::NAN)), PlanRefusal::NotSound),
        (two, Own(AtOrAbove(f64::INFINITY)), PlanRefusal::NotSound),
        (two, Own(Between(1.0, f64::NAN)), PlanRefusal::NotSound),
        (two, Level(1_000), PlanRefusal::NotSound),
        (two, Level(u16::MAX), PlanRefusal::NotSound),
    ] {
        assert_eq!(plan.set_altitude(id, altitude), Err(why));
        assert_eq!(plan, before);
    }
    // The first point of a plan without an origin is one like any other.
    let mut plan = Small::new(RULES);
    plan.add(fix("ONE", 1.0), numbers).unwrap();
    set(&mut plan, 0, Own(At(1_000.0)));
    assert_eq!(altitudes(&plan), [Some(At(1_000.0))]);
}

#[test]
fn a_plan_is_kept_with_them_but_for_those_of_procedures() {
    let numbers = &mut numbers();
    let mut plan = small(numbers);
    arrival(&mut plan, numbers);
    for (place, altitude) in [
        (1, Own(AtOrAbove(9_000.0))),
        (2, Off),
        (4, Own(At(4_000.0))),
        (5, Own(At(700.0))),
    ] {
        set(&mut plan, place, altitude);
    }
    let mut stored = StoredPlan::new();
    plan.store(&mut stored);
    let mut again = Small::new(RULES);
    again.restore(&stored, numbers).unwrap();
    let (one, end) = (Some(AtOrAbove(9_000.0)), Some(At(700.0)));
    assert_eq!(altitudes(&again), [None, one, None, end]);
    arrival(&mut again, numbers);
    let published = Some(AtOrAbove(5_000.0));
    assert_eq!(altitudes(&again), [None, one, None, None, published, end]);
    // One that is no number is not taken back.
    let before = again.clone();
    let mut wrong = stored.clone();
    wrong.destination.as_mut().unwrap().altitude = StoredAltitude::of(Some(At(f64::NAN)));
    assert_eq!(again.restore(&wrong, numbers), Err(PlanRefusal::NotSound));
    let first = StoredPlan::clone(&stored).legs.items()[0];
    stored
        .push(crate::StoredLeg {
            altitude: StoredAltitude::of(Some(AtOrAbove(f64::NAN))),
            ..first
        })
        .unwrap();
    assert_eq!(again.restore(&stored, numbers), Err(PlanRefusal::NotSound));
    assert_eq!(again, before);
}

#[test]
fn a_flight_level_is_kept_as_one() {
    let numbers = &mut numbers();
    let mut plan = small(numbers);
    for (place, altitude) in [(1, Level(180)), (2, Own(At(18_000.0))), (3, Level(999))] {
        set(&mut plan, place, altitude);
    }
    let mut stored = StoredPlan::new();
    plan.store(&mut stored);
    let mut again = Small::new(RULES);
    again.restore(&stored, numbers).unwrap();
    let crew = |plan: &Small| -> Vec<_> {
        let legs = plan.legs().iter();
        legs.map(PlanLeg::crew_altitude).collect()
    };
    assert_eq!(crew(&again), crew(&plan));
    let kept = [Published, Level(180), Own(At(18_000.0)), Level(999)];
    assert_eq!(crew(&again), kept);
    assert_eq!(altitudes(&again)[1], altitudes(&again)[2]);
    for level in 0..=999 {
        assert_eq!(StoredAltitude::from(Level(level)).crew(), Level(level));
    }
}

#[test]
fn a_plan_with_another_altitude_is_not_the_same_way() {
    let numbers = &mut numbers();
    let mut plan = small(numbers);
    arrival(&mut plan, numbers);
    let mut other = plan.clone();
    set(&mut other, 4, Own(AtOrAbove(5_000.0)));
    assert!(plan.is_same_way(&other), "it is the published one");
    set(&mut other, 4, Off);
    assert!(!plan.is_same_way(&other));
    // The same feet are higher or lower by another pressure.
    set(&mut plan, 4, Own(At(18_000.0)));
    set(&mut other, 4, Level(180));
    assert!(!plan.is_same_way(&other));
    set(&mut plan, 4, Level(180));
    assert!(plan.is_same_way(&other));
}

#[test]
fn every_kind_of_altitude_is_kept() {
    let low = -1_300.0;
    for limit in [
        None,
        Some(At(41_000.0)),
        Some(At(low)),
        Some(AtOrAbove(low)),
        Some(AtOrBelow(18_000.0)),
        Some(Between(low, 18_000.0)),
    ] {
        assert_eq!(StoredAltitude::of(limit).limit(), limit);
    }
    // Three thousand metres.
    let metric = StoredAltitude::of(Some(At(9_842.519_685))).limit();
    assert!((metric.unwrap().named_ft() - 9_842.519_685).abs() < 0.01);
    // No figure that is none becomes one that counts.
    for ft in [f64::NAN, f64::INFINITY, 1e300] {
        let kept = StoredAltitude::of(Some(At(ft))).limit().unwrap();
        assert!(!kept.named_ft().is_finite());
    }
}
