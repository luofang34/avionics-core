// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What holds in every state, whatever the table says.

use super::super::super::Autopilot;
use super::facts::Fact::*;
use super::facts::Facts;
use crate::modes::{Lateral, Vertical};

fn vertical_armed(autopilot: &Autopilot) -> impl Iterator<Item = Vertical> {
    let descent = autopilot.descent_armed.map(|_| Vertical::Descent);
    [autopilot.altitude_armed, descent, autopilot.path_armed]
        .into_iter()
        .flatten()
}

/// The rules every state keeps.
pub(super) fn broken_rule(autopilot: &Autopilot) -> Option<&'static str> {
    let armed_altitude = match autopilot.vertical {
        _ if !autopilot.director => autopilot.altitude_armed.is_none(),
        mode if mode.captures() => autopilot.altitude_armed == Some(Vertical::Altitude),
        // Without air data there is no altitude to look for.
        mode if mode.seeks_altitude() => autopilot.altitude_armed.is_none_or(Vertical::captures),
        _ => autopilot.altitude_armed.is_none(),
    };
    let on = |lateral| autopilot.lateral == lateral || autopilot.lateral_armed == Some(lateral);
    let nothing_armed =
        autopilot.lateral_armed.is_none() && vertical_armed(autopilot).next().is_none();
    let rules = [
        (
            autopilot.director || !autopilot.engaged,
            "the autopilot follows a director",
        ),
        (
            autopilot.director || nothing_armed,
            "nothing is armed without a director",
        ),
        (
            armed_altitude,
            "the armed altitude belongs to the vertical mode",
        ),
        (
            autopilot.lateral_armed != Some(autopilot.lateral),
            "a mode is not both active and armed",
        ),
        (
            autopilot.lateral_armed.is_none_or(Lateral::navigates),
            "only a course is armed",
        ),
        (
            vertical_armed(autopilot).all(|armed| armed != autopilot.vertical),
            "a path is not both active and armed",
        ),
        (
            autopilot.path_armed != Some(Vertical::Glideslope) || on(Lateral::Localizer),
            "a glide slope is armed with its localizer",
        ),
        (
            autopilot.path_armed != Some(Vertical::Glidepath) || on(Lateral::Gps),
            "a glidepath is armed with its course",
        ),
        (
            !autopilot.director
                || autopilot.vertical != Vertical::Glideslope
                || autopilot.lateral == Lateral::Localizer,
            "a glide slope is flown on its localizer",
        ),
        (
            !autopilot.director
                || autopilot.vertical != Vertical::Glidepath
                || autopilot.lateral == Lateral::Gps,
            "a glidepath is flown on its course",
        ),
    ];
    rules.iter().find(|(kept, _)| !kept).map(|(_, rule)| *rule)
}

/// The rules of a state the laws have just worked with.
pub(super) fn broken_rule_of_step(autopilot: &Autopilot, facts: Facts) -> Option<&'static str> {
    let good = facts.has(Servos) && facts.has(Attitude) && facts.has(Air);
    let of = autopilot.of.get();
    let pitches = of.ranges.pitch_deg;
    let commanded = autopilot.commands.is_none_or(|asked| {
        asked.roll_deg.abs() <= of.banks.greatest_deg
            && (pitches.least..=pitches.greatest).contains(&asked.pitch_deg)
    });
    let rules = [
        (
            !autopilot.engaged || good,
            "the autopilot flies on good data",
        ),
        (
            !autopilot.engaged || !facts.has(Held),
            "the button takes the autopilot off",
        ),
        (
            autopilot.director == autopilot.commands.is_some(),
            "the director commands while it is on",
        ),
        (commanded, "commands stay within their limits"),
        (
            !autopilot.director || facts.has(Attitude),
            "a director has an attitude",
        ),
    ];
    rules.iter().find(|(kept, _)| !kept).map(|(_, rule)| *rule)
}
