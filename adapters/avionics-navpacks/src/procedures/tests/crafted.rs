// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Files that nobody publishes, with far more in one place than any procedure has.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::navdata::{MOST_PROCEDURE_LEGS, NavDb, NavDbError};

use super::made_up::{file, leg, records};
use super::{heads, read};
use crate::procedures::{ProcedureError, Procedures};

const ALTERNATING: [&str; 2] = ["ALFAAQQPC", "BRAVOQQPC"];

/// Legs of an arrival of QQAA in `branch`, the last of them of no kind there is.
fn long(branch: &str, legs: usize) -> impl Iterator<Item = String> {
    let fixes = ALTERNATING.into_iter().cycle().take(legs).enumerate();
    fixes.map(move |(index, fix)| {
        let code = if index + 1 == legs { "XX" } else { "TF" };
        leg(["QQAA", "E", "LONGG1", branch, "010"], fix, code, &[])
    })
}

/// Its last leg would be unreadable, so it is refused before any is made of its record.
#[test]
fn a_branch_that_is_too_long_is_refused_before_its_legs_are_made() {
    let answer = |legs| {
        let all: Vec<_> = records().into_iter().chain(long("5", legs)).collect();
        let procedures = read(&all);
        let refused = procedures.legs("QQAA", "LONGG1", None).unwrap_err();
        let told = procedures.procedure("QQAA", "LONGG1", None, &mut |_| {});
        (matches!(refused, ProcedureError::TooLong { .. }), told)
    };
    assert_eq!(
        answer(MOST_PROCEDURE_LEGS),
        (false, Err(NavDbError::Unreadable))
    );
    let too_long = (true, Err(NavDbError::TooLong));
    assert_eq!(answer(MOST_PROCEDURE_LEGS + 1), too_long);
    assert_eq!(answer(20_000), too_long);
}

#[test]
fn a_procedure_with_more_branches_than_any_has_is_left_out() {
    let offered = |ways: usize| {
        let way = |index| {
            let of = ["QQAA", "E", "WIDEE1", &format!("4{index:05}"), "010"];
            leg(of, "ALFAAQQPC", "IF", &[])
        };
        let common = leg(["QQAA", "E", "WIDEE1", "5", "010"], "ALFAAQQPC", "IF", &[]);
        let own = (0..ways).map(way).chain([common]);
        let procedures = read(&records().into_iter().chain(own).collect::<Vec<_>>());
        let (heads, found) = heads(&procedures, "QQAA", usize::MAX);
        let head = heads.iter().find(|(key, ..)| key == "WIDEE1");
        let transitions = head.map(|(.., transitions)| transitions.split(' ').count());
        let is_flown = procedures.legs("QQAA", "WIDEE1", None).unwrap().is_some();
        (transitions, found.left_out, is_flown)
    };
    assert_eq!(offered(199), (Some(199), 0, true));
    assert_eq!(offered(200), (None, 1, false));
    assert_eq!(offered(40_000), (None, 1, false));
}

/// They are found by their runways, whatever their number and their order in the file.
#[test]
fn forty_thousand_localizers_are_told_in_the_order_of_their_runways() {
    let localizer = |index: usize| {
        let mut line = records().swap_remove(1);
        line.replace_range(13..17, &format!("{:04X}", 40_000 - index));
        line.replace_range(27..32, &format!("RW{:02} ", index % 36 + 1));
        line
    };
    let mut all = records();
    let first = localizer(0);
    assert!(first.contains("RW01"), "{first}");
    all.extend((0..40_000).map(localizer));
    let services = read(&all).localizers("QQAA", |all| {
        let services = all.iter().map(|one| String::from(one.service));
        services.collect::<Vec<_>>()
    });
    assert_eq!(services.len(), 40_001);
    assert_eq!(services[0], "ILS 01 0004");
    assert!(services.is_sorted());
}

#[test]
fn a_name_with_something_that_is_no_letter_is_not_read_as_no_name() {
    let text = file(&records(), "\n");
    let at = text.find("MEADO1").unwrap();
    let line = text[..at].lines().count();
    for damaged in [0xC5, 0x00] {
        let mut bytes = text.clone().into_bytes();
        bytes[at + 2] = damaged;
        let read = Procedures::read(&bytes, None);
        assert_eq!(read.err(), Some(ProcedureError::Letters { line }));
    }
}
