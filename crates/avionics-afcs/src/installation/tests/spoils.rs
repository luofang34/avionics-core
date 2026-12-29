// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Ways to spoil a deck. One for something that a deck does not have leaves that deck as it is.

use super::super::*;

/// Puts another number in the place of one.
type Spoil = fn(&mut Installation, f64);

/// Every number that an installation can hold, by its name.
pub(super) const VALUES: [(&str, Spoil); 59] = [
    ("ranges.pitch_deg.least", |of, x| {
        of.ranges.pitch_deg.least = x
    }),
    ("ranges.pitch_deg.greatest", |of, x| {
        of.ranges.pitch_deg.greatest = x
    }),
    ("ranges.pitch_deg.step", |of, x| {
        of.ranges.pitch_deg.step = x
    }),
    ("ranges.vertical_speed_fpm.least", |of, x| {
        of.ranges.vertical_speed_fpm.least = x
    }),
    ("ranges.vertical_speed_fpm.greatest", |of, x| {
        of.ranges.vertical_speed_fpm.greatest = x
    }),
    ("ranges.vertical_speed_fpm.step", |of, x| {
        of.ranges.vertical_speed_fpm.step = x
    }),
    ("ranges.airspeed_kt.least", |of, x| {
        of.ranges.airspeed_kt.least = x
    }),
    ("ranges.airspeed_kt.greatest", |of, x| {
        of.ranges.airspeed_kt.greatest = x
    }),
    ("ranges.airspeed_kt.step", |of, x| {
        of.ranges.airspeed_kt.step = x
    }),
    ("ranges.altitude_by_wheel.step_ft", |of, x| {
        wheel(of, |by| by.step_ft = x);
    }),
    ("ranges.altitude_by_wheel.most_ft", |of, x| {
        wheel(of, |by| by.most_ft = x);
    }),
    ("ranges.airspeed_on_ground", |of, x| {
        if let AirspeedOnGround::Fixed(kt) = &mut of.ranges.airspeed_on_ground {
            *kt = x;
        }
    }),
    ("steepest.pitch_deg", |of, x| of.steepest.pitch_deg = x),
    ("steepest.bank_deg", |of, x| of.steepest.bank_deg = x),
    ("banks.greatest_deg", |of, x| of.banks.greatest_deg = x),
    ("banks.roll_hold.from_deg", |of, x| {
        of.banks.roll_hold.from_deg = x
    }),
    ("banks.roll_hold.to_deg", |of, x| {
        of.banks.roll_hold.to_deg = x
    }),
    ("banks.by_navigator_deg", |of, x| {
        of.banks.by_navigator_deg = of.banks.by_navigator_deg.map(|_| x)
    }),
    ("banks.to_heading", |of, x| {
        bank(&mut of.banks.to_heading, x)
    }),
    ("banks.onto_course", |of, x| {
        bank(&mut of.banks.onto_course, x)
    }),
    ("banks.along_course", |of, x| {
        bank(&mut of.banks.along_course, x)
    }),
    ("rules.descent.met_again.beyond_ft", |of, x| {
        of.rules.descent.met_again.beyond_ft = x
    }),
    ("rules.descent.met_again.within_ft", |of, x| {
        of.rules.descent.met_again.within_ft = x
    }),
    ("rules.go_around.pitch_deg", |of, x| {
        of.rules.go_around.pitch_deg = x
    }),
    ("rules.descent.jump_ft", |of, x| {
        of.rules.descent.jump_ft = of.rules.descent.jump_ft.map(|_| x)
    }),
    ("rules.descent.lost_when_fast_ft", |of, x| {
        of.rules.descent.lost_when_fast_ft = of.rules.descent.lost_when_fast_ft.map(|_| x)
    }),
    ("speeds.slow.rule.told_at_kt", |of, x| {
        slow(of).rule.told_at_kt = x
    }),
    ("speeds.slow.rule.begins", |of, x| {
        begins(&mut slow(of).rule, x)
    }),
    ("speeds.slow.rule.ends", |of, x| ends(&mut slow(of).rule, x)),
    ("speeds.slow.critical.rule.told_at_kt", |of, x| {
        critical(of, |rule| rule.told_at_kt = x)
    }),
    ("speeds.slow.critical.rule.begins", |of, x| {
        // Neither deck has an airspeed there.
        critical(of, |rule| rule.begins = SlowSign::Airspeed(x));
    }),
    ("speeds.slow.critical.rule.ends", |of, x| {
        critical(of, |rule| ends(rule, x))
    }),
    ("speeds.fast.from_kt", |of, x| of.speeds.fast.from_kt = x),
    ("speeds.fast.until_kt", |of, x| of.speeds.fast.until_kt = x),
    ("stability.watches_above_ft", |of, x| {
        stability(of).watches_above_ft = x
    }),
    ("stability.ends_below_ft", |of, x| {
        stability(of).ends_below_ft = x
    }),
    ("stability.bank_deg.from", |of, x| {
        stability(of).bank_deg.from = x
    }),
    ("stability.bank_deg.full", |of, x| {
        stability(of).bank_deg.full = x
    }),
    ("stability.bank_deg.until", |of, x| {
        stability(of).bank_deg.until = x
    }),
    ("stability.nose_up_deg.from", |of, x| {
        stability(of).nose_up_deg.from = x
    }),
    ("stability.nose_up_deg.full", |of, x| {
        stability(of).nose_up_deg.full = x
    }),
    ("stability.nose_up_deg.until", |of, x| {
        stability(of).nose_up_deg.until = x
    }),
    ("stability.nose_down_deg.from", |of, x| {
        stability(of).nose_down_deg.from = x
    }),
    ("stability.nose_down_deg.full", |of, x| {
        stability(of).nose_down_deg.full = x
    }),
    ("stability.nose_down_deg.until", |of, x| {
        stability(of).nose_down_deg.until = x
    }),
    ("stability.fast_kt.from", |of, x| {
        stability(of).fast_kt.from = x
    }),
    ("stability.fast_kt.full", |of, x| {
        stability(of).fast_kt.full = x
    }),
    ("stability.fast_kt.until", |of, x| {
        stability(of).fast_kt.until = x
    }),
    ("stability.slow.limit_kt.from", |of, x| {
        slow_push(of, |limit| limit.from = x)
    }),
    ("stability.slow.limit_kt.full", |of, x| {
        slow_push(of, |limit| limit.full = x)
    }),
    ("stability.slow.limit_kt.until", |of, x| {
        slow_push(of, |limit| limit.until = x)
    }),
    ("stability.slow.strength", |of, x| {
        if let SlowPush::StallWarning { strength, .. } = &mut stability(of).slow {
            *strength = x;
        }
    }),
    ("stability.in_flight.ground_speed_kt", |of, x| {
        if let Some(speeds) = &mut stability(of).in_flight {
            speeds.ground_speed_kt = x;
        }
    }),
    ("stability.in_flight.true_airspeed_kt", |of, x| {
        if let Some(speeds) = &mut stability(of).in_flight {
            speeds.true_airspeed_kt = x;
        }
    }),
    ("stability.level.heights.above_ft", |of, x| {
        if let Some(heights) = &mut stability(of).level.heights {
            heights.above_ft = x;
        }
    }),
    ("stability.level.heights.below_ft", |of, x| {
        if let Some(heights) = &mut stability(of).level.heights {
            heights.below_ft = x;
        }
    }),
    ("effort.share", |of, x| {
        if let Some(effort) = &mut of.effort {
            effort.share = x;
        }
    }),
    ("trim_rate.airspeed_kt", |of, x| {
        trim(of, |point| point.airspeed_kt = x)
    }),
    ("trim_rate.rate", |of, x| trim(of, |point| point.rate = x)),
];

/// Its slowest airspeed, which both decks have.
pub(super) fn slow(of: &mut Installation) -> &mut SlowLimit {
    of.speeds.slow.as_mut().unwrap()
}

/// Its envelope protection, which both decks have.
pub(super) fn stability(of: &mut Installation) -> &mut Stability {
    of.stability.as_mut().unwrap()
}

pub(super) fn wheel(of: &mut Installation, change: impl FnOnce(&mut WheelAltitude)) {
    if let Some(wheel) = &mut of.ranges.altitude_by_wheel {
        change(wheel);
    }
}

fn bank(of: &mut TurnBank, x: f64) {
    if let TurnBank::Most(deg) = of {
        *deg = x;
    }
}

fn begins(rule: &mut SlowRule, x: f64) {
    if let SlowSign::Airspeed(kt) = &mut rule.begins {
        *kt = x;
    }
}

pub(super) const fn ends(rule: &mut SlowRule, x: f64) {
    let (SlowEnd::Airspeed(kt) | SlowEnd::AboveWarning(kt)) = &mut rule.ends;
    *kt = x;
}

pub(super) fn critical(of: &mut Installation, change: impl FnOnce(&mut SlowRule)) {
    if let Some(critical) = &mut slow(of).critical {
        change(&mut critical.rule);
    }
}

pub(super) fn slow_push(of: &mut Installation, change: impl FnOnce(&mut PushLimit)) {
    if let SlowPush::Airspeed { limit_kt, .. } = &mut stability(of).slow {
        change(limit_kt);
    }
}

pub(super) fn trim(of: &mut Installation, change: impl Fn(&mut TrimPoint)) {
    if let TrimRate::ByAirspeed(points) = &mut of.trim_rate {
        points.iter_mut().for_each(change);
    }
}
