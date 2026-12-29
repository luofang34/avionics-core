// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::borrow::ToOwned;

use avionics_base::earth::LatLon;

use super::{Facts, Places, position};
use crate::procedures::tests::made_up::record;

fn facts(words: &[(usize, &str)], section: [u8; 2], ident: &[u8]) -> Option<Facts> {
    let mut places = Places::default();
    let line = record(&[words, &[(0, "S"), (32, "N10100000W030100000")]].concat());
    places.take(line.as_bytes());
    places.facts(section, ident, *b"QQ", *b"QQAA").cloned()
}

#[test]
fn a_station_has_its_name_and_its_frequency() {
    let station = |khz| {
        Some(Facts {
            name: "MEADOW".to_owned(),
            khz,
            elevation_ft: None,
        })
    };
    let told = [(13, "QQV"), (19, "QQ0"), (93, "MEADOW")];
    let of = |own: &[(usize, &'static str)]| [&told, own].concat();
    let range = of(&[(4, "D"), (22, "11340")]);
    assert_eq!(facts(&range, *b"D ", b"QQV "), station(Some(113_400)));
    // A beacon's has tenths of kilohertz.
    let beacon = of(&[(4, "DB"), (22, "03620")]);
    assert_eq!(facts(&beacon, *b"DB", b"QQV "), station(Some(362)));
    let of_airport = of(&[(4, "PNQQAA"), (22, "10125")]);
    assert_eq!(facts(&of_airport, *b"PN", b"QQV "), station(Some(1_012)));
    let silent = of(&[(4, "D"), (22, "     ")]);
    assert_eq!(facts(&silent, *b"D ", b"QQV "), station(None));
}

#[test]
fn the_end_of_a_runway_has_its_elevation_and_a_fix_has_nothing() {
    let runway = [
        (4, "P QQAA"),
        (12, "G"),
        (13, "RW09"),
        (21, "0"),
        (66, "-0012"),
    ];
    let threshold = Facts {
        elevation_ft: Some(-12.0),
        ..Facts::default()
    };
    assert_eq!(facts(&runway, *b"PG", b"RW09 "), Some(threshold));
    let fix = [(4, "EA"), (13, "ALFAA"), (19, "QQ0"), (22, "11340")];
    assert_eq!(facts(&fix, *b"EA", b"ALFAA"), None);
}

#[test]
fn a_place_lies_on_the_earth() {
    let read = |columns: &str| position(columns.as_bytes(), 9);
    let at = |lat, lon| Some(LatLon::new(lat, lon));
    assert_eq!(read("N90000000E180000000"), at(90.0, 180.0));
    assert_eq!(read("S89300000W179300000"), at(-89.5, -179.5));
    assert!(read("N00595999W000595999").is_some());
    for nowhere in [
        "N90000001E000000000",
        "N00000000W180000001",
        "N99400000W030000000",
        "N10600000W030000000",
        "N10006000W030000000",
        "N10000000W030600000",
        "N10000000W030006000",
        "N10+00000W030000000",
        "N1000000 W030000000",
        "X10000000W030000000",
    ] {
        assert_eq!(read(nowhere), None, "{nowhere}");
    }
}
