// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use std::string::ToString;
use std::vec::Vec;

use super::*;
use crate::modes::{Vertical, VerticalModes};
use crate::shown::SetBack;

mod contradictions;
pub(crate) mod decks;
mod spoils;

use decks::{FIRST, SECOND};

fn faults(of: &Installation) -> Vec<Fault> {
    of.faults().collect()
}

/// The first deck with one change.
fn with(change: impl FnOnce(&mut Installation)) -> Installation {
    let mut changed = FIRST;
    change(&mut changed);
    changed
}

#[test]
fn a_deck_whose_rules_are_all_written_passes_whole() {
    assert_eq!(faults(&FIRST), []);
    assert_eq!(FIRST.checked().map(|checked| *checked.get()), Ok(FIRST));
}

#[test]
fn a_deck_that_asks_for_more_hears_which_rules_are_missing() {
    let missing = [
        MissingRule::BackCourseKey,
        MissingRule::VorApproach,
        MissingRule::SteeringByHand,
        MissingRule::PresentAirspeedOnGround,
        MissingRule::BankOfTurns,
        MissingRule::CourseNearOnly,
        MissingRule::RadialEndsWithSignal,
        MissingRule::ApproachEndsWithVectors,
        MissingRule::ArcFlownOut,
        MissingRule::ArcOnceLeft,
        MissingRule::Descent(MissingDescentRule::AfterTime),
        MissingRule::Descent(MissingDescentRule::LostByJump),
        MissingRule::Descent(MissingDescentRule::LostWithDisplay),
        MissingRule::Descent(MissingDescentRule::NextArmed),
        MissingRule::Descent(MissingDescentRule::Changed),
        MissingRule::Descent(MissingDescentRule::ArmedWhileBarred),
        MissingRule::AirspeedNeverAway,
        MissingRule::GoAroundAsOne,
        MissingRule::DisconnectedWithDisplay,
        MissingRule::ToneApart,
        MissingRule::FailingTest,
        MissingRule::StuckTrimSwitch,
        MissingRule::ModesSetBack,
        MissingRule::SlowToldBefore,
        MissingRule::SlowInSomeModes,
        MissingRule::FastInSomeModes,
        MissingRule::ProtectionBySpeed,
        MissingRule::UnevenPush,
        MissingRule::SlowPushLater,
        MissingRule::LevelNotWhenSlow,
        MissingRule::SustainedEffort,
        MissingRule::TrimRateByAirspeed,
    ];
    assert_eq!(faults(&SECOND), missing.map(Fault::NoRule));
    let refused = SECOND.checked().map(|_| ());
    assert_eq!(refused, Err(Fault::NoRule(MissingRule::BackCourseKey)));
}

/// Another number in a rule that is written is no reason to refuse it.
#[test]
fn other_numbers_in_a_written_rule_pass() {
    let changed = with(|of| {
        of.ranges.vertical_speed_fpm.greatest = 1_500.0;
        of.ranges.airspeed_kt.least = 70.0;
        of.banks.greatest_deg = 25.0;
        of.steepest.bank_deg = 60.0;
        of.rules.go_around.pitch_deg = 8.0;
    });
    assert_eq!(faults(&changed), []);
}

/// An aircraft goes without what it does not have, and no rule is missing for that.
#[test]
fn what_an_aircraft_goes_without_needs_no_rule() {
    let bare = with(|of| {
        of.fitted = Fitted::default();
        of.ranges.altitude_by_wheel = None;
        of.speeds.slow = None;
        of.rules.descent.lost_when_fast_ft = None;
        of.banks.by_navigator_deg = None;
        spoils::stability(of).level.heights = None;
        spoils::stability(of).off_after = None;
    });
    assert_eq!(faults(&bare), []);
    let unprotected = with(|of| of.stability = None);
    assert_eq!(faults(&unprotected), []);
}

/// Each value in turn is no number, in each deck that has it: it is named, and nothing passes.
#[test]
fn a_value_that_is_no_finite_number_is_refused_by_its_name() {
    for (name, spoil) in spoils::VALUES {
        let mut tried = false;
        for deck in [FIRST, SECOND] {
            for odd in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                let mut of = deck;
                spoil(&mut of, odd);
                if of != deck {
                    tried = true;
                    assert_eq!(faults(&of).first(), Some(&Fault::NotFinite(name)), "{odd}");
                    assert_eq!(of.checked().err(), Some(Fault::NotFinite(name)));
                }
            }
        }
        assert!(tried, "neither deck has {name}");
    }
}

/// A number that is added to an installation, and that nobody looks at, is found: every number of
/// a deck is spoilt here, and each has to be named.
#[test]
fn no_value_of_an_installation_is_left_out() {
    for deck in [FIRST, SECOND] {
        let mut of = deck;
        for (_, spoil) in spoils::VALUES {
            spoil(&mut of, f64::NAN);
        }
        let written = std::format!("{of:?}");
        assert!(!written.contains('.'), "a number is not spoilt: {written}");
        let spoilt = written.matches("NaN").count();
        assert_eq!(of.not_finite().count(), spoilt, "{written}");
    }
}

#[test]
fn values_that_do_not_fit_together_are_refused_with_both_names() {
    for (deck, change, [value, with]) in &contradictions::CONTRADICTIONS {
        let mut of = *deck;
        change(&mut of);
        let expected = Fault::Contradicts { value, with };
        let found = faults(&of);
        assert!(found.contains(&expected), "{expected:?} in {found:?}");
        assert!(
            matches!(of.checked(), Err(Fault::Contradicts { .. })),
            "{value}"
        );
    }
}

/// A rule is asked for by one field alone as well, whatever the others say.
#[test]
fn each_way_to_ask_for_a_missing_rule_is_seen() {
    let asked: [(MissingRule, contradictions::Change); 17] = [
        (MissingRule::BankOfTurns, |of| {
            of.banks.along_course = TurnBank::Most(10.0);
        }),
        (MissingRule::BankOfTurns, |of| {
            of.banks.to_heading = TurnBank::Most(20.0);
        }),
        (MissingRule::RadialEndsWithSignal, |of| {
            of.rules.radial_ends_with_signal = true;
        }),
        (MissingRule::ApproachEndsWithVectors, |of| {
            of.rules.approach_ends_with_vectors = true;
        }),
        (MissingRule::ArcFlownOut, |of| {
            of.rules.arc.is_flown_out = true;
        }),
        (MissingRule::ArcOnceLeft, |of| {
            of.rules.arc.ends_when_left = true;
        }),
        (MissingRule::Descent(MissingDescentRule::NextArmed), |of| {
            of.rules.descent.arms_next = true;
        }),
        (MissingRule::Descent(MissingDescentRule::Changed), |of| {
            of.rules.descent.ends_when_changed = true;
        }),
        (
            MissingRule::Descent(MissingDescentRule::ArmedWhileBarred),
            |of| {
                of.rules.descent.is_armed_while_barred = true;
            },
        ),
        (MissingRule::AirspeedNeverAway, |of| {
            of.rules.airspeed_never_leads_away = true;
        }),
        (MissingRule::DisconnectedWithDisplay, |of| {
            of.rules.disconnects_with_flight_display = true;
        }),
        (MissingRule::FailingTest, |of| {
            of.alerts.test.fails_by_button = true;
        }),
        (MissingRule::SlowToldBefore, |of| {
            spoils::slow(of).rule.told_at_kt = 62.0;
        }),
        (MissingRule::ModesSetBack, |of| {
            spoils::slow(of).rule.sets_back = Some(SetBack::Vertical);
        }),
        (MissingRule::FastInSomeModes, |of| {
            of.speeds.fast.by_hand = true
        }),
        (MissingRule::FastInSomeModes, |of| {
            of.speeds.fast.modes = VerticalModes::NONE.and(Vertical::Pitch);
        }),
        (MissingRule::UnevenPush, |of| {
            spoils::stability(of).nose_down_deg.until = -13.0;
        }),
    ];
    for (rule, change) in asked {
        assert_eq!(faults(&with(change)), [Fault::NoRule(rule)]);
    }
}

#[test]
fn a_fault_says_what_is_wrong() {
    let words = [
        Fault::NotFinite("effort.share"),
        Fault::Contradicts {
            value: "alerts.tone",
            with: "alerts.flash",
        },
        Fault::NoRule(MissingRule::VorApproach),
    ]
    .map(|fault| fault.to_string());
    let expected = [
        "effort.share is no finite number",
        "alerts.tone does not fit alerts.flash",
        "there is no rule yet for VorApproach",
    ];
    assert_eq!(words, expected);
}
