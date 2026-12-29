// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What an approach is flown on.

use std::string::{String, ToString};
use std::vec::Vec;

use super::{
    Aid, ApproachGuidance, FixRole, ProcedureHead, ProcedureKind, ProcedureLeg, final_course,
};
use crate::demo::{World, field, point};
use crate::navdata::{NavDb, PointKind};

const fn head<'a>(
    title: &'a str,
    runway: Option<&'a str>,
    guidance: ApproachGuidance,
) -> ProcedureHead<'a> {
    ProcedureHead {
        key: "",
        title,
        kind: ProcedureKind::Approach,
        runway,
        guidance,
        transitions: &[],
    }
}

fn over(kind: PointKind, khz: Option<u32>, role: FixRole) -> ProcedureLeg {
    let mut point = point("AID", kind, 270.0, 6.0);
    point.khz = khz;
    ProcedureLeg::to(point, role)
}

/// What the approach `head` over `legs` to the made-up airport is flown on, as it is written.
fn aid(head: &ProcedureHead<'_>, legs: &[ProcedureLeg]) -> Option<(String, u32)> {
    let mut found = None;
    field(&mut |airport| {
        let written = |aid: Aid<'_>| (aid.to_string(), aid.khz());
        found = head.aid(airport, legs).map(written);
    });
    found
}

#[test]
fn an_approach_names_the_aid_it_is_flown_on() {
    use ApproachGuidance::{Ils, Lnav, Localizer, Ndb, Vor};
    let vor = [over(PointKind::Vor, Some(113_400), FixRole::Final)];
    let ndb = [over(PointKind::Ndb, Some(344), FixRole::Final)];
    let localizer = Some(("ILS 09", 110_300));
    let cases: [(_, &[ProcedureLeg], _); 9] = [
        (head("ILS 09", Some("09"), Ils), &[], localizer),
        (head("LOC 09", Some("09"), Localizer), &[], localizer),
        // On the back of the localizer of the other direction.
        (head("LOC BC 27", Some("27"), Localizer), &[], localizer),
        // The localizer of the other direction is none for a straight course.
        (head("LDA 27", Some("27"), Localizer), &[], None),
        (head("LOC-A", None, Localizer), &[], None),
        (head("VOR-A", None, Vor), &vor, Some(("VOR AID", 113_400))),
        (head("VOR 09", Some("09"), Vor), &[], None),
        (head("NDB 09", Some("09"), Ndb), &ndb, None),
        (head("RNAV 09", Some("09"), Lnav), &vor, None),
    ];
    for (head, legs, wanted) in cases {
        let found = aid(&head, legs);
        let found = found.as_ref().map(|(name, khz)| (name.as_str(), *khz));
        assert_eq!(found, wanted, "{}", head.title);
    }
}

/// The point `ident` of an approach from the west to the end 09, or of what comes before or behind.
fn way(ident: &str, kind: PointKind, [deg, nm]: [f64; 2], role: FixRole) -> ProcedureLeg {
    let mut point = point(ident, kind, deg, nm);
    point.khz = (kind == PointKind::Vor).then_some(113_400);
    ProcedureLeg::to(point, role)
}

/// The aid of a range approach that is flown over `before`, two fixes in line and `behind`.
fn range(before: &[ProcedureLeg], behind: &[ProcedureLeg]) -> Option<String> {
    let fix = |ident, nm, role| way(ident, PointKind::Fix, [270.0, nm], role);
    let final_segment = [
        fix("FINAL", 6.0, FixRole::Final),
        fix("STEPS", 3.0, FixRole::Enroute),
        fix("ENDSS", 1.0, FixRole::MissedApproachPoint),
    ];
    let legs = [before, &final_segment, behind].concat();
    let head = head("VOR 09", Some("09"), ApproachGuidance::Vor);
    aid(&head, &legs).map(|(name, _)| name)
}

/// The range of the final segment is on the field, and no leg leads over it unless the way in begins
/// there. The missed approach ends at another one, and one way in comes from that.
#[test]
fn a_range_that_does_not_give_the_final_course_is_not_told_for_it() {
    use PointKind::Vor;
    let field = way("FLD", Vor, [90.0, 0.5], FixRole::Initial);
    let other = |role| way("OTH", Vor, [130.0, 14.0], role);
    let missed = [other(FixRole::Missed), other(FixRole::MissedHold)];
    let told = Some("VOR FLD".to_string());
    assert_eq!(range(&[], &missed), None);
    assert_eq!(range(&[other(FixRole::Initial)], &missed), None);
    assert_eq!(range(core::slice::from_ref(&field), &missed), told);
    assert_eq!(range(&[other(FixRole::Initial), field], &missed), told);
}

/// The final course leads away from its own range, and by chance towards another far ahead.
#[test]
fn a_range_that_only_the_missed_approach_leads_to_is_not_told() {
    use PointKind::Vor;
    let ahead = [way("FAR", Vor, [90.0, 22.0], FixRole::Missed)];
    let own = way("OWN", Vor, [270.0, 30.0], FixRole::Initial);
    assert_eq!(range(&[], &ahead), None);
    assert_eq!(range(&[own], &ahead), Some("VOR OWN".to_string()));
}

#[test]
fn of_two_ranges_on_the_line_of_a_final_course_none_is_told() {
    let on_line = |ident, nm| way(ident, PointKind::Vor, [270.0, nm], FixRole::Initial);
    let (one, two) = (on_line("ONE", 30.0), on_line("TWO", 15.0));
    assert_eq!(range(&[one.clone(), two], &[]), None);
    // The way in can lead over one of them twice.
    let twice = range(&[one.clone(), one], &[]);
    assert_eq!(twice, Some("VOR ONE".to_string()));
}

/// A degree beside the line is what the rounding of a chart can make, two are another radial.
#[test]
fn a_range_gives_only_the_course_that_is_its_radial() {
    let beside = |deg| way("AID", PointKind::Vor, [270.0 + deg, 20.0], FixRole::Initial);
    for (deg, is_told) in [
        (0.0, true),
        (0.8, true),
        (-0.8, true),
        (2.0, false),
        (-2.0, false),
    ] {
        assert_eq!(range(&[beside(deg)], &[]).is_some(), is_told, "{deg}");
    }
}

/// Two fixes on one spot make no line, though a course can be worked out from them: to the north,
/// where the range is.
#[test]
fn without_a_final_course_there_is_no_range() {
    let first = way("AID", PointKind::Vor, [0.0, 20.0], FixRole::Initial);
    let fix = |role| way("FIXES", PointKind::Fix, [0.0, 0.0], role);
    let head = head("VOR 09", Some("09"), ApproachGuidance::Vor);
    for roles in [
        [FixRole::Enroute, FixRole::Missed],
        [FixRole::Final, FixRole::MissedApproachPoint],
        [FixRole::Final, FixRole::Missed],
    ] {
        let [one, other] = roles.map(fix);
        assert_eq!(aid(&head, &[first.clone(), one, other]), None);
    }
}

#[test]
fn the_final_course_is_from_its_fix_to_the_missed_approach_point() {
    let ends = |legs: &[ProcedureLeg]| -> Vec<FixRole> {
        final_course(legs).iter().map(|leg| leg.leg.role).collect()
    };
    for transition in [None, Some("ALPHA")] {
        let mut whole = Vec::new();
        let found = World::country().procedure("KTST", "I09", transition, &mut |leg| {
            whole.push(leg.clone());
        });
        assert_eq!(found, Ok(true));
        assert_eq!(ends(&whole), [FixRole::Final, FixRole::MissedApproachPoint]);
    }
    // One that steps down on the way is flown over its steps too.
    let steps = [
        FixRole::Final,
        FixRole::Enroute,
        FixRole::MissedApproachPoint,
    ];
    let stepped = steps.map(|role| over(PointKind::Fix, None, role));
    assert_eq!(ends(&stepped), steps);
    assert!(ends(&[over(PointKind::Fix, None, FixRole::Enroute)]).is_empty());
    // A missed approach may be its hold alone.
    let held = [
        FixRole::Final,
        FixRole::MissedApproachPoint,
        FixRole::MissedHold,
    ];
    let held = held.map(|role| over(PointKind::Fix, None, role));
    assert_eq!(ends(&held), [FixRole::Final, FixRole::MissedApproachPoint]);
}
