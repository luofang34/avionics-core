// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::earth::LatLon;
use avionics_base::memory::Ident;
use avionics_base::navdata::{Airport, FrequencyUse, NavPoint, PointKind, Site, Usage};

use super::Localizers;
use crate::procedures::tests::made_up::record;

/// The line of a localizer of QQAA: identifier and category, frequency, runway.
fn line([ident, frequency, runway]: [&str; 3]) -> String {
    record(&[
        (0, "SQQQP QQAAQQI"),
        (13, ident),
        (21, "0"),
        (22, frequency),
        (27, runway),
        (51, "0837"),
    ])
}

/// Those of QQAA that `lines` tell of.
fn told(lines: &[[&str; 3]]) -> Vec<(String, u32, String)> {
    let lines: Vec<String> = lines.iter().copied().map(line).collect();
    told_of(&lines)
}

fn told_of(lines: &[String]) -> Vec<(String, u32, String)> {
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
fn a_line_without_a_runway_or_a_frequency_is_not_told() {
    let lines = [
        ["IQQA1", "11030", "     "],
        ["IQQA1", "     ", "RW09 "],
        ["IQQA1", "1x030", "RW09 "],
    ];
    assert!(told(&lines).is_empty());
}

/// The localizer that an approach to 04L is told of `lines`, by its frequency.
fn of_approach(lines: &[String]) -> Option<u32> {
    let localizers = Localizers::of(lines.iter().map(String::as_bytes));
    let at = LatLon::new(10.0, -30.0);
    localizers.lend("QQAA", |frequencies| {
        let airport = Airport {
            point: NavPoint::new(Ident::new("QQAA").unwrap(), PointKind::Airport, at),
            city: "",
            usage: Usage::Public,
            site: Site::Land,
            fuel: None,
            fuels: &[],
            runways: &[],
            frequencies,
            time_zone: None,
        };
        let aid = airport.approach_localizer("ILS 04L", "04L");
        aid.map(|aid| aid.khz)
    })
}

#[test]
fn a_localizer_that_nobody_can_read_is_not_replaced_by_another() {
    let sound = [
        line(["IQQA3", "11195", "RW04L"]),
        line(["IQQC1", "11050", "RW22R"]),
    ];
    assert_eq!(of_approach(&sound), Some(111_950));
    for (column, word, services) in [
        (0, "S", &["ILS 04L IQQA", "ILS 04L IQQB", "ILS 22R"][..]),
        // It leads to the same runway, so only the other one there is in doubt.
        (22, "11O75", &["ILS 04L IQQA", "ILS 22R"]),
        (22, "     ", &["ILS 04L IQQA", "ILS 22R"]),
        (21, "?", &["ILS 04L IQQA", "ILS 22R"]),
        // It can lead to any.
        (27, "RWO4L", &["ILS 04L IQQA", "ILS 22R IQQC"]),
        (27, "RW+4L", &["ILS 04L IQQA", "ILS 22R IQQC"]),
        (27, "RW37L", &["ILS 04L IQQA", "ILS 22R IQQC"]),
        (27, "RW00L", &["ILS 04L IQQA", "ILS 22R IQQC"]),
        (27, "RW04X", &["ILS 04L IQQA", "ILS 22R IQQC"]),
        (27, "RW4  ", &["ILS 04L IQQA", "ILS 22R IQQC"]),
        (27, "     ", &["ILS 04L IQQA", "ILS 22R IQQC"]),
        (27, "04L  ", &["ILS 04L IQQA", "ILS 22R IQQC"]),
    ] {
        let mut other = line(["IQQB1", "11175", "RW04L"]);
        other.replace_range(column..column + word.len(), word);
        let lines = [&sound[..], &[other]].concat();
        let list = told_of(&lines);
        let told: Vec<_> = list.iter().map(|(service, ..)| service.as_str()).collect();
        assert_eq!(told, services, "{word:?}");
        assert_eq!(of_approach(&lines), None, "{word:?}");
    }
    // Its second line is none.
    let mut second = line(["IQQB1", "11175", "RW04L"]);
    second.replace_range(21..22, "2");
    assert_eq!(
        of_approach(&[&sound[..], &[second]].concat()),
        Some(111_950)
    );
}
