// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The stations that the approaches of a whole cycle are flown by.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use core::ops::ControlFlow;

use avionics_base::navdata::FinalStationKind::{Beacon, Localizer, Range};
use avionics_base::navdata::{ApproachGuidance, NavDb, ProcedureHead, ProcedureKind};

use super::whole_file::whole_file;
use crate::procedures::Procedures;

/// Tested only where there is the text file of a whole cycle.
#[test]
fn every_approach_that_a_radio_guides_has_its_station() {
    tracing_subscriber::fmt().with_test_writer().try_init().ok();
    let Some(bytes) = whole_file() else {
        tracing::info!("skipped: there is no text file of a whole cycle");
        return;
    };
    let procedures = Procedures::read(&bytes, None).unwrap();
    let text = core::str::from_utf8(&bytes).unwrap();
    let of_approach = |line: &&str| {
        line.starts_with('S')
            && matches!(line.get(4..5), Some("P" | "H"))
            && line.get(12..13) == Some("F")
    };
    let airports: BTreeSet<&str> = text
        .lines()
        .filter(of_approach)
        .map(|line| line[6..10].trim())
        .collect();
    let mut stations = BTreeMap::new();
    for airport in airports {
        let mut each = |head: &ProcedureHead<'_>| {
            if head.kind == ProcedureKind::Approach {
                let station = procedures.final_station(airport, head.key).unwrap();
                let kind = station.map(|station| station.kind);
                assert!(station.is_none_or(|station| station.khz.is_some()));
                let wanted = match head.guidance {
                    ApproachGuidance::Ils | ApproachGuidance::Localizer => kind == Some(Localizer),
                    ApproachGuidance::Vor => kind == Some(Range),
                    ApproachGuidance::Ndb => kind == Some(Beacon),
                    _ => kind.is_none(),
                };
                assert!(wanted, "{airport} {}: {station:?}", head.key);
                let count = stations.entry(format!("{:?}", head.guidance)).or_insert(0);
                *count += 1;
            }
            ControlFlow::Continue(())
        };
        let found = procedures.procedures(airport, usize::MAX, &mut each);
        assert!(found.unwrap().covered, "{airport}");
    }
    tracing::info!("{stations:?}");
    assert!(!stations.is_empty());
}
