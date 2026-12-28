// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use super::*;

const REACH: LocalizerReach = LocalizerReach {
    across_nm: 1.2,
    nearest_nm: 2.0,
    farthest_nm: 15.0,
};

/// On the final course, `before_fix_nm` before the final fix.
fn inbound(before_fix_nm: f64) -> FinalCourse {
    FinalCourse {
        leads_to_fix: true,
        reverses: false,
        is_received: true,
        across_nm: 0.0,
        before_fix_nm,
    }
}

/// The first place at which the needle changes on the way in from `from_nm` by tenths of a mile.
fn changes_at(from_nm: u32, flown: impl Fn(f64) -> FinalCourse) -> Option<f64> {
    let mut change = LocalizerChange::Due;
    let tenths = (0..=(from_nm + 5) * 10).map(|tenth| f64::from(from_nm) - f64::from(tenth) / 10.0);
    let mut places = tenths.map(flown);
    let place = places.find(|flown| change.step(Some(flown), true, &REACH));
    place.map(|flown| flown.before_fix_nm)
}

#[test]
fn the_needle_changes_between_the_farthest_and_the_nearest_place() {
    assert_eq!(changes_at(20, inbound), Some(15.0));
    assert_eq!(changes_at(9, inbound), Some(9.0));
    assert_eq!(changes_at(2, inbound), Some(2.0), "the last place for it");
}

#[test]
fn nearer_to_the_final_fix_and_behind_it_the_needle_never_changes_by_itself() {
    assert_eq!(changes_at(1, inbound), None);
    let late = |nm| FinalCourse {
        across_nm: if nm < 1.9 { 0.0 } else { 3.0 },
        ..inbound(nm)
    };
    assert_eq!(changes_at(14, late), None, "it came to the course too late");
}

#[test]
fn beside_the_final_course_it_waits_for_the_line() {
    // From either side, at right angles to it.
    for side in [-1.0, 1.0] {
        let across = |nm: f64| FinalCourse {
            across_nm: side * (nm - 5.0),
            ..inbound(6.0)
        };
        let mut change = LocalizerChange::Due;
        let mut place = (0..100).map(|tenth| 15.0 - f64::from(tenth) / 10.0);
        let at = place.find(|nm| change.step(Some(&across(*nm)), true, &REACH));
        assert!(at.is_some_and(|nm| (6.1..=6.2).contains(&nm)), "{at:?}");
    }
}

#[test]
fn it_does_not_change_on_a_course_reversal_nor_before_one() {
    let reversal = |nm| FinalCourse {
        reverses: true,
        ..inbound(nm)
    };
    assert_eq!(changes_at(14, reversal), None);
    let elsewhere = |nm| FinalCourse {
        leads_to_fix: false,
        ..inbound(nm)
    };
    assert_eq!(changes_at(14, elsewhere), None, "nor on the legs before");
    // Behind it, inbound, it does.
    let turned = |nm| FinalCourse {
        reverses: nm > 8.0,
        ..inbound(nm)
    };
    assert_eq!(changes_at(14, turned), Some(8.0));
}

#[test]
fn it_waits_for_the_localizer_of_the_approach() {
    let heard = |nm| FinalCourse {
        is_received: nm < 7.0,
        ..inbound(nm)
    };
    assert_eq!(changes_at(14, heard), Some(6.9));
}

#[test]
fn a_choice_of_the_crew_stands_until_another_approach() {
    let mut change = LocalizerChange::Due;
    assert!(change.step(Some(&inbound(9.0)), true, &REACH));
    change.choose(Some(&inbound(8.0)), &REACH);
    assert_eq!(change, LocalizerChange::ByHand);
    for nm in [8.0, 5.0, 2.0, -1.0] {
        assert!(!change.step(Some(&inbound(nm)), true, &REACH), "{nm}");
    }
    assert!(!change.step(None, true, &REACH), "it is not flown any more");
    assert!(change.step(Some(&inbound(9.0)), true, &REACH));
}

#[test]
fn a_choice_before_the_place_for_the_change_does_not_keep_the_needle() {
    let mut change = LocalizerChange::Due;
    // To the localizer to listen to it, and back.
    assert!(!change.step(Some(&inbound(19.0)), false, &REACH));
    change.choose(Some(&inbound(18.0)), &REACH);
    assert!(!change.step(Some(&inbound(16.0)), true, &REACH));
    assert!(change.step(Some(&inbound(14.9)), true, &REACH));
}

#[test]
fn a_needle_on_the_localizer_already_does_not_change_but_can_be_taken_back_for_good() {
    let mut change = LocalizerChange::Due;
    assert!(!change.step(Some(&inbound(9.0)), false, &REACH));
    change.choose(Some(&inbound(8.0)), &REACH);
    assert!(!change.step(Some(&inbound(7.0)), true, &REACH));
}
