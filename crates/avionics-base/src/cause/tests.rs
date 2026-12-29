// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use std::collections::HashSet;

use super::*;
use crate::readings::UnitKind;

const fn display(number: u8) -> About {
    About::Unit(Unit {
        kind: UnitKind::Display,
        number,
    })
}

#[test]
fn the_same_cause_is_of_one_kind_and_about_one_thing_in_whatever_stage() {
    let hot = Cause::new(What::Unit(FaultKind::Temperature), display(1));
    let hotter = Cause { stage: 1, ..hot };
    assert_ne!(hot, hotter);
    assert!(hot.is_same_as(&hotter) && hotter.is_same_as(&hot));
    let silent = Cause::new(What::Unit(FaultKind::Silent), display(1));
    assert!(!hot.is_same_as(&silent));
    let of = |about| Cause::new(What::Unit(FaultKind::Temperature), about);
    let others = [
        display(1),
        display(2),
        About::Deck,
        About::Item(1),
        About::Item(2),
    ];
    let same = others.map(|about| hot.is_same_as(&of(about)));
    assert_eq!(same, [true, false, false, false, false]);
    assert!(!of(About::Item(1)).is_same_as(&of(About::Item(2))));
}

#[test]
fn a_cause_has_no_stage_beyond_its_last() {
    let hot = Cause::new(What::Unit(FaultKind::Temperature), About::Deck);
    assert_eq!(hot.in_stage(0), Some(hot));
    assert_eq!(hot.in_stage(hot.what().stages()), None);
}

/// The place of each in the list. The compiler asks for one for each new kind.
const fn place(kind: FaultKind) -> usize {
    match kind {
        FaultKind::Hardware => 0,
        FaultKind::ConfigurationError => 1,
        FaultKind::ConfigurationMissing => 2,
        FaultKind::BackupInterface => 3,
        FaultKind::Temperature => 4,
        FaultKind::PowerSupply => 5,
        FaultKind::NetworkConflict => 6,
        FaultKind::NetworkAddress => 7,
        FaultKind::NotCalibrated => 8,
        FaultKind::MagnetometerNotCalibrated => 9,
        FaultKind::MagneticAnomaly => 10,
        FaultKind::FieldModelInvalid => 11,
        FaultKind::FieldModelOutOfDate => 12,
        FaultKind::AudioDatabaseMissing => 13,
        FaultKind::AudioDatabaseIncompatible => 14,
        FaultKind::DatabaseError => 15,
        FaultKind::AntennaOpen => 16,
        FaultKind::AntennaShorted => 17,
        FaultKind::ReceiverService => 18,
        FaultKind::Silent => 19,
        FaultKind::CourseMismatch => 20,
    }
}

/// The same for what an autopilot tells.
const fn place_of_autopilot(cause: AutopilotCause) -> usize {
    match cause {
        AutopilotCause::DisconnectedByHand => 0,
        AutopilotCause::DisconnectedByItself => 1,
        AutopilotCause::YawDamperOffByHand => 2,
        AutopilotCause::YawDamperOffByItself => 3,
        AutopilotCause::LateralModeLost => 4,
        AutopilotCause::VerticalModeLost => 5,
        AutopilotCause::NearsSlowest => 6,
        AutopilotCause::TooSlow => 7,
        AutopilotCause::TooFast => 8,
        AutopilotCause::LevelsByItself => 9,
        AutopilotCause::EffortRight => 10,
        AutopilotCause::EffortLeft => 11,
        AutopilotCause::EffortUp => 12,
        AutopilotCause::EffortDown => 13,
        AutopilotCause::ServoFailed => 14,
        AutopilotCause::TrimSwitchStuck => 15,
        AutopilotCause::SystemFailed => 16,
        AutopilotCause::TestRuns => 17,
        AutopilotCause::TestFailed => 18,
        AutopilotCause::WaitsForLowerAltitude => 19,
    }
}

#[test]
fn a_deck_that_goes_through_all_meets_each_once_with_a_stage_at_least() {
    for (nth, kind) in FaultKind::ALL.into_iter().enumerate() {
        assert_eq!(place(kind), nth, "{kind:?}");
    }
    for (nth, cause) in AutopilotCause::ALL.into_iter().enumerate() {
        assert_eq!(place_of_autopilot(cause), nth, "{cause:?}");
    }
    let all: HashSet<What> = What::all().collect();
    assert_eq!(all.len(), FaultKind::ALL.len() + AutopilotCause::ALL.len());
    assert!(all.iter().all(|what| what.stages() > 0));
}
