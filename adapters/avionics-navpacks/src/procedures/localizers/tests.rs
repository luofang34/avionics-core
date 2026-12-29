// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::navdata::FrequencyUse;

use super::Localizers;
use crate::procedures::tests::made_up::record;

/// Those of QQAA that `lines` tell of: identifier and category, frequency, runway.
fn told(lines: &[[&str; 3]]) -> Vec<(String, u32, String)> {
    let lines = lines.iter().map(|[ident, frequency, runway]| {
        record(&[
            (0, "SQQQP QQAAQQI"),
            (13, *ident),
            (21, "0"),
            (22, *frequency),
            (27, *runway),
            (51, "0837"),
        ])
    });
    let lines: Vec<String> = lines.collect();
    let localizers = Localizers::of(lines.iter().map(String::as_bytes));
    assert!(localizers.lend("QQAB", |none| none.is_empty()));
    localizers.lend("QQAA", |all| {
        let each = all.iter().map(|one| {
            assert_eq!(one.usable, FrequencyUse::Navigate);
            assert!(!one.part_time);
            (one.service.to_owned(), one.khz, one.notes.join(", "))
        });
        each.collect()
    })
}

#[test]
fn a_localizer_is_named_by_what_it_is_and_its_runway() {
    let list = told(&[
        ["IQQE0", "10855", "RW27 "],
        ["IQQA1", "11030", "RW09 "],
        ["IQQB3", "11175", "RW04R"],
        ["IQQCA", "10830", "RW18 "],
        ["IQQDS", "10910", "RW36 "],
    ]);
    let own = |service: &str, khz, notes: &str| (service.to_owned(), khz, notes.to_owned());
    let course = "Course: 084\u{b0}";
    assert_eq!(
        list,
        [
            own(
                "ILS 04R",
                111_750,
                &["Identifier: IQQB", course, "Category: III"].join(", ")
            ),
            own(
                "ILS 09",
                110_300,
                &["Identifier: IQQA", course, "Category: I"].join(", ")
            ),
            own("LDA 18", 108_300, &["Identifier: IQQC", course].join(", ")),
            own("LOC 27", 108_550, &["Identifier: IQQE", course].join(", ")),
            own("SDF 36", 109_100, &["Identifier: IQQD", course].join(", ")),
        ]
    );
}

#[test]
fn of_two_that_lead_to_one_runway_neither_is_taken_for_the_other() {
    let list = told(&[
        ["IQQB1", "11175", "RW04L"],
        ["IQQA3", "11195", "RW04L"],
        ["IQQC1", "11195", "RW22R"],
    ]);
    let services: Vec<_> = list.iter().map(|(service, ..)| service.as_str()).collect();
    assert_eq!(services, ["ILS 04L IQQA", "ILS 04L IQQB", "ILS 22R"]);
}

#[test]
fn a_line_without_a_runway_or_a_frequency_is_none() {
    let lines = [
        ["IQQA1", "11030", "     "],
        ["IQQA1", "     ", "RW09 "],
        ["IQQA1", "1x030", "RW09 "],
    ];
    assert!(told(&lines).is_empty());
}
