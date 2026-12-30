// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Plans that are kept, and made again from that.

use super::*;
use crate::StoredSource;
use crate::{Inverting, LegSource, StoredEnd, StoredLeg, StoredPlace, StoredPlan, StoredPoint};

mod files;
mod written;

const ROW: PlanRules = PlanRules {
    procedure_airport: ProcedureAirport::ItsOwn,
    inverting: Inverting::LeavesThemOut,
    ..RULES
};

fn id(plan: &Small, place: usize) -> LegId {
    plan.legs()[place].id()
}

fn again(plan: &Small, numbers: &mut Numbers) -> Small {
    let mut stored = StoredPlan::new();
    plan.store(&mut stored);
    let mut again = Small::new(*plan.rules());
    again.restore(&stored, numbers).unwrap();
    let mut twice = StoredPlan::new();
    again.store(&mut twice);
    // The procedures are not loaded yet.
    for kind in [
        ProcedureKind::Departure,
        ProcedureKind::Arrival,
        ProcedureKind::Approach,
    ] {
        assert_eq!(stored.procedure(kind), plan.procedure(kind));
        if let Some(procedure) = stored.procedure(kind) {
            twice.set_procedure(*procedure);
        }
    }
    assert_eq!(twice, stored);
    again
}

/// AAAA, HOME, OUT, ONE, V1 over A to B, a point along the way, V1 again to C, BBBB.
fn full(numbers: &mut Numbers) -> Small {
    let mut plan = Small::new(RULES);
    let mut end = airport("BBBB", 4.0);
    end.runway = Some(runway("36", 3.9));
    plan.set_origin(Some(airport("AAAA", 0.0)), numbers)
        .unwrap();
    plan.set_destination(Some(end), numbers).unwrap();
    plan.add(fix("ONE", 1.0), numbers).unwrap();
    let departure = procedure(ProcedureKind::Departure, "AAAA", "KEY");
    plan.load(departure, &[leg("OUT", 0.5)], numbers).unwrap();
    plan.add_before_departure(fix("HOME", 0.1), numbers)
        .unwrap();
    let route = Ident::new("V1").unwrap();
    for (place, points) in [
        (3, &[fix("ONE", 1.0), fix("A", 1.1), fix("B", 1.2)][..]),
        (5, &[fix("B", 1.2), fix("C", 1.3)]),
    ] {
        plan.load_airway(id(&plan, place), route, points, numbers)
            .unwrap();
    }
    plan.insert_along(id(&plan, 5), 2.0, numbers).unwrap();
    plan.look_up(id(&plan, 3), None).unwrap();
    let names = ["AAAA", "HOME", "OUT", "ONE", "A", "B", "B", "C", "36"];
    assert_eq!(idents(&plan), names);
    plan
}

#[test]
fn a_plan_that_was_kept_is_the_same_again() {
    let numbers = &mut numbers();
    let plan = full(numbers);
    let mut kept = StoredPlan::new();
    plan.store(&mut kept);
    // Neither the ends nor the legs of the departure are among its points.
    assert_eq!(kept.legs.len(), 6);
    let mut again = again(&plan, numbers);
    let names = ["AAAA", "HOME", "ONE", "A", "B", "B", "C", "36"];
    assert_eq!(idents(&again), names);
    assert!(again.is_locked() && again.legs()[2].is_locked());
    let departure = *plan.procedure(ProcedureKind::Departure).unwrap();
    again.load(departure, &[leg("OUT", 0.5)], numbers).unwrap();
    assert!(again.is_same_way(&plan));
    for (new, old) in again.legs().iter().zip(plan.legs()) {
        assert_eq!(new.part(), old.part());
        assert!(plan.place_of(new.id()).is_none(), "a number given twice");
        let along = |leg: &PlanLeg| match *leg.source() {
            LegSource::Along(way) => Some((way.of, way.nm)),
            _ => None,
        };
        assert_eq!(along(new), along(old));
    }
    // Two airways of one name are still two.
    let places = |plan: &Small, place| plan.airway(id(plan, place)).unwrap().places;
    assert_eq!((places(&again, 4), places(&again, 7)), (4..6, 7..8));
    assert_eq!(again.destination(), plan.destination());
}

#[test]
fn a_departure_that_is_not_found_leaves_its_points() {
    let numbers = &mut numbers();
    let mut again = again(&full(numbers), numbers);
    assert_eq!(again.part(Part::BeforeDeparture).len(), 1);
    again.remove_part(Part::Departure).unwrap();
    assert_eq!(again.part(Part::BeforeDeparture).len(), 0);
    assert_eq!(
        &*again.part(Part::Enroute)[0].point().unwrap().ident,
        "HOME"
    );
    assert_eq!(
        again.remove_part(Part::Departure),
        Err(PlanRefusal::NothingThere)
    );
}

#[test]
fn points_about_the_procedures_of_a_row_stay_there() {
    let numbers = &mut numbers();
    let mut plan = Small::new(ROW);
    for point in [
        airport("AAAA", 0.0).airport,
        fix("ONE", 1.0),
        airport("BBBB", 4.0).airport,
    ] {
        plan.add(point, numbers).unwrap();
    }
    let departure = procedure(ProcedureKind::Departure, "AAAA", "OUT");
    let arrival = procedure(ProcedureKind::Arrival, "BBBB", "IN");
    let (out, ins) = ([leg("OUT", 0.5)], [leg("IN", 3.0)]);
    plan.load(departure, &out, numbers).unwrap();
    plan.load(arrival, &ins, numbers).unwrap();
    plan.add_before_departure(fix("MINE", 0.1), numbers)
        .unwrap();
    plan.insert_after(fix("LAST", 5.0), id(&plan, 5), numbers)
        .unwrap();
    let names = ["AAAA", "MINE", "OUT", "ONE", "IN", "BBBB", "LAST"];
    assert_eq!(idents(&plan), names);
    let restored = again(&plan, numbers);
    let mut whole = restored.clone();
    whole.load(arrival, &ins, numbers).unwrap();
    whole.load(departure, &out, numbers).unwrap();
    assert!(whole.is_same_way(&plan));
    // Without its arrival the row ends as it did before that.
    let mut without = restored;
    without.remove_part(Part::Arrival).unwrap();
    assert!(without.part(Part::Destination).is_empty());
    assert_eq!(without.part(Part::Enroute).len(), 3);
}

#[test]
fn what_cannot_be_made_again_changes_nothing() {
    let numbers = &mut numbers();
    let mut plan = full(numbers);
    let before = plan.clone();
    let mut stored = StoredPlan::<12>::new();
    let point = |lat_deg| StoredLeg {
        point: StoredPoint::of(&fix("ANY", lat_deg)),
        place: StoredPlace::Enroute,
        source: StoredSource::Own,
        altitude: crate::StoredAltitude::NONE,
    };
    for at in 0..12_u8 {
        stored.push(point(f64::from(at))).unwrap();
    }
    assert!(stored.push(point(1.0)).is_err());
    let mut refuses = |stored: &StoredPlan<12>, numbers: &mut Numbers, why| {
        assert_eq!(plan.restore(stored, numbers), Err(why));
        assert_eq!(plan, before);
    };
    let few = &mut Numbers::nearly_given(11);
    refuses(&stored, few, PlanRefusal::NoNumber);
    let end = |lat_deg| StoredEnd {
        airport: StoredPoint::of(&airport("AAAA", lat_deg).airport),
        runway: None,
        altitude: crate::StoredAltitude::NONE,
    };
    stored.origin = Some(end(0.0));
    refuses(&stored, numbers, PlanRefusal::Full);
    let mut off = StoredPlan::<12>::new();
    off.push(point(f64::NAN)).unwrap();
    refuses(&off, numbers, PlanRefusal::NotSound);
    off.clear();
    off.destination = Some(end(f64::NAN));
    refuses(&off, numbers, PlanRefusal::NotSound);
    stored.origin = None;
    plan.restore(&stored, numbers).unwrap();
    assert_eq!(plan.legs().len(), 12);
}

#[test]
fn points_of_two_airways_are_never_one() {
    let numbers = &mut numbers();
    let mut stored = StoredPlan::<12>::new();
    for (ident, at, route, goes_on) in [
        ("A", 1.0, "V1", true),
        ("B", 1.1, "V1", true),
        ("C", 1.2, "V2", true),
    ] {
        let source = StoredSource::Airway {
            route: Ident::new(route).unwrap(),
            goes_on,
        };
        let leg = StoredLeg {
            point: StoredPoint::of(&fix(ident, at)),
            place: StoredPlace::Enroute,
            source,
            altitude: crate::StoredAltitude::NONE,
        };
        stored.push(leg).unwrap();
    }
    let mut plan = Small::new(RULES);
    plan.restore(&stored, numbers).unwrap();
    let places = |place| plan.airway(id(&plan, place)).unwrap().places;
    assert_eq!((places(0), places(2)), (0..2, 2..3));
}

#[test]
fn an_end_that_was_locked_still_is() {
    let numbers = &mut numbers();
    let mut plan = Small::new(RULES);
    plan.set_origin(Some(airport("AAAA", 0.0)), numbers)
        .unwrap();
    plan.look_up(id(&plan, 0), None).unwrap();
    assert!(again(&plan, numbers).legs()[0].is_locked());
}

#[test]
fn a_kept_plan_takes_far_less_room() {
    let (kept, whole) = (size_of::<StoredPlan<99>>(), size_of::<Plan<99>>());
    assert!(kept * 4 < whole, "{kept} of {whole}");
}
