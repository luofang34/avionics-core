// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::vec::Vec;

use avionics_base::legs::{By, Code, End, Path};
use avionics_base::navdata::AltitudeLimit;

use super::{LegProblem, altitude};
use crate::procedures::Procedures;
use crate::procedures::tests::made_up::{file, leg, record, records};

#[test]
fn the_mark_of_an_altitude_says_whether_it_is_a_minimum() {
    let told = |mark: &str, second: &str| {
        let words = [(82, mark), (84, "09000"), (89, second)];
        altitude(record(&words).as_bytes())
    };
    for mark in ["+", "H", "J", "V"] {
        let minimum = Some(AltitudeLimit::AtOrAbove(9_000.0));
        assert_eq!(told(mark, "08000"), Ok(minimum), "{mark}");
    }
    for mark in ["-", "Y"] {
        let maximum = Some(AltitudeLimit::AtOrBelow(9_000.0));
        assert_eq!(told(mark, "     "), Ok(maximum), "{mark}");
    }
    for mark in [" ", "@", "G", "I", "X"] {
        let exact = Some(AltitudeLimit::At(9_000.0));
        assert_eq!(told(mark, "08000"), Ok(exact), "{mark}");
    }
    let between = Some(AltitudeLimit::Between(8_000.0, 9_000.0));
    assert_eq!(told("B", "08000"), Ok(between));
    for (mark, second) in [("B", "     "), ("Z", "08000")] {
        let mark_read = mark.chars().next().unwrap();
        assert_eq!(
            told(mark, second),
            Err(LegProblem::Altitude { mark: mark_read })
        );
    }
}

#[test]
fn a_flight_level_is_told_as_its_feet() {
    let told = |mark: &str, second: &str| {
        let words = [(82, mark), (84, "FL240"), (89, second)];
        altitude(record(&words).as_bytes())
    };
    assert_eq!(told(" ", "     "), Ok(Some(AltitudeLimit::At(24_000.0))));
    let between = Some(AltitudeLimit::Between(17_000.0, 24_000.0));
    assert_eq!(told("B", "17000"), Ok(between));
}

/// Of the two arrivals one names the airport with its last leg, the other the fix before it.
#[test]
fn a_heading_leads_to_no_fix() {
    let of = |name, sequence| ["QQAA", "E", name, "2", sequence];
    let vectors = [(70, "1021")];
    let mut all = records();
    all.extend([
        leg(of("VECTO1", "010"), "ALFAAQQPC", "IF", &[]),
        leg(of("VECTO1", "020"), "QQAA QQPA", "VM", &vectors),
        leg(of("VECTO2", "010"), "ALFAAQQPC", "IF", &[]),
        leg(of("VECTO2", "020"), "ALFAAQQPC", "VM", &vectors),
    ]);
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    for name in ["VECTO1", "VECTO2"] {
        let legs = procedures.legs("QQAA", name, None).unwrap().unwrap();
        assert_eq!(legs.len(), 2);
        assert_eq!(legs[1].leg.code(), Code::Vm);
        assert_eq!((&legs[1].point, legs[1].leg.fix()), (&None, None));
    }
}

/// The range is set 9 degrees east of true north, and at the airport the compass points 10 degrees
/// east of it.
#[test]
fn a_heading_is_flown_by_the_compass_until_the_radial_of_a_station() {
    let of = |sequence| ["QQAA", "D", "RADIA1", "1RW09", sequence];
    let by_range = [(50, "QQV QQ"), (78, "D ")];
    let to_radial = [&by_range[..], &[(62, "2100"), (70, "0600")]].concat();
    let to_range = [&by_range[..], &[(70, "0600")]].concat();
    let mut all = records();
    all.extend([
        leg(of("010"), "", "VR", &to_radial),
        leg(of("020"), "QQV  QQD", "CF", &to_range),
    ]);
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    let legs = procedures.legs("QQAA", "RADIA1.RW09", None).unwrap();
    let [heading, course] = &legs.unwrap()[..] else {
        panic!("there are two legs");
    };
    assert_eq!(*heading.leg.path(), Path::Heading { deg: 70.0 });
    let End::Radial { deg, .. } = *heading.leg.end() else {
        panic!("a radial ends it");
    };
    assert!((deg - 219.0).abs() < 1e-9, "{deg}");
    let by = By::To;
    assert_eq!(*course.leg.path(), Path::Course { deg: 69.0, by });
}

#[test]
fn an_altitude_to_cross_on_the_final_approach_is_no_minimum() {
    let of = |sequence| ["QQAA", "F", "L09", "L", sequence];
    let limit = |mark, feet, role| [(42, role), (82, mark), (84, feet)];
    let approach = [
        leg(of("010"), "ALFAAQQPC", "IF", &limit("+", "03000", "I")),
        leg(of("020"), "BRAVOQQPC", "TF", &limit(" ", "02000", "F")),
        leg(of("030"), "RW09 QQPG", "TF", &limit("-", "00150", "M")),
    ];
    let mut all = records();
    all.extend(approach);
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    let legs = procedures.legs("QQAA", "L09", None).unwrap().unwrap();
    let limits: Vec<_> = legs.iter().filter_map(|leg| leg.leg.altitude).collect();
    assert_eq!(
        limits,
        [
            AltitudeLimit::AtOrAbove(3_000.0),
            AltitudeLimit::At(2_000.0),
            AltitudeLimit::AtOrBelow(150.0),
        ]
    );
}

/// Its bearings are measured at the one, its distances at the other, a mile to the north.
#[test]
fn a_station_with_two_antennas_has_its_bearings_from_one_and_its_distances_from_the_other() {
    let station = record(&[
        (0, "SQQQD"),
        (13, "QQW"),
        (19, "QQ0"),
        (22, "11340V"),
        (32, "N10100000W030100000"),
        (55, "N10110000W030100000E0090"),
    ]);
    let of = |sequence| ["QQAA", "D", "ANTEN1", "1RW09", sequence];
    let by = [(50, "QQW QQ"), (78, "D "), (70, "0600")];
    let mut all = records();
    all.extend([
        station,
        leg(of("010"), "", "VR", &[&by[..], &[(62, "2100")]].concat()),
        leg(of("020"), "", "CR", &[&by[..], &[(62, "2100")]].concat()),
        leg(of("030"), "", "VD", &[&by[..], &[(74, "0050")]].concat()),
        leg(of("040"), "", "CD", &[&by[..], &[(74, "0050")]].concat()),
    ]);
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    let legs = procedures.legs("QQAA", "ANTEN1.RW09", None).unwrap();
    let north_min = legs.unwrap().into_iter().map(|to| match *to.leg.end() {
        End::Radial { station, .. } | End::Distance { station, .. } => {
            ((station.lat_deg - 10.0) * 60.0).round()
        }
        ref other => panic!("{other:?}"),
    });
    assert_eq!(north_min.collect::<Vec<_>>(), [10.0, 10.0, 11.0, 11.0]);
}
