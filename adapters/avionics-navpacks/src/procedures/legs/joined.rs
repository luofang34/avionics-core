// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The branches of a procedure joined to one row of legs.

#[cfg(test)]
mod tests;

use alloc::vec::Vec;

use avionics_base::earth::{LatLon, wrap_360};
use avionics_base::legs::{Code, Fix, Leg, LegSpeed, Path, SpeedKind};
use avionics_base::navdata::{AltitudeLimit, FixRole};

use super::coding::PublishedLeg;

/// Two fixes no farther apart than this are one place, nautical miles.
const SAME_FIX_NM: f64 = 0.1;

/// The legs of a departure or an arrival, its branches in the order they are flown.
pub(super) fn route(branches: [Vec<PublishedLeg>; 3]) -> Vec<PublishedLeg> {
    let mut legs = Vec::new();
    for published in branches.into_iter().flatten() {
        push(&mut legs, published);
    }
    legs
}

/// The legs of an approach: the way in, if one is flown, then the final segment and the
/// missed approach.
pub(super) fn approach(way_in: Vec<PublishedLeg>, core: Vec<PublishedLeg>) -> Vec<PublishedLeg> {
    let mut core = with_roles(core);
    let mut legs = Vec::new();
    for mut published in way_in {
        if published.marks.initial {
            published.leg.role = FixRole::Initial;
        }
        push(&mut legs, published);
    }
    let Some(last) = legs.last() else {
        return core;
    };
    let joined_at = legs.len().saturating_sub(1);
    let met = met(&last.leg, &legs, &core);
    let (Met::At(index) | Met::Again(index)) = met;
    let course_deg = course_deg(&core, index);
    let is_past_final_fix = final_fix(&core).is_some_and(|at| at < index);
    let mut rest = core.split_off(index.min(core.len())).into_iter();
    match (met, rest.next(), course_deg) {
        (Met::At(_), Some(first), _) => absorb(&mut legs, &first),
        (Met::Again(_), Some(first), Some(course_deg)) => legs.push(PublishedLeg {
            leg: first.leg.on_course(course_deg),
            ..first
        }),
        (_, first, _) => legs.extend(first),
    }
    // Behind the final approach fix the final approach begins where it is joined.
    if is_past_final_fix && let Some(joined) = legs.get_mut(joined_at) {
        joined.leg.role = FixRole::Final;
    }
    for published in rest {
        push(&mut legs, published);
    }
    let has_initial = legs.iter().any(|to| to.leg.role == FixRole::Initial);
    if let Some(first) = legs.first_mut()
        && !has_initial
        && first.leg.role == FixRole::Enroute
    {
        first.leg.role = FixRole::Initial;
    }
    legs
}

/// Where a way in meets the final segment: at the end of one of its legs.
enum Met {
    /// The way in ends there too.
    At(usize),
    /// The way in ends elsewhere or turned away, and that leg is flown from there.
    Again(usize),
}

/// Where in the final segment a way in goes on that ends with `last`.
///
/// It ends at a fix of the final segment, not always its first; what lies before that fix is
/// for aircraft that come another way. Where it does not end at one, it has turned back at a
/// station near the runway, which can even be the missed approach point. A procedure turn
/// then leads to the final approach fix, and what ends on the inbound line leads to the
/// first fix that lies ahead.
fn met(last: &Leg, way_in: &[PublishedLeg], core: &[PublishedLeg]) -> Met {
    let turns_back = last.code() == Code::Pi;
    let mut final_legs = core.iter().take_while(|to| !is_past_final(to.leg.role));
    let found = last
        .fix()
        .and_then(|fix| final_legs.position(|to| to.leg.fix().is_some_and(|at| is_at(at, fix))));
    match found {
        Some(index) if turns_back => Met::Again(index),
        Some(index) => Met::At(index),
        None if turns_back => Met::Again(final_fix(core).unwrap_or_default()),
        None => Met::Again(ahead_of(way_in, core).unwrap_or_default()),
    }
}

/// Which leg of a final segment ends at the final approach fix.
fn final_fix(core: &[PublishedLeg]) -> Option<usize> {
    core.iter().position(|to| to.leg.role == FixRole::Final)
}

/// The first leg of a final segment whose fix lies ahead of the last fix of a way in.
fn ahead_of(way_in: &[PublishedLeg], core: &[PublishedLeg]) -> Option<usize> {
    let from = way_in.iter().rev().find_map(|to| to.leg.fix())?;
    let mut legs = core.iter().enumerate().skip(1);
    legs.find_map(|(index, PublishedLeg { leg, .. })| {
        let course_deg = course_deg(core, index)?;
        let along_nm = from.at.about(leg.fix()?.at, course_deg).along_nm;
        (along_nm < -SAME_FIX_NM).then_some(index)
    })
}

/// The true course the leg `index` of a final segment comes to its fix on.
fn course_deg(core: &[PublishedLeg], index: usize) -> Option<f64> {
    let leg = &core.get(index)?.leg;
    if let Path::Course { deg, .. } = leg.path() {
        return Some(*deg);
    }
    let at = leg.fix()?.at;
    let place = |index: usize| -> Option<LatLon> { Some(core.get(index)?.leg.fix()?.at) };
    match index.checked_sub(1).and_then(place) {
        Some(before) => Some(wrap_360(at.course_deg(before) + 180.0)),
        None => Some(at.course_deg(place(index.checked_add(1)?)?)),
    }
}

/// The legs of the final segment and the missed approach, each with what its fix is for.
fn with_roles(core: Vec<PublishedLeg>) -> Vec<PublishedLeg> {
    let (mut on_final, mut going_around) = (false, false);
    let mut legs = Vec::new();
    for mut published in core {
        let (leg, marks) = (&mut published.leg, published.marks);
        going_around |= marks.missed;
        leg.role = if going_around {
            FixRole::Missed
        } else if marks.missed_point {
            FixRole::MissedApproachPoint
        } else if marks.is_final && !on_final {
            FixRole::Final
        } else if marks.initial {
            FixRole::Initial
        } else {
            FixRole::Enroute
        };
        // The missed approach begins behind its point, never beside it.
        leg.overfly |= leg.role == FixRole::MissedApproachPoint;
        on_final |= leg.role == FixRole::Final;
        going_around |= leg.role == FixRole::MissedApproachPoint;
        legs.push(published);
    }
    legs
}

/// Adds a leg. The first leg of a branch only names the fix the branch before it ended at.
fn push(legs: &mut Vec<PublishedLeg>, published: PublishedLeg) {
    let leg = &published.leg;
    let ended = legs.last().and_then(|last| last.leg.ends_at());
    let is_known = ended.zip(leg.fix()).is_some_and(|(at, fix)| is_at(at, fix));
    if is_known && *leg.path() == Path::Start {
        absorb(legs, &published);
    } else {
        legs.push(published);
    }
}

/// Gives the last leg what `published`, which ends at the same fix, says of that fix.
fn absorb(legs: &mut [PublishedLeg], published: &PublishedLeg) {
    let Some((PublishedLeg { leg: last, .. }, before)) = legs.split_last_mut() else {
        return;
    };
    let leg = &published.leg;
    let is_hold = matches!(last.path(), Path::Hold { .. });
    let to_hold = before.last().map(|to| &to.leg).filter(|to| {
        let ends = to.ends_at().zip(last.fix());
        ends.is_some_and(|(at, fix)| is_at(at, fix))
    });
    let is_kept = to_hold.is_some_and(|to| least_ft(to.altitude) >= least_ft(last.altitude));
    last.altitude = if is_hold && is_kept {
        // The leg to the fix keeps the minimum of the hold, which then ends where the flight passes
        // the fix again, by the limit of the leg that begins there. Without such a leg only the
        // hold itself can tell how low it may be flown.
        leg.altitude.or(last.altitude)
    } else {
        both(last.altitude, leg.altitude)
    };
    last.speed = slower(last.speed, leg.speed);
    last.overfly |= leg.overfly;
    if last.role == FixRole::Enroute || leg.role != FixRole::Enroute {
        last.role = leg.role;
    }
}

/// The altitudes at a fix that keep both limits which two branches have for it. Where there are none,
/// those of the `later`, on which the flight goes on.
fn both(earlier: Option<AltitudeLimit>, later: Option<AltitudeLimit>) -> Option<AltitudeLimit> {
    let (Some(one), Some(other)) = (earlier, later) else {
        return later.or(earlier);
    };
    let ([low, high], [other_low, other_high]) = (range(one), range(other));
    let (low, high) = (low.max(other_low), high.min(other_high));
    if low > high {
        return later;
    }
    Some(if high == f64::INFINITY {
        AltitudeLimit::AtOrAbove(low)
    } else if low == f64::NEG_INFINITY {
        AltitudeLimit::AtOrBelow(high)
    } else if low < high {
        AltitudeLimit::Between(low, high)
    } else {
        AltitudeLimit::At(low)
    })
}

/// Of two speeds at a fix the one that lets the aircraft fly less fast; the `later` where both do the
/// same.
fn slower(earlier: Option<LegSpeed>, later: Option<LegSpeed>) -> Option<LegSpeed> {
    let (Some(one), Some(other)) = (earlier, later) else {
        return later.or(earlier);
    };
    let most_kt = |speed: LegSpeed| match speed.kind {
        SpeedKind::AtOrAbove => f64::INFINITY,
        SpeedKind::At | SpeedKind::AtOrBelow => speed.kt,
    };
    Some(if most_kt(one) < most_kt(other) {
        one
    } else {
        other
    })
}

/// The lowest altitude that is allowed, feet.
fn least_ft(limit: Option<AltitudeLimit>) -> f64 {
    limit.map_or(f64::NEG_INFINITY, |limit| range(limit)[0])
}

/// The lowest and the highest altitude that a limit allows, feet.
const fn range(limit: AltitudeLimit) -> [f64; 2] {
    match limit {
        AltitudeLimit::At(feet) => [feet, feet],
        AltitudeLimit::AtOrAbove(feet) => [feet, f64::INFINITY],
        AltitudeLimit::AtOrBelow(feet) => [f64::NEG_INFINITY, feet],
        AltitudeLimit::Between(low, high) => [low, high],
    }
}

/// Whether two fixes are one place. A station and the final approach fix over it can have
/// each their own name.
fn is_at(a: &Fix, b: &Fix) -> bool {
    a.at.distance_nm(b.at) <= SAME_FIX_NM
}

const fn is_past_final(role: FixRole) -> bool {
    matches!(role, FixRole::MissedApproachPoint) || role.is_missed()
}
