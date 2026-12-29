// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! No way through a procedure is told lower than a record of it is published.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

use avionics_base::legs::{Fix, Leg};
use avionics_base::navdata::{AltitudeLimit, ProcedureKind};

use super::super::coding::PublishedLeg;
use super::super::{COMMON_PHASE, ENROUTE_PHASE, RUNWAY_PHASE};
use super::super::{ProcedureName, PublishedLegs, Route, shown};
use super::LEG_TEXT;
use super::whole_file::whole_file;
use crate::procedures::error::ProcedureError;

/// The lowest that a leg may pass its fix, feet.
const fn minimum_ft(leg: &Leg) -> Option<f64> {
    match leg.altitude {
        Some(
            AltitudeLimit::At(low) | AltitudeLimit::AtOrAbove(low) | AltitudeLimit::Between(low, _),
        ) => Some(low),
        Some(AltitudeLimit::AtOrBelow(_)) | None => None,
    }
}

fn is_at(leg: &Leg, fix: &Fix) -> bool {
    leg.fix().is_some_and(|at| at.at.distance_nm(fix.at) <= 0.1)
}

/// The records that `legs`, the way `route`, are made of, each with whether it is one of the missed
/// approach. What the final segment has before a way in meets it is for aircraft that come another
/// way.
fn records(
    published: &PublishedLegs,
    name: ProcedureName,
    route: Route<'_>,
    legs: &[PublishedLeg],
) -> Result<Vec<(PublishedLeg, bool)>, ProcedureError> {
    let runway = published.branch(name, RUNWAY_PHASE, route.runway)?;
    let common = published.branch(name, COMMON_PHASE, None)?;
    let chosen = published.branch(name, ENROUTE_PHASE, route.transition)?;
    let mut is_missed = false;
    let mut common: Vec<_> = common
        .into_iter()
        .map(|to| {
            is_missed |= to.marks.missed;
            let of = is_missed;
            is_missed |= to.marks.missed_point;
            (to, of)
        })
        .collect();
    if name.kind() == ProcedureKind::Approach {
        let meets = |fix: &Fix| {
            let mut on_final = common.iter().take_while(|(_, is_missed)| !is_missed);
            on_final.position(|(to, _)| is_at(&to.leg, fix))
        };
        let last = chosen.last().and_then(|to| to.leg.fix());
        let ahead = legs.iter().skip(chosen.len());
        let joined = last.and_then(meets);
        let joined = joined.or_else(|| ahead.filter_map(|to| to.leg.fix()).find_map(meets));
        common.drain(..joined.unwrap_or_default());
    }
    let ways = runway.into_iter().chain(chosen).map(|to| (to, false));
    Ok(ways.chain(common).collect())
}

/// The minimums of all records that no leg to the same fix keeps, by the way they are on.
fn lost(published: &PublishedLegs) -> (usize, BTreeMap<String, Vec<String>>) {
    let (mut kept, mut lost) = (0_usize, BTreeMap::new());
    for name in published.procedures.keys().copied() {
        let (airport, ident) = (shown(&name.airport), shown(&name.ident));
        for (runway, transition) in published.ways(name) {
            let route = Route {
                runway: runway.as_deref(),
                transition: transition.as_deref(),
            };
            let legs = published.of(&airport, name.kind(), &ident, route);
            let records = legs.and_then(|legs| {
                let records = records(published, name, route, &legs)?;
                Ok((legs, records))
            });
            // Without a fix that the file does not have there is no way, which another test
            // looks at.
            let Ok((legs, records)) = records else {
                continue;
            };
            for (record, is_missed) in records {
                let (Some(fix), Some(least_ft)) = (record.leg.fix(), minimum_ft(&record.leg))
                else {
                    continue;
                };
                let mut there = legs.iter().map(|to| &to.leg).filter(|leg| {
                    // What is flown after the approach keeps nothing on the way to it.
                    is_at(leg, fix) && leg.role.is_missed() == is_missed
                });
                if there.any(|leg| minimum_ft(leg).is_some_and(|ft| ft >= least_ft)) {
                    kept = kept.wrapping_add(1);
                } else {
                    let way = format!("{airport} {ident} {runway:?} {transition:?}");
                    let lost: &mut Vec<_> = lost.entry(way).or_default();
                    lost.push(format!("{} {least_ft}", fix.ident));
                }
            }
        }
    }
    (kept, lost)
}

#[test]
fn some_leg_keeps_the_minimum_of_each_record_of_a_way() {
    tracing_subscriber::fmt().with_test_writer().try_init().ok();
    let files = vec![Some(LEG_TEXT.to_vec()), whole_file()];
    for bytes in files.into_iter().flatten() {
        let published = PublishedLegs::read(&bytes).expect("the file is readable");
        let (kept, lost) = lost(&published);
        tracing::info!("{kept} minimums are kept, {} ways lose one", lost.len());
        assert!(kept > 0);
        assert_eq!(lost, BTreeMap::new());
    }
}
