// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::earth::LatLon;
use avionics_base::navdata::FinalStationKind::{Beacon, Localizer, Range};
use avionics_base::navdata::{FinalStation, FinalStationKind, NavDb, NavDbError};

use crate::procedures::Procedures;
use crate::procedures::tests::made_up::{file, leg, record, records};

const HERE: LatLon = LatLon {
    lat_deg: 10.0,
    lon_deg: -30.0,
};

type Answer = Result<Option<FinalStation>, NavDbError>;

/// The station of the approach that [`approach`] makes.
fn station(
    kind: &str,
    on_the_way: &[(usize, &str)],
    named: &[(usize, &str)],
    changed: &[[&str; 2]],
) -> Answer {
    approach(kind, on_the_way, named, changed).final_station("QQAA", "X09")
}

/// An approach X09 of QQAA of the `kind` that the letter means. Its missed approach point names
/// `named`, and all of its other fixes `on_the_way`. `changed` replaces words of the lines of the
/// stations.
fn approach(
    kind: &str,
    on_the_way: &[(usize, &str)],
    named: &[(usize, &str)],
    changed: &[[&str; 2]],
) -> Procedures {
    let of = |branch, sequence| ["QQAA", "F", "X09", branch, sequence];
    let with = |own: &[(usize, &'static str)], by: &[(usize, &str)]| -> String {
        leg(
            ["QQAA", "F", "X09", kind, "020"],
            "RW09 QQPG",
            "TF",
            &[own, by].concat(),
        )
    };
    let beacon = |section, ident, place| {
        let own = [
            (0, "SQQQ"),
            (4, section),
            (13, ident),
            (19, "QQ0"),
            (22, "03620"),
        ];
        record(&[&own[..], &[(32, place)]].concat())
    };
    let mut lines = records();
    lines.extend([
        beacon("DB", "QB", "N10050000W030050000"),
        // Two of one name: that of the airport is the other.
        beacon("DB", "QN", "N10080000W030080000"),
        beacon("PNQQAA", "QN", "N10050000W030050000"),
    ]);
    for [from, to] in changed {
        lines = lines.iter().map(|line| line.replace(from, to)).collect();
    }
    lines.extend([
        leg(of("AQQV", "010"), "QQV  QQD", "IF", on_the_way),
        leg(
            of(kind, "010"),
            "ALFAAQQPC",
            "IF",
            &[&[(42, "F")], on_the_way].concat(),
        ),
        with(&[(42, "M")], named),
        leg(
            of(kind, "030"),
            "CHARLQQPC",
            "DF",
            &[&[(41, "M")], on_the_way].concat(),
        ),
    ]);
    let lines: Vec<String> = lines;
    Procedures::read(file(&lines, "\n").as_bytes(), None).unwrap()
}

const RANGE: [(usize, &str); 2] = [(50, "QQV QQ"), (78, "D ")];
const LOCALIZER: [(usize, &str); 2] = [(50, "IQQAQQ"), (78, "PI")];

fn told(answer: Answer) -> (FinalStationKind, String, Option<u32>, String) {
    let station = answer.unwrap().unwrap();
    let at = format!("{:.3} {:.3}", station.at.lat_deg, station.at.lon_deg);
    (station.kind, format!("{}", station.ident), station.khz, at)
}

#[test]
fn an_approach_has_the_station_that_its_final_segment_names() {
    let own =
        |kind, ident: &str, khz, at: &str| (kind, String::from(ident), Some(khz), String::from(at));
    let range = own(Range, "QQV", 113_400, "10.167 -30.167");
    assert_eq!(told(station("S", &LOCALIZER, &RANGE, &[])), range);
    let localizer = own(Localizer, "IQQA", 110_300, "10.000 -29.972");
    assert_eq!(told(station("I", &RANGE, &LOCALIZER, &[])), localizer);
    for (section, ident) in [("DB", "QB  QQ"), ("PN", "QN  QQ"), ("  ", "QB  QQ")] {
        let by = [(50, ident), (78, section)];
        let beacon = own(Beacon, ident[..2].trim(), 362, "10.083 -30.083");
        assert_eq!(told(station("N", &RANGE, &by, &[])), beacon, "{section}");
    }
    // Where the final approach fix names another of its kind, the end of the course counts.
    let (first, last) = ([(50, "QN  QQ"), (78, "PN")], [(50, "QB  QQ"), (78, "DB")]);
    assert_eq!(told(station("N", &first, &last, &[])).1, "QB");
}

/// An approach by a beacon can measure its distance from a range or a localizer.
#[test]
fn the_station_is_of_the_kind_that_the_approach_is_flown_by() {
    let beacon: [(usize, &str); 2] = [(50, "QB  QQ"), (78, "DB")];
    for (kinds, own, wanted) in [
        ("BILUX", LOCALIZER, Localizer),
        ("DSV", RANGE, Range),
        ("NQ", beacon, Beacon),
    ] {
        for kind in kinds.split("").filter(|kind| !kind.is_empty()) {
            for other in [LOCALIZER, RANGE, beacon] {
                let answer = station(kind, &own, &other, &[]);
                assert_eq!(told(answer).0, wanted, "{kind} {other:?}");
                let answer = station(kind, &other, &own, &[]);
                assert_eq!(told(answer).0, wanted, "{kind} {other:?}");
                if other != own {
                    let answer = station(kind, &other, &other, &[]);
                    assert_eq!(answer, Err(NavDbError::Unreadable), "{kind} {other:?}");
                }
            }
        }
    }
}

#[test]
fn an_approach_that_names_no_station_has_none() {
    assert_eq!(station("R", &[], &[], &[]), Ok(None));
    assert_eq!(station("S", &[], &[], &[]), Ok(None));
    let procedures = Procedures::read(file(&records(), "\n").as_bytes(), None).unwrap();
    // One without a final segment, a departure, and one that there is not.
    for (airport, key) in [("QQAD", "V34"), ("QQAA", "MEADO1"), ("QQAA", "X27")] {
        assert_eq!(procedures.final_station(airport, key), Ok(None), "{key}");
    }
    assert_eq!(
        procedures.final_station("QQZZ", "I09"),
        Err(NavDbError::NotCovered)
    );
}

#[test]
fn a_station_that_cannot_be_read_is_not_said_to_be_none() {
    let unreadable = Err(NavDbError::Unreadable);
    let nowhere = [(50, "QQX QQ"), (78, "D ")];
    let of_no_kind = [(50, "QQV QQ"), (78, "ZZ")];
    assert_eq!(station("S", &[], &nowhere, &[]), unreadable);
    assert_eq!(station("S", &[], &of_no_kind, &[]), unreadable);
    for change in [["11340V", "113A0V"], ["E0090", "E0O90"]] {
        let answer = station("S", &[], &RANGE, &[change]);
        assert_eq!(answer, unreadable, "{change:?}");
    }
    let frequency = [["11030RW09", "110A0RW09"]];
    assert_eq!(station("I", &[], &LOCALIZER, &frequency), unreadable);
    // A file can have a station without a frequency.
    let silent = station("S", &[], &RANGE, &[["11340V", "     V"]]);
    assert_eq!(told(silent).2, None);
}

/// Nobody asks for it there.
#[test]
fn a_damaged_frequency_leaves_the_place_of_a_localizer() {
    let answers = |changed: &[[&str; 2]]| {
        let procedures = approach("I", &[], &LOCALIZER, changed);
        let mut legs = Vec::new();
        let found = procedures.procedure("QQAA", "X09", None, &mut |leg| legs.push(leg.clone()));
        (found, legs, procedures.localizer("IQQA", HERE))
    };
    let sound = answers(&[]);
    assert_eq!(sound.0, Ok(true));
    assert!(matches!(sound.2, Ok(Some(_))));
    assert_eq!(answers(&[["11030RW09", "110A0RW09"]]), sound);
}
