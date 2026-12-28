// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use ApproachGuidance::{Ils, Lnav, LnavPlusV, LnavVnav, Lp, LpPlusV, Lpv, Visual, Vor};
use ServiceLevel::{Ended, LateralAlone, Published};

use super::*;

const ENDS: ServiceRules = ServiceRules {
    settled_s: 60.0,
    lost_behind_fix: LostBehindFix::EndsApproach,
};
const GOES_ON: ServiceRules = ServiceRules {
    lost_behind_fix: LostBehindFix::LateralAlone,
    ..ENDS
};
const ALL: Reception = Reception {
    is_corrected: true,
    is_lateral: true,
};
const UNCORRECTED: Reception = Reception {
    is_corrected: false,
    ..ALL
};
const NOTHING: Reception = Reception {
    is_corrected: false,
    is_lateral: false,
};
const EARLY: FinalFix = FinalFix::Ahead(Some(61.0));
const LAST_MINUTE: FinalFix = FinalFix::Ahead(Some(60.0));

fn to(published: ApproachGuidance, final_fix: FinalFix) -> SatelliteApproach {
    SatelliteApproach {
        published,
        has_lateral_minimums: true,
        final_fix,
    }
}

/// What is left of an approach when only `received` is there, and what the crew is told.
fn left(
    approach: SatelliteApproach,
    received: Reception,
    rules: &ServiceRules,
) -> (ServiceLevel, Option<ServiceMessage>) {
    let mut service = ApproachService::new();
    assert_eq!(service.step(&approach, ALL, rules), None);
    let told = service.step(&approach, received, rules);
    assert_eq!(told, service.unread());
    assert_eq!(service.step(&approach, received, rules), None, "told once");
    (service.level(), told)
}

#[test]
fn before_the_final_fix_a_lost_level_goes_down_to_lateral_guidance() {
    let downgraded = (LateralAlone, Some(ServiceMessage::Downgraded));
    for published in [Lpv, LnavVnav, Lp, LpPlusV] {
        for rules in [ENDS, GOES_ON] {
            let approach = to(published, LAST_MINUTE);
            assert_eq!(left(approach, UNCORRECTED, &rules), downgraded);
        }
    }
}

#[test]
fn without_minimums_for_lateral_guidance_it_ends_there() {
    for published in [Lpv, LnavVnav, Lp, LpPlusV] {
        for final_fix in [LAST_MINUTE, FinalFix::Behind] {
            let approach = SatelliteApproach {
                has_lateral_minimums: false,
                ..to(published, final_fix)
            };
            let ended = (Ended, Some(ServiceMessage::Ended));
            assert_eq!(left(approach, UNCORRECTED, &GOES_ON), ended);
        }
    }
}

#[test]
fn behind_the_final_fix_the_deck_says_whether_a_path_down_can_go_alone() {
    let ended = (Ended, Some(ServiceMessage::Ended));
    for published in [Lpv, LnavVnav] {
        let approach = to(published, FinalFix::Behind);
        assert_eq!(left(approach, UNCORRECTED, &ENDS), ended);
        assert_eq!(left(approach, UNCORRECTED, &GOES_ON), (LateralAlone, None));
    }
    for published in [Lp, LpPlusV] {
        let approach = to(published, FinalFix::Behind);
        for rules in [ENDS, GOES_ON] {
            assert_eq!(left(approach, UNCORRECTED, &rules), ended);
        }
    }
}

#[test]
fn an_advisory_path_goes_without_a_word() {
    for published in [LnavPlusV, LpPlusV] {
        let service = ApproachService::new();
        assert_eq!(service.path(published, ALL), ServicePath::Guides);
        assert_eq!(service.path(published, UNCORRECTED), ServicePath::None);
    }
    for final_fix in [EARLY, LAST_MINUTE, FinalFix::Behind] {
        let approach = to(LnavPlusV, final_fix);
        assert_eq!(left(approach, UNCORRECTED, &ENDS), (Published, None));
        let service = ApproachService::new();
        assert!(!service.is_in_doubt(LnavPlusV, UNCORRECTED));
    }
}

#[test]
fn a_loss_before_the_level_is_settled_is_a_doubt_and_no_more() {
    for final_fix in [EARLY, FinalFix::Ahead(None)] {
        for received in [UNCORRECTED, NOTHING] {
            let approach = to(Lpv, final_fix);
            assert_eq!(left(approach, received, &ENDS), (Published, None));
            assert!(ApproachService::new().is_in_doubt(Lpv, received));
        }
    }
    // It is back in time.
    let mut service = ApproachService::new();
    assert_eq!(service.step(&to(Lpv, EARLY), UNCORRECTED, &ENDS), None);
    assert_eq!(service.step(&to(Lpv, LAST_MINUTE), ALL, &ENDS), None);
    assert!(!service.is_in_doubt(Lpv, ALL));
    // It is not.
    let mut service = ApproachService::new();
    assert_eq!(service.step(&to(Lpv, EARLY), UNCORRECTED, &ENDS), None);
    let told = service.step(&to(Lpv, LAST_MINUTE), UNCORRECTED, &ENDS);
    assert_eq!(told, Some(ServiceMessage::Downgraded));
}

#[test]
fn a_lower_level_stays_until_the_approach_is_activated_again() {
    let mut service = ApproachService::new();
    service.step(&to(Lpv, LAST_MINUTE), UNCORRECTED, &ENDS);
    for received in [ALL, UNCORRECTED] {
        let told = service.step(&to(Lpv, FinalFix::Behind), received, &ENDS);
        assert_eq!((service.level(), told), (LateralAlone, None));
    }
    assert_eq!(service.path(Lpv, ALL), ServicePath::Flagged);
}

#[test]
fn without_lateral_guidance_every_approach_by_satellite_ends() {
    let ended = (Ended, Some(ServiceMessage::Ended));
    for published in [Lnav, LnavPlusV, LnavVnav, Lp, LpPlusV, Lpv] {
        for final_fix in [LAST_MINUTE, FinalFix::Behind] {
            assert_eq!(left(to(published, final_fix), NOTHING, &GOES_ON), ended);
        }
    }
    // One that has gone down already too.
    let mut service = ApproachService::new();
    service.step(&to(Lpv, LAST_MINUTE), UNCORRECTED, &ENDS);
    let told = service.step(&to(Lpv, FinalFix::Behind), NOTHING, &ENDS);
    assert_eq!(told, Some(ServiceMessage::Ended));
}

#[test]
fn an_approach_by_a_receiver_loses_nothing_with_the_satellites() {
    for published in [Ils, Vor, Visual] {
        let approach = to(published, FinalFix::Behind);
        assert_eq!(left(approach, NOTHING, &ENDS), (Published, None));
    }
}

#[test]
fn the_scale_is_the_terminal_one_once_the_crew_knows_that_the_approach_is_over() {
    let mut service = ApproachService::new();
    service.step(&to(Lpv, FinalFix::Behind), UNCORRECTED, &ENDS);
    assert!(!service.has_course(Lpv) && !service.has_terminal_scale());
    service.read();
    assert!(service.has_course(Lpv) && service.has_terminal_scale());
    assert_eq!(service.level(), Ended);
}

#[test]
fn a_downgrade_flags_the_course_only_where_the_level_was_all_lateral() {
    for (published, has_course) in [(Lpv, true), (LnavVnav, true), (Lp, false), (LpPlusV, false)] {
        let mut service = ApproachService::new();
        service.step(&to(published, LAST_MINUTE), UNCORRECTED, &ENDS);
        assert_eq!(service.has_course(published), has_course, "{published:?}");
        service.read();
        assert!(service.has_course(published) && !service.has_terminal_scale());
    }
}
