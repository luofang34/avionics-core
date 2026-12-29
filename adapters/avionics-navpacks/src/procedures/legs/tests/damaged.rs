// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Columns that hold something which nobody can read.

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{NavDb, NavDbError};

use crate::procedures::tests::made_up::{file, leg, records};
use crate::procedures::{LegProblem, ProcedureError, Procedures};

/// Everything a leg can have beside its fix, each at its first column.
const FULL: [(usize, &str); 13] = [
    (40, "EMF"),
    (43, "R"),
    (44, "031"),
    (50, "QQV QQ"),
    (62, "2100"),
    (70, "0800"),
    (74, "0065"),
    (78, "D "),
    (82, "B"),
    (84, "05000"),
    (89, "04000"),
    (99, "210"),
    (102, "-300"),
];

/// The legs of an approach whose one leg has the `code` and every column filled, but for `word` at
/// `column`.
fn read(code: &str, column: usize, word: &str) -> Result<(), LegProblem> {
    let more = [&FULL[..], &[(117, "-"), (column, word)]].concat();
    let mut all = records();
    all.push(leg(
        ["QQAA", "F", "L09", "L", "010"],
        "ALFAAQQPC",
        code,
        &more,
    ));
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    match procedures.legs("QQAA", "L09", None) {
        Ok(legs) => {
            assert_eq!(legs.map(|legs| legs.len()), Some(1));
            Ok(())
        }
        Err(ProcedureError::Leg { source, .. }) => Err(source),
        Err(other) => panic!("{other}"),
    }
}

#[test]
fn a_column_that_is_neither_blank_nor_readable_makes_its_leg_unreadable() {
    assert_eq!(read("CF", 0, "S"), Ok(()));
    for (column, word, what, columns) in [
        (19, "#", "kind of route", "#"),
        (40, "8", "use of its fix", "8"),
        (41, "8", "use of its fix", "8"),
        (42, "8", "use of its fix", "8"),
        (43, "X", "turn", "X"),
        (44, "0A1", "navigation performance", "0A1"),
        (44, "03 ", "navigation performance", "03"),
        (70, "08O0", "course", "08O0"),
        (70, "080 ", "course", "080"),
        (70, "-080", "course", "-080"),
        (70, "3601", "course", "3601"),
        (74, "00.5", "length", "00.5"),
        (74, "T0 0", "length", "T0 0"),
        (84, "0A000", "altitude", "0A000"),
        (84, " 5000", "altitude", " 5000"),
        (84, "FL18 ", "altitude", "FL18"),
        (84, "+5000", "altitude", "+5000"),
        (89, "0A000", "altitude", "0A000"),
        (99, "2I0", "speed", "2I0"),
        (99, " 10", "speed", " 10"),
        (102, "-3 0", "angle", "-3 0"),
        (102, "0300", "angle", "0300"),
        (117, "8", "mark of its speed", "8"),
    ] {
        let problem = LegProblem::Column {
            what,
            columns: columns.to_owned(),
        };
        assert_eq!(read("CF", column, word), Err(problem), "{column} {word:?}");
    }
    let bearing = LegProblem::Column {
        what: "bearing",
        columns: "21O0".to_owned(),
    };
    assert_eq!(read("CR", 62, "21O0"), Err(bearing));
}

/// The file has legs that turn to either side, and others whose altitude or speed is blank and its
/// mark is not.
#[test]
fn a_column_that_is_blank_or_leaves_a_choice_is_no_damage() {
    for (column, word) in [
        (40, "   "),
        (43, "E"),
        (43, " "),
        (44, "   "),
        (84, "FL180"),
        (84, "-0054"),
        (99, "   "),
        (102, "    "),
        (102, " 300"),
        (117, "@"),
    ] {
        assert_eq!(read("CF", column, word), Ok(()), "{column} {word:?}");
    }
    let mark_alone = [(82, "+"), (84, "     "), (89, "     ")];
    let mut all = records();
    let of = ["QQAA", "F", "L09", "L", "010"];
    all.push(leg(of, "ALFAAQQPC", "IF", &mark_alone));
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    let legs = procedures.legs("QQAA", "L09", None).unwrap().unwrap();
    assert_eq!(legs[0].leg.altitude, None);
}

/// The file with a course to the range QQV, whose own line has `word` at `column`.
fn by_range(column: usize, word: &str) -> Result<f64, LegProblem> {
    let mut all: Vec<String> = records();
    all[0].replace_range(column..column + word.len(), word);
    let more = [(50, "QQV QQ"), (70, "0800"), (78, "D ")];
    let of = ["QQAA", "F", "L09", "L", "010"];
    all.push(leg(of, "ALFAAQQPC", "CF", &more));
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    match procedures.legs("QQAA", "L09", None) {
        Ok(legs) => match *legs.unwrap()[0].leg.path() {
            avionics_base::legs::Path::Course { deg, .. } => Ok(deg),
            ref other => panic!("{other:?}"),
        },
        Err(ProcedureError::Leg { source, .. }) => Err(source),
        Err(other) => panic!("{other}"),
    }
}

/// The compass at the airport points a degree farther to the east than the range is set.
#[test]
fn a_range_whose_line_is_damaged_is_not_replaced_by_the_compass_or_by_its_other_antenna() {
    assert_eq!(by_range(0, "S"), Ok(89.0));
    // One without a variation has none of its own.
    assert_eq!(by_range(74, "     "), Ok(90.0));
    for (column, word) in [
        (74, "E0O90"),
        (74, "X0090"),
        (32, "N1010000OW030100000"),
        (55, "N1010000OW030100000"),
        (22, "113A0"),
    ] {
        let problem = LegProblem::Place {
            what: "station",
            ident: "QQV".to_owned(),
        };
        assert_eq!(by_range(column, word), Err(problem), "{column} {word:?}");
    }
}

/// `records` with the line of a place, which `mark` is in, changed at `column`.
fn with_place(mark: &str, column: usize, word: &str) -> Procedures {
    let all = crate::procedures::tests::made_up::damaged(mark, column, word);
    Procedures::read(file(&all, "\n").as_bytes(), None).unwrap()
}

#[test]
fn an_antenna_or_a_path_point_that_is_damaged_is_not_said_to_be_missing() {
    let near = LatLon::new(10.0, -30.0);
    let sound = with_place("IQQA1", 0, "S");
    assert!(sound.localizer("IQQA", near).unwrap().is_some());
    assert!(sound.path_point("QQAA", "R27-Y").unwrap().is_some());
    let antenna = with_place("IQQA1", 32, "N91000000W029582000");
    let unreadable = Err(NavDbError::Unreadable);
    assert_eq!(antenna.localizer("IQQA", near), unreadable);
    let unreadable = Err(NavDbError::Unreadable);
    for (mark, column, word) in [
        ("W27B", 66, "03O0"),
        ("W27B", 93, "10 75"),
        ("W27B", 108, "X"),
        ("W27B", 37, "N1060000000"),
        ("+00100", 40, "+0O100"),
    ] {
        let path = with_place(mark, column, word);
        let point = path.path_point("QQAA", "R27-Y");
        assert_eq!(point, unreadable, "{column} {word:?}");
    }
}
