// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::legs::Path;
use avionics_base::navdata::ProcedureLeg;

use crate::procedures::Procedures;
use crate::procedures::tests::made_up::{file, leg, record, records};

/// By the range QQV, which is set 9 degrees east of true north. The compass at the airport points 10
/// degrees east of it.
const BY_RANGE: [(usize, &str); 2] = [(50, "QQV QQ"), (78, "D ")];

/// The true inbound course of the hold that ends the missed approach of an approach on the course
/// 080 to the runway, `by` a range or without one. `to_hold` is the leg before the hold, its code,
/// its fix and its course, by the range too.
fn inbound_deg(by: &[(usize, &str)], to_hold: [&str; 3], fix: &str, course: &str) -> f64 {
    let hold = [(41, "M"), (43, "R"), (70, course), (74, "T010")];
    let legs = missed(by, to_hold, leg(HOLD, fix, "HM", &hold));
    match *legs[3].leg.path() {
        Path::Hold { inbound_deg, .. } => inbound_deg,
        ref other => panic!("{other:?}"),
    }
}

/// The record that the missed approach ends with.
const HOLD: [&str; 5] = ["QQAA", "F", "V09", "S", "040"];

/// The legs of that approach, the last of them of the record `end`.
fn missed(by: &[(usize, &str)], to_hold: [&str; 3], end: String) -> Vec<ProcedureLeg> {
    missed_beside(&[], by, to_hold, end)
}

/// The same in a file that has `more` stations.
fn missed_beside(
    more: &[String],
    by: &[(usize, &str)],
    to_hold: [&str; 3],
    end: String,
) -> Vec<ProcedureLeg> {
    let of = |sequence| ["QQAA", "F", "V09", "S", sequence];
    let [code, to, course_to] = to_hold;
    let last = [by, &[(42, "M"), (70, "0800")]].concat();
    let before = match course_to {
        "" => Vec::new(),
        course => [&BY_RANGE[..], &[(70, course)]].concat(),
    };
    let mut all = [&records()[..], more].concat();
    all.extend([
        leg(of("010"), "BRAVOQQPC", "IF", &[(42, "F")]),
        leg(of("020"), "RW09 QQPG", "CF", &last),
        leg(of("030"), to, code, &before),
        end,
    ]);
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    procedures.legs("QQAA", "V09", None).unwrap().unwrap()
}

#[test]
fn a_hold_on_the_line_of_the_leg_that_comes_to_it_is_turned_like_that_leg() {
    let hold = |course| {
        let to_hold = ["CF", "ALFAAQQPC", "1400"];
        inbound_deg(&[], to_hold, "ALFAAQQPC", course)
    };
    assert_eq!(hold("1400"), 149.0);
    assert_eq!(hold("3200"), 329.0);
    assert_eq!(hold("1405"), 149.5);
    // These lie on another line, so the range says nothing of them.
    assert_eq!(hold("1406"), 150.6);
    assert_eq!(hold("1500"), 160.0);
    let elsewhere = ["CF", "CHARLQQPC", "1400"];
    assert_eq!(inbound_deg(&[], elsewhere, "ALFAAQQPC", "1400"), 150.0);
}

#[test]
fn a_hold_on_the_final_course_is_turned_like_that_course() {
    let direct = ["DF", "ALFAAQQPC", ""];
    let hold = |by, course| inbound_deg(by, direct, "ALFAAQQPC", course);
    assert_eq!(hold(&BY_RANGE, "2600"), 269.0);
    assert_eq!(hold(&BY_RANGE, "0800"), 89.0);
    assert_eq!(hold(&BY_RANGE, "1200"), 130.0);
    assert_eq!(hold(&[], "2600"), 270.0);
}

/// Published for the range, whatever station the approach is flown by, and whether or not a
/// localizer has distance equipment, which is set 11 degrees east of north here.
#[test]
fn a_hold_at_a_range_has_one_direction_on_all_approaches_by_radio() {
    let station = |section, ident, more: &[(usize, &str)]| {
        let own = [(0, "SQQQ"), (4, section), (13, ident), (19, "QQ0")];
        record(&[&own, more].concat())
    };
    let beacon = [(22, "03620"), (32, "N10050000W030050000")];
    let equipment = [
        (22, "11030"),
        (28, "I"),
        (55, "N10000000W029582000"),
        (74, "E0110"),
    ];
    let without = [station("DB", "QB", &beacon)];
    let with = [station("D ", "IQQA", &equipment), without[0].clone()];
    let hold = |more: &[String], by: &[(usize, &str)], fix, course| {
        let hold = [(41, "M"), (43, "R"), (70, course), (74, "T010")];
        let to_hold = ["DF", fix, ""];
        let legs = missed_beside(more, by, to_hold, leg(HOLD, fix, "HM", &hold));
        match *legs[3].leg.path() {
            Path::Hold { inbound_deg, .. } => inbound_deg,
            ref other => panic!("{other:?}"),
        }
    };
    let by_localizer = [(50, "IQQAQQ"), (78, "PI")];
    let by_beacon = [(50, "QB  QQ"), (78, "DB")];
    for by in [BY_RANGE, by_localizer, by_beacon] {
        for more in [&with[..], &without] {
            for (course, deg) in [("1200", 129.0), ("0800", 89.0)] {
                assert_eq!(hold(more, &by, "QQV  QQD", course), deg, "{by:?}");
            }
        }
    }
    assert_eq!(hold(&with, &[], "QQV  QQD", "1200"), 130.0);
    // Elsewhere the final course is that of the localizer.
    assert_eq!(hold(&with, &by_localizer, "ALFAAQQPC", "0800"), 91.0);
    assert_eq!(hold(&without, &by_localizer, "ALFAAQQPC", "0800"), 90.0);
}

/// Charts of approaches by radio show it too, with the same figure and the same turns.
#[test]
fn a_hold_that_ends_missed_approaches_has_one_direction_on_all_of_them() {
    let another = |airport, by: &[(usize, &str)], hold: [&str; 2]| {
        let of = |sequence| [airport, "F", "V27", "S", sequence];
        let last = [by, &[(42, "M"), (70, "2600")]].concat();
        let [side, course] = hold;
        let hold = [(41, "M"), (43, side), (70, course), (74, "T010")];
        [
            leg(of("010"), "ALFAAQQPC", "IF", &[(42, "F")]),
            leg(of("020"), "RW27 QQPG", "CF", &last),
            leg(of("030"), "QQV  QQD", "HM", &hold),
        ]
    };
    let hold = |more: &[String], code| {
        let hold = [(41, "M"), (43, "R"), (70, "1200"), (74, "T010")];
        let to_hold = ["DF", "QQV  QQD", ""];
        let legs = missed_beside(more, &[], to_hold, leg(HOLD, "QQV  QQD", code, &hold));
        match *legs[3].leg.path() {
            Path::Hold { inbound_deg, .. } => inbound_deg,
            ref other => panic!("{other:?}"),
        }
    };
    for airport in ["QQAA", "QQAD"] {
        let same = another(airport, &BY_RANGE, ["R", "1200"]);
        assert_eq!(hold(&same, "HM"), 129.0, "{airport}");
        // One that begins an approach is not of a missed approach.
        assert_eq!(hold(&same, "HF"), 130.0, "{airport}");
    }
    for others in [
        another("QQAA", &[], ["R", "1200"]),
        another("QQAA", &BY_RANGE, ["L", "1200"]),
        another("QQAA", &BY_RANGE, ["R", "1210"]),
    ] {
        assert_eq!(hold(&others, "HM"), 130.0, "{others:?}");
    }
}

/// The runway and BRAVO are on the line of the localizer, and the range QQV is far beside it.
#[test]
fn a_hold_with_the_figure_of_the_localizer_is_turned_like_the_localizer() {
    let station = |ident, more: &[(usize, &str)]| {
        let own = [(0, "SQQQD"), (13, ident), (19, "QQ0")];
        record(&[&own, more].concat())
    };
    let range = station(
        "QQW",
        &[
            (22, "11350V"),
            (32, "N10000000W030100000"),
            (55, "N10000000W030100000E0090"),
        ],
    );
    let equipment = [
        (22, "11030"),
        (28, "I"),
        (55, "N10000000W029582000"),
        (74, "E0110"),
    ];
    let with = [range.clone(), station("IQQA", &equipment)];
    let without = [range];
    let hold = |more: &[String], from_localizer, fix, course| {
        let hold = [(41, "M"), (43, "R"), (70, course), (74, "T010")];
        let by = [(50, "IQQAQQ"), (62, from_localizer), (78, "PI")];
        let legs = missed_beside(more, &by, ["DF", fix, ""], leg(HOLD, fix, "HM", &hold));
        match *legs[3].leg.path() {
            Path::Hold { inbound_deg, .. } => inbound_deg,
            ref other => panic!("{other:?}"),
        }
    };
    let on_line = "QQW  QQD";
    assert_eq!(hold(&with, "2605", on_line, "0805"), 91.5);
    assert_eq!(hold(&with, "2605", on_line, "2605"), 271.5);
    // Like the final course itself where the file has no other variation of the localizer.
    assert_eq!(hold(&without, "2605", on_line, "0805"), 90.5);
    // The figure of the range can be a whole degree too, and another figure is only its own.
    assert_eq!(hold(&with, "2600", on_line, "0800"), 89.0);
    assert_eq!(hold(&with, "2605", on_line, "0806"), 89.6);
    assert_eq!(hold(&with, "2605", "QQV  QQD", "0805"), 89.5);
}

#[test]
fn north_does_not_part_two_courses_of_one_line() {
    let hold = |to, course| {
        let to_hold = ["CF", "ALFAAQQPC", to];
        inbound_deg(&[], to_hold, "ALFAAQQPC", course)
    };
    assert_eq!(hold("3598", "0001"), 9.1);
    assert_eq!(hold("0002", "1799"), 188.9);
    // Farther apart than half a circle, and no line.
    assert_eq!(hold("0100", "2200"), 230.0);
}

/// Both lie on the line of a leg by the range. The localizer that the hold names has no variation in
/// the file, and the climb is held by the compass.
#[test]
fn only_a_hold_that_names_nothing_is_turned_like_another_leg() {
    let to_it = ["CF", "ALFAAQQPC", "0800"];
    let by_localizer = [
        (43, "R"),
        (50, "IQQAQQ"),
        (70, "0800"),
        (74, "T010"),
        (78, "PI"),
    ];
    let hold = leg(HOLD, "ALFAAQQPC", "HM", &by_localizer);
    let legs = missed(&BY_RANGE, to_it, hold);
    assert!(matches!(
        legs[3].leg.path(),
        Path::Hold {
            inbound_deg: 90.0,
            ..
        }
    ));
    let climb = leg(HOLD, "", "CA", &[(70, "0800"), (84, "00500")]);
    let legs = missed(&BY_RANGE, to_it, climb);
    assert!(matches!(legs[3].leg.path(), Path::Course { deg: 90.0, .. }));
}
