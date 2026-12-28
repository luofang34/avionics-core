// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Commands for the whole plan while it is flown, and the number that tells of changes.

use avionics_base::memory::Ident;

use super::*;
use crate::plan::tests::idents;
use crate::{ActiveRemoved, Direct, Inverting, PlanOutcome};

const INVERT: PlanCommand = PlanCommand::Invert;
const CLEAR: PlanCommand = PlanCommand::Clear;

fn direct_to(ident: &str, lat_deg: f64) -> PlanCommand {
    PlanCommand::DirectToPoint {
        point: fix(ident, lat_deg),
        direct: Direct::default(),
    }
}

fn done(flown: &mut Small, command: &PlanCommand, here: &Here) {
    assert!(carry_out(flown, command, here).is_ok());
}

fn load_approach(flown: &mut Small) {
    let loaded = procedure(ProcedureKind::Approach, "BBBB", "KEY");
    flown
        .change(NOWHERE, |plan, numbers| {
            plan.load(loaded, &approach_legs(), numbers)
        })
        .unwrap();
}

#[test]
fn the_goal_stays_when_the_plan_is_turned_round() {
    let mut flown = small();
    activate(&mut flown, 2, NOWHERE);
    let (goal, from) = (id(&flown, 2), flown.active().unwrap().from());
    assert_eq!(can(&flown, &INVERT, &at(1.5)), Ok(()));
    let outcome = carry_out(&mut flown, &INVERT, &at(1.5)).unwrap();
    assert!(outcome.plan_changed);
    assert_eq!(idents(flown.plan()), ["BBBB", "TWO", "ONE", "AAAA"]);
    assert_eq!(id(&flown, 1), goal);
    assert_eq!(flown.active_place(), Some(1));
    assert_eq!(flown.active().unwrap().from(), from);
    assert_eq!(flown.next_place(), Some(2));
    // To TWO, back over ONE, and to AAAA.
    close(flown.remaining(at(1.5)).unwrap().nm, 2.5 * degree_nm());
}

#[test]
fn a_destination_that_is_flown_to_becomes_the_beginning() {
    let mut flown = small();
    activate(&mut flown, 3, NOWHERE);
    done(&mut flown, &INVERT, &at(3.0));
    assert_eq!(flown.active_place(), Some(0));
    assert_eq!(flown.next_place(), Some(1));
    let active = flown.active().unwrap();
    assert_eq!(*active.leg().leg().path(), Path::Track);
    close(flown.remaining(at(3.0)).unwrap().nm, 5.0 * degree_nm());
}

#[test]
fn a_point_outside_the_plan_stays_the_goal_when_it_is_turned_round() {
    let mut flown = small();
    done(&mut flown, &direct_to("AWAY", 9.0), &at(1.0));
    let goal = flown.active().cloned();
    let outcome = carry_out(&mut flown, &INVERT, &at(1.0)).unwrap();
    assert!(outcome.plan_changed && !outcome.active_changed);
    assert_eq!(flown.active().cloned(), goal);
}

#[test]
fn a_flown_leg_of_a_procedure_that_is_left_out_follows_its_rule() {
    let left_out = |kind, legs: &[ProcedureLeg], place, active_removed| {
        let mut flown = small_by(PlanRules {
            active_removed,
            inverting: Inverting::LeavesThemOut,
            ..RULES
        });
        let airport = if kind == ProcedureKind::Departure {
            "AAAA"
        } else {
            "BBBB"
        };
        let loaded = procedure(kind, airport, "KEY");
        flown
            .change(NOWHERE, |plan, numbers| plan.load(loaded, legs, numbers))
            .unwrap();
        activate(&mut flown, place, NOWHERE);
        done(&mut flown, &INVERT, &at(3.0));
        let active = flown.active().unwrap().leg().point().unwrap().ident;
        (active, flown.active_place())
    };
    let ident = |text| Ident::new(text).unwrap();
    for (kind, legs, place, gone, before, at) in [
        // In the middle of a departure it goes back to the origin.
        (
            ProcedureKind::Departure,
            std::vec![leg("OUTA", 0.2), leg("OUTB", 0.5)],
            2,
            "OUTB",
            "AAAA",
            3,
        ),
        (
            ProcedureKind::Arrival,
            std::vec![leg("INA", 3.0), leg("INB", 3.5)],
            4,
            "INB",
            "TWO",
            1,
        ),
        (
            ProcedureKind::Approach,
            approach_legs(),
            3,
            "IAFIX",
            "TWO",
            1,
        ),
    ] {
        let direct = left_out(kind, &legs, place, ActiveRemoved::DirectToIt);
        assert_eq!(direct, (ident(gone), None));
        let next = left_out(kind, &legs, place, ActiveRemoved::NextLeg);
        assert_eq!(next, (ident(before), Some(at)));
    }
}

#[test]
fn a_procedure_in_the_way_is_told_beforehand() {
    let mut flown = small();
    load_approach(&mut flown);
    let before = flown.clone();
    let refused = Err(PlanRefusal::HasProcedure);
    assert_eq!(can(&flown, &INVERT, &NOWHERE), refused);
    assert!(carry_out(&mut flown, &INVERT, &NOWHERE).is_err());
    assert_eq!(flown, before);
}

#[test]
fn nothing_is_flown_in_a_cleared_plan() {
    let rules = PlanRules {
        active_removed: ActiveRemoved::DirectToIt,
        ..RULES
    };
    let goals: [fn(&mut Small); 3] = [
        |flown| activate(flown, 2, NOWHERE),
        |flown| {
            done(flown, &direct_to("AWAY", 9.0), &at(1.0));
        },
        |flown| {
            activate(flown, 2, NOWHERE);
            let two = PlanCommand::Remove(id(flown, 2));
            done(flown, &two, &at(1.5));
            assert!(flown.active().is_some() && flown.active_place().is_none());
        },
    ];
    for goal in goals {
        let mut flown = small_by(rules);
        goal(&mut flown);
        let outcome = carry_out(&mut flown, &CLEAR, &at(1.5)).unwrap();
        assert!(outcome.plan_changed && outcome.active_changed);
        assert!(flown.active().is_none() && flown.plan().legs().is_empty());
        assert!(flown.plan().origin().is_none() && flown.plan().destination().is_none());
        assert_eq!(flown.plan().rules(), &rules);
        let nothing = Err(PlanRefusal::NothingThere);
        assert_eq!(can(&flown, &CLEAR, &NOWHERE), nothing);
        assert_eq!(can(&flown, &INVERT, &NOWHERE), nothing);
    }
}

#[test]
fn a_point_flown_to_without_a_plan_can_be_cleared() {
    let mut flown = Small::new(RULES, UnitNumber::ONLY);
    done(&mut flown, &direct_to("AWAY", 9.0), &at(1.0));
    let outcome = carry_out(&mut flown, &CLEAR, &NOWHERE).unwrap();
    let expected = PlanOutcome {
        plan_changed: false,
        active_changed: true,
    };
    assert_eq!(outcome, expected);
    assert!(flown.active().is_none());
}

#[test]
fn the_revision_moves_with_every_change_and_with_nothing_else() {
    let mut flown = small();
    let mut seen = std::vec![flown.revision()];
    let insert = PlanCommand::Insert {
        point: fix("LAST", 3.0),
        before: None,
    };
    let commands = [
        PlanCommand::Activate(id(&flown, 2)),
        insert,
        direct_to("AWAY", 9.0),
        PlanCommand::CancelDirect,
        PlanCommand::Remove(id(&flown, 1)),
        INVERT,
        CLEAR,
    ];
    for command in commands {
        done(&mut flown, &command, &at(1.5));
        assert!(!seen.contains(&flown.revision()), "{command:?}");
        seen.push(flown.revision());
    }
    assert!(carry_out(&mut flown, &CLEAR, &NOWHERE).is_err());
    assert_eq!(Some(&flown.revision()), seen.last());
    flown
        .change(NOWHERE, |plan, numbers| plan.add(fix("ONE", 1.0), numbers))
        .unwrap();
    assert!(!seen.contains(&flown.revision()));
    seen.push(flown.revision());
    // Asked for a second time it changes nothing.
    let one = PlanCommand::Activate(id(&flown, 0));
    done(&mut flown, &one, &NOWHERE);
    seen.push(flown.revision());
    let again = carry_out(&mut flown, &one, &NOWHERE).unwrap();
    assert_eq!(again, PlanOutcome::default());
    assert_eq!(Some(&flown.revision()), seen.last());
}

#[test]
fn origin_leg_and_ident_stay_the_same_across_edits_before_the_active_leg() {
    let ident = |text| Ident::new(text).unwrap();
    let base = || {
        let mut flown = small();
        activate(&mut flown, 2, NOWHERE);
        let one = id(&flown, 1);
        let two = id(&flown, 2);
        let from = flown.active().unwrap().from();
        assert_eq!(flown.active().unwrap().from_leg(), Some(one));
        assert_eq!(flown.active().unwrap().from_ident(), Some(ident("ONE")));
        (flown, one, two, from)
    };

    // Insert before TWO: origin remains ONE.
    let (mut inserted, one, two, from) = base();
    done(
        &mut inserted,
        &PlanCommand::Insert {
            point: fix("MID", 1.5),
            before: Some(two),
        },
        &at(1.2),
    );
    let active = inserted.active().unwrap();
    assert_eq!(
        (active.from(), active.from_leg(), active.from_ident()),
        (from, Some(one), Some(ident("ONE")))
    );

    // Remove ONE: origin identity stays ONE even though the leg is gone from the plan.
    let (mut removed, one, _two, from) = base();
    done(&mut removed, &PlanCommand::Remove(one), &at(1.2));
    let active = removed.active().unwrap();
    assert_eq!(
        (active.from(), active.from_leg(), active.from_ident()),
        (from, Some(one), Some(ident("ONE")))
    );

    // Invert: origin remains ONE.
    let (mut inverted, one, _two, from) = base();
    done(&mut inverted, &INVERT, &at(1.2));
    let active = inverted.active().unwrap();
    assert_eq!(
        (active.from(), active.from_leg(), active.from_ident()),
        (from, Some(one), Some(ident("ONE")))
    );

    // Direct-to clears origin leg and ident.
    let (mut direct, _one, two, _from) = base();
    done(
        &mut direct,
        &PlanCommand::DirectTo {
            leg: two,
            direct: Direct::default(),
        },
        &at(1.2),
    );
    let active = direct.active().unwrap();
    assert_eq!((active.from_leg(), active.from_ident()), (None, None));
}

#[test]
fn removing_the_active_leg_for_direct_or_flying_first_leg_clears_origin_identity() {
    let rules = PlanRules {
        active_removed: ActiveRemoved::DirectToIt,
        ..RULES
    };
    let mut flown = small_by(rules);
    activate(&mut flown, 2, NOWHERE);
    assert!(flown.active().unwrap().from_leg().is_some());
    let two = id(&flown, 2);
    done(&mut flown, &PlanCommand::Remove(two), &at(1.2));
    let active = flown.active().unwrap();
    assert_eq!((active.from_leg(), active.from_ident()), (None, None));

    // A plan whose first leg (no origin) is activated has no origin leg or ident.
    let mut no_origin = Small::new(RULES, UnitNumber::ONLY);
    no_origin
        .change(NOWHERE, |plan, numbers| plan.add(fix("ONLY", 1.0), numbers))
        .unwrap();
    activate(&mut no_origin, 0, at(0.5));
    let active = no_origin.active().unwrap();
    assert_eq!((active.from_leg(), active.from_ident()), (None, None));
}
