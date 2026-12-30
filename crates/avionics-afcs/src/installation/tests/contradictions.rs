// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Decks in which two values do not fit together.

use core::time::Duration;

use super::super::*;
use super::decks::{FIRST, SECOND};
use super::spoils::{critical, ends, slow, slow_push, stability, trim, wheel};
use crate::modes::VerticalModes;

/// What is changed in a deck.
pub(super) type Change = fn(&mut Installation);

/// The deck, what is changed in it, and the two names that then do not fit.
pub(super) type Contradiction = (Installation, Change, [&'static str; 2]);

pub(super) static CONTRADICTIONS: [Contradiction; 48] = [
    (
        FIRST,
        |of| of.ranges.pitch_deg.least = 20.0,
        ["ranges.pitch_deg.least", "ranges.pitch_deg.greatest"],
    ),
    (
        FIRST,
        |of| of.ranges.pitch_deg.step = 0.0,
        ["ranges.pitch_deg.step", "ranges.pitch_deg"],
    ),
    (
        FIRST,
        |of| of.ranges.vertical_speed_fpm.greatest = -2_100.0,
        [
            "ranges.vertical_speed_fpm.least",
            "ranges.vertical_speed_fpm.greatest",
        ],
    ),
    (
        FIRST,
        |of| of.ranges.vertical_speed_fpm.step = 4_001.0,
        [
            "ranges.vertical_speed_fpm.step",
            "ranges.vertical_speed_fpm",
        ],
    ),
    (
        FIRST,
        |of| of.ranges.vertical_speed_fpm.least = 100.0,
        ["ranges.vertical_speed_fpm", "level flight"],
    ),
    (
        FIRST,
        |of| of.ranges.vertical_speed_fpm.greatest = -100.0,
        ["ranges.vertical_speed_fpm", "level flight"],
    ),
    (
        FIRST,
        |of| of.ranges.airspeed_kt.least = 160.0,
        ["ranges.airspeed_kt.least", "ranges.airspeed_kt.greatest"],
    ),
    (
        FIRST,
        |of| of.ranges.airspeed_kt.step = -1.0,
        ["ranges.airspeed_kt.step", "ranges.airspeed_kt"],
    ),
    (
        FIRST,
        |of| wheel(of, |by| by.step_ft = 250.0),
        [
            "ranges.altitude_by_wheel.step_ft",
            "ranges.altitude_by_wheel.most_ft",
        ],
    ),
    (
        FIRST,
        |of| wheel(of, |by| by.step_ft = 0.0),
        [
            "ranges.altitude_by_wheel.step_ft",
            "ranges.altitude_by_wheel.most_ft",
        ],
    ),
    (
        FIRST,
        |of| of.ranges.airspeed_on_ground = AirspeedOnGround::Fixed(59.0),
        ["ranges.airspeed_on_ground", "ranges.airspeed_kt"],
    ),
    (
        FIRST,
        |of| of.steepest.pitch_deg = 20.0,
        ["steepest.pitch_deg", "ranges.pitch_deg"],
    ),
    (
        FIRST,
        |of| of.steepest.bank_deg = 30.0,
        ["steepest.bank_deg", "banks.greatest_deg"],
    ),
    (
        FIRST,
        |of| of.banks.greatest_deg = 0.0,
        ["banks.greatest_deg", "a turn"],
    ),
    (
        FIRST,
        |of| of.banks.roll_hold.from_deg = 21.0,
        ["banks.roll_hold.from_deg", "banks.roll_hold.to_deg"],
    ),
    (
        FIRST,
        |of| of.banks.roll_hold.to_deg = 31.0,
        ["banks.roll_hold.to_deg", "banks.greatest_deg"],
    ),
    (
        FIRST,
        |of| of.banks.by_navigator_deg = Some(31.0),
        ["banks.by_navigator_deg", "banks.greatest_deg"],
    ),
    (
        SECOND,
        |of| of.banks.to_heading = TurnBank::Most(23.0),
        ["banks.to_heading", "banks.greatest_deg"],
    ),
    (
        SECOND,
        |of| of.banks.onto_course = TurnBank::Most(0.0),
        ["banks.onto_course", "banks.greatest_deg"],
    ),
    (
        SECOND,
        |of| of.banks.along_course = TurnBank::Most(23.0),
        ["banks.along_course", "banks.greatest_deg"],
    ),
    (
        FIRST,
        |of| of.rules.descent.met_again.within_ft = 51.0,
        [
            "rules.descent.met_again.within_ft",
            "rules.descent.met_again.beyond_ft",
        ],
    ),
    (
        SECOND,
        |of| of.rules.descent.jump_ft = Some(0.0),
        ["rules.descent.jump_ft", "a jump"],
    ),
    (
        SECOND,
        |of| of.rules.descent.lost_when_fast_ft = Some(199.0),
        [
            "rules.descent.lost_when_fast_ft",
            "rules.descent.met_again.within_ft",
        ],
    ),
    (
        FIRST,
        |of| of.rules.go_around.pitch_deg = 21.0,
        ["rules.go_around.pitch_deg", "ranges.pitch_deg"],
    ),
    (
        SECOND,
        |of| of.alerts.tone = Some(Duration::from_secs(6)),
        ["alerts.tone", "alerts.flash"],
    ),
    (
        SECOND,
        |of| of.alerts.test.fails_after = Some(Duration::from_secs(7)),
        ["alerts.test.fails_after", "alerts.test.runs"],
    ),
    (
        FIRST,
        |of| slow(of).rule.told_at_kt = 59.0,
        ["speeds.slow.rule.told_at_kt", "speeds.slow.rule.begins"],
    ),
    (
        FIRST,
        |of| ends(&mut slow(of).rule, 59.0),
        ["speeds.slow.rule.ends", "speeds.slow.rule.begins"],
    ),
    (
        FIRST,
        |of| slow(of).rule.ends = SlowEnd::AboveWarning(2.0),
        ["speeds.slow.rule.ends", "speeds.slow.rule.begins"],
    ),
    (
        SECOND,
        |of| critical(of, |rule| ends(rule, -1.0)),
        [
            "speeds.slow.critical.rule.ends",
            "speeds.slow.critical.rule.begins",
        ],
    ),
    (
        SECOND,
        |of| {
            let slow = slow(of);
            slow.critical = slow.critical.map(|critical| CriticalModes {
                modes: VerticalModes::NONE,
                ..critical
            });
        },
        ["speeds.slow.critical.modes", "a mode"],
    ),
    (
        FIRST,
        |of| of.speeds.fast.until_kt = 154.0,
        ["speeds.fast.until_kt", "speeds.fast.from_kt"],
    ),
    (
        FIRST,
        |of| of.speeds.fast.until_kt = 60.0,
        ["speeds.fast.until_kt", "speeds.slow.rule.told_at_kt"],
    ),
    (
        FIRST,
        |of| stability(of).ends_below_ft = 501.0,
        ["stability.ends_below_ft", "stability.watches_above_ft"],
    ),
    (
        FIRST,
        |of| stability(of).bank_deg.until = 46.0,
        ["stability.bank_deg.from", "stability.bank_deg"],
    ),
    (
        FIRST,
        |of| stability(of).nose_up_deg.full = 20.0,
        ["stability.nose_up_deg.from", "stability.nose_up_deg"],
    ),
    (
        FIRST,
        |of| stability(of).nose_down_deg.from = 15.0,
        ["stability.nose_down_deg.from", "stability.nose_down_deg"],
    ),
    (
        FIRST,
        |of| stability(of).nose_up_deg.until = -10.0,
        [
            "stability.nose_down_deg.until",
            "stability.nose_up_deg.until",
        ],
    ),
    (
        FIRST,
        |of| stability(of).fast_kt.until = 165.0,
        ["stability.fast_kt.from", "stability.fast_kt"],
    ),
    (
        FIRST,
        |of| slow_push(of, |limit| limit.from = 56.0),
        ["stability.slow", "a push"],
    ),
    (
        SECOND,
        |of| {
            stability(of).slow = SlowPush::StallWarning {
                strength: 1.1,
                after: Duration::ZERO,
            };
        },
        ["stability.slow", "a push"],
    ),
    (
        FIRST,
        |of| slow_push(of, |limit| limit.until = 159.0),
        ["stability.slow.limit_kt.until", "stability.fast_kt.until"],
    ),
    (
        FIRST,
        |of| stability(of).level.within = Duration::from_secs(9),
        ["stability.level.after", "stability.level.within"],
    ),
    (
        FIRST,
        |of| stability(of).level.within = Duration::from_secs(21),
        ["stability.level.within", "what is remembered"],
    ),
    (
        FIRST,
        |of| {
            stability(of).level.heights = Some(LevelHeights {
                above_ft: 1_400.0,
                below_ft: 1_500.0,
            });
        },
        [
            "stability.level.heights.below_ft",
            "stability.level.heights.above_ft",
        ],
    ),
    (
        SECOND,
        |of| trim(of, |point| point.airspeed_kt = 80.0),
        ["trim_rate.airspeed_kt", "the one before"],
    ),
    (
        SECOND,
        |of| trim(of, |point| point.rate = 0.0),
        ["trim_rate.rate", "a share"],
    ),
    (
        SECOND,
        |of| {
            of.effort = of.effort.map(|effort| Effort {
                share: 1.0,
                ..effort
            })
        },
        ["effort.share", "a share"],
    ),
];
