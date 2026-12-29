// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The text file of procedures of airports that do not exist, in the middle of an ocean.
//!
//! QQAA has the runways 09 and 27, 18 and 36, QQAD three that lie side by side and a strip beside
//! them, and QQAE has no procedure.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Columns of a record.
const COLUMNS: usize = 132;

/// A line with `words` at their columns, counted from zero.
pub(crate) fn record(words: &[(usize, &str)]) -> String {
    let mut line = " ".repeat(COLUMNS);
    for (at, word) in words {
        line.replace_range(*at..at + word.len(), word);
    }
    line
}

/// The file with these `records`, whose lines end with `end`.
pub(crate) fn file(records: &[String], end: &str) -> String {
    file_of_cycle(records, end, "2613")
}

pub(crate) fn file_of_cycle(records: &[String], end: &str, cycle: &str) -> String {
    let count = format!("{:07}", records.len());
    let first = [
        (0, "HDR01FAACIFP18"),
        (23, "P0132"),
        (28, count.as_str()),
        (35, cycle),
    ];
    let heading = [record(&first), record(&[(0, "HDR02")])];
    let lines = heading.iter().chain(records);
    lines.flat_map(|line| [line.as_str(), end]).collect()
}

/// A place of an airport: its section, what it is called, and where it is.
fn place(airport: &str, section: &str, ident: &str, at: &str, more: &[(usize, &str)]) -> String {
    let own = [
        (0, "SQQQP"),
        (6, airport),
        (10, "QQ"),
        (12, section),
        (13, ident),
        (21, "0"),
        (32, at),
    ];
    record(&[&own, more].concat())
}

/// A fix that only procedures of QQAA know.
fn fix(ident: &str, at: &str) -> String {
    place("QQAA", "C", ident, at, &[(19, "QQ"), (21, "0")])
}

/// A leg of a procedure: `[airport, part, procedure, kind of route and branch, sequence]`, the
/// fix with its region and section, the two letters, and what stands in other columns.
pub(crate) fn leg(of: [&str; 5], fix: &str, code: &str, more: &[(usize, &str)]) -> String {
    let [airport, part, procedure, branch, sequence] = of;
    let own = [
        (0, "SQQQP"),
        (6, airport),
        (10, "QQ"),
        (12, part),
        (13, procedure),
        (19, branch),
        (26, sequence),
        (29, fix),
        (38, "0"),
        (47, code),
    ];
    record(&[&own, more].concat())
}

/// A range that all know, QQV on 113.4 megahertz.
fn range() -> String {
    record(&[
        (0, "SQQQD"),
        (13, "QQV"),
        (19, "QQ0"),
        (22, "11340V"),
        (32, "N10100000W030100000"),
        (55, "N10100000W030100000E0090"),
        (93, "MEADOW"),
    ])
}

fn places() -> Vec<String> {
    let variation = [(51, "E0100")];
    let runway = |airport, end, at| place(airport, "G", end, at, &[(66, "00100")]);
    let localizer = [(22, "11030RW09"), (51, "0800")];
    Vec::from([
        range(),
        place("QQAA", "I", "IQQA1", "N10000000W029582000", &localizer),
        place("QQAA", "A", "", "N10000000W030000000", &variation),
        place("QQAD", "A", "", "N11000000W030000000", &variation),
        place("QQAE", "A", "", "N12000000W030000000", &variation),
        runway("QQAA", "RW09", "N10000000W030000000"),
        runway("QQAA", "RW27", "N10000000W029583000"),
        runway("QQAD", "RW04L", "N11000000W030010000"),
        runway("QQAD", "RW04C", "N11000000W030003000"),
        runway("QQAD", "RW04R", "N11000000W030000000"),
        runway("QQAD", "RW04W", "N11000000W029593000"),
        fix("ALFAA", "N10000000W029500000"),
        fix("BRAVO", "N10000000W030100000"),
        fix("CHARL", "N10200000W030000000"),
        fix("DELTA", "N10400000W030000000"),
        fix("ECHOO", "N10400000W029400000"),
    ])
}

/// A departure for two runways with two transitions.
fn departure() -> Vec<String> {
    let of = |branch, sequence| ["QQAA", "D", "MEADO1", branch, sequence];
    Vec::from([
        leg(of("4RW09", "010"), "", "CA", &[(70, "0800"), (84, "00500")]),
        leg(of("4RW09", "020"), "ALFAAQQPC", "DF", &[]),
        leg(of("4RW09", "030"), "CHARLQQPC", "TF", &[]),
        leg(of("4RW27", "010"), "", "VA", &[(70, "2600"), (84, "00700")]),
        leg(of("4RW27", "020"), "BRAVOQQPC", "DF", &[]),
        leg(of("4RW27", "030"), "CHARLQQPC", "TF", &[]),
        leg(of("6DELTA", "010"), "CHARLQQPC", "IF", &[]),
        leg(of("6DELTA", "020"), "DELTAQQPC", "TF", &[(82, "+ 08000")]),
        leg(of("6ECHOO", "010"), "CHARLQQPC", "IF", &[]),
        leg(of("6ECHOO", "020"), "ECHOOQQPC", "TF", &[]),
    ])
}

/// An arrival for every runway.
fn arrival() -> Vec<String> {
    let of = |branch, sequence| ["QQAA", "E", "GREEN2", branch, sequence];
    Vec::from([
        leg(of("4DELTA", "010"), "DELTAQQPC", "IF", &[]),
        leg(of("4DELTA", "020"), "CHARLQQPC", "TF", &[]),
        leg(of("5", "010"), "CHARLQQPC", "IF", &[]),
        leg(of("5", "020"), "BRAVOQQPC", "TF", &[]),
    ])
}

/// An approach on the back of the localizer and one from the range to no runway.
fn by_radio() -> Vec<String> {
    let back = |sequence| ["QQAA", "F", "B27", "B", sequence];
    let circling = |sequence| ["QQAA", "F", "VOR-A", "S", sequence];
    let last = [(42, "M"), (70, "2600")];
    Vec::from([
        leg(back("010"), "ALFAAQQPC", "IF", &[(42, "F")]),
        leg(back("020"), "RW27 QQPG", "CF", &last),
        leg(circling("010"), "QQV  QQD", "IF", &[(42, "F")]),
        leg(circling("020"), "BRAVOQQPC", "TF", &[(42, "M")]),
    ])
}

/// An ILS and an approach by satellites with its level and its path point.
fn approaches() -> Vec<String> {
    let ils = |branch, sequence| ["QQAA", "F", "I09", branch, sequence];
    let rnav = |branch, sequence| ["QQAA", "F", "R27-Y", branch, sequence];
    let path_point = |more: &[(usize, &str)]| {
        let own = [
            (0, "SQQQP"),
            (6, "QQAA"),
            (10, "QQPR27-Y"),
            (20, "RW27"),
            (24, "0"),
        ];
        record(&[&own, more].concat())
    };
    Vec::from([
        leg(ils("ACHARL", "010"), "CHARLQQPC", "IF", &[]),
        leg(ils("ACHARL", "020"), "BRAVOQQPC", "TF", &[]),
        leg(ils("I", "010"), "BRAVOQQPC", "IF", &[(42, "F")]),
        leg(
            ils("I", "020"),
            "RW09 QQPG",
            "CF",
            &[(42, "M"), (70, "0800"), (102, "-300")],
        ),
        leg(rnav("R", "010"), "ALFAAQQPC", "IF", &[(42, "F")]),
        leg(
            rnav("R", "010"),
            "ALFAAQQPC",
            "",
            &[(38, "2W"), (40, "ALPV"), (51, "ALNAV/VNAV"), (62, "ALNAV")],
        ),
        leg(
            rnav("R", "020"),
            "RW27 QQPG",
            "TF",
            &[(42, "M"), (102, "-300")],
        ),
        path_point(&[
            (26, "1"),
            (32, "W27B"),
            (37, "N1000000000W02958300000"),
            (66, "0300"),
            (70, "N1000000000W03002000000"),
            (93, "10675"),
            (102, "000500F"),
        ]),
        path_point(&[(26, "2"), (27, "E"), (40, "+00100"), (56, "54321")]),
    ])
}

/// QQAD: a departure for all runways that lie side by side, an arrival with legs behind it that
/// are for every runway, and an approach without a final segment.
fn side_by_side() -> Vec<String> {
    let of = |part, ident, branch, sequence| ["QQAD", part, ident, branch, sequence];
    let heading = [(70, "0300"), (84, "00500")];
    let airport = "QQAD QQPA";
    let runway = "RW04LQQPG";
    Vec::from([
        leg(of("D", "PARAL3", "4RW04B", "010"), "", "VA", &heading),
        leg(of("E", "EVERY1", "5", "010"), airport, "IF", &[]),
        leg(of("E", "EVERY1", "6ALL", "010"), airport, "IF", &[]),
        leg(of("E", "EVERY1", "6ALL", "020"), runway, "TF", &[]),
        leg(of("F", "V34", "AQQV", "010"), airport, "IF", &[]),
    ])
}

/// All records of the file.
pub(crate) fn records() -> Vec<String> {
    let parts = [
        places(),
        departure(),
        arrival(),
        approaches(),
        by_radio(),
        side_by_side(),
    ];
    parts.concat()
}

/// The same with the word at `column` of the one line that has `mark` in it replaced.
pub(crate) fn damaged(mark: &str, column: usize, word: &str) -> Vec<String> {
    let mut records = records();
    let mut marked = records.iter_mut().filter(|line| line.contains(mark));
    let line = marked.next().unwrap();
    assert!(marked.next().is_none(), "{mark:?} is in several lines");
    line.replace_range(column..column + word.len(), word);
    records
}
