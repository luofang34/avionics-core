// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{
    Database, Ended, Found, NavDb, NavDbError, NavPoint, NavaidKind, PointKind,
};
use flightbag_core::comms::FBCOMM01_MAGIC;
use flightbag_core::lower_hex;
use flightbag_core::waypoints::{HEADER_SIZE, SimWptIndex, V2_RECORD_STRIDE};
use sha2::{Digest as _, Sha256};

use super::{Listed, Waypoints};

pub(crate) mod made_up;

use made_up::{ENTRIES, Entry, packed};

const HERE: LatLon = LatLon::new(10.0, -30.0);
const AROUND: [LatLon; 2] = [LatLon::new(9.0, -31.0), LatLon::new(11.0, -29.0)];

type Each<'a> = &'a mut dyn FnMut(&NavPoint) -> ControlFlow<()>;

fn read(pack: &[u8]) -> Result<Waypoints, NavDbError> {
    let sum = lower_hex(&Sha256::digest(pack));
    let listed = Listed {
        sha256_hex: Some(&sum),
        effective_ymd: Some([2026, 11, 26]),
    };
    Waypoints::read(pack, &listed)
}

fn waypoints() -> Waypoints {
    read(&packed(&ENTRIES, false)).unwrap()
}

fn points(ask: impl FnOnce(Each<'_>) -> Result<Found, NavDbError>) -> (Vec<NavPoint>, Found) {
    let mut points = Vec::new();
    let found = ask(&mut |point| {
        points.push(point.clone());
        ControlFlow::Continue(())
    });
    (points, found.unwrap())
}

fn idents(ask: impl FnOnce(Each<'_>) -> Result<Found, NavDbError>) -> Vec<String> {
    let (points, _) = points(ask);
    points.iter().map(|point| point.ident.to_string()).collect()
}

fn one(waypoints: &Waypoints, ident: &str) -> NavPoint {
    let (points, _) = points(|each| waypoints.named(ident, HERE, 9, each));
    assert_eq!(points.len(), 1, "{ident}");
    points[0].clone()
}

#[test]
fn a_navaid_has_its_name_apart_from_its_frequency() {
    for older in [false, true] {
        let waypoints = read(&packed(&ENTRIES, older)).unwrap();
        for (ident, kind, name, khz) in [
            ("QAA", PointKind::Vor, "North Meadow", Some(112_350)),
            ("QAB", PointKind::Vor, "South Meadow", Some(108_200)),
            // A channel is no frequency.
            ("QAC", PointKind::Vor, "East Meadow (CH 57)", None),
            ("QAD", PointKind::Vor, "", Some(113_000)),
            ("QAE", PointKind::Ndb, "West Meadow", Some(356)),
            ("QAF", PointKind::Vor, "", None),
            // The text of these says which centre they belong to.
            ("QQAAA", PointKind::Fix, "", None),
            ("VPQQA", PointKind::VisualPoint, "", None),
        ] {
            let point = one(&waypoints, ident);
            assert_eq!(point.kind, kind, "{ident}");
            assert_eq!(point.name, name, "{ident}");
            assert_eq!(point.khz, khz, "{ident}");
            assert_eq!(point.region, "QQ", "{ident}");
        }
    }
    let at = one(&waypoints(), "QAE").at;
    assert!(at.distance_nm(LatLon::new(10.0, -30.5)) < 0.001);
}

#[test]
fn a_frequency_that_cannot_be_read_stays_in_the_name() {
    for text in [
        "Meadow (356.5 kHz)",
        "Meadow (112.3000 MHz)",
        "Meadow (112.3 M",
        "Meadow (112,3 MHz)",
        "Meadow (4294968 MHz)",
        "Meadow",
    ] {
        let entry = [("QAA", ENTRIES[0].1, text, 10.0, -30.0)];
        let point = one(&read(&packed(&entry, false)).unwrap(), "QAA");
        assert_eq!(point.name, text);
        assert_eq!(point.khz, None, "{text}");
    }
}

#[test]
fn only_the_file_that_is_listed_is_read() {
    let whole = packed(&ENTRIES, false);
    let sum = lower_hex(&Sha256::digest(&whole));
    let with = |pack: &[u8], sum: &str| {
        let effective_ymd = None;
        let listed = Listed {
            sha256_hex: Some(sum),
            effective_ymd,
        };
        Waypoints::read(pack, &listed).err()
    };
    assert_eq!(with(&whole, &sum), None);
    assert_eq!(with(&whole, &sum.to_uppercase()), None);
    let refused = Some(NavDbError::Unreadable);
    assert_eq!(with(&whole, ""), refused);
    assert_eq!(with(&whole, &sum[..63]), refused);
    // One bit of a place, which the reader of the pack would not notice.
    let mut moved = whole.clone();
    moved[16 + 12] ^= 1;
    assert_eq!(with(&moved, &sum), refused);
    assert_eq!(with(&whole[..whole.len() - 1], &sum), refused);
}

#[test]
fn a_file_whose_sum_nobody_lists_is_read_as_it_is() {
    let unlisted = Listed {
        sha256_hex: None,
        effective_ymd: None,
    };
    let mut pack = packed(&ENTRIES, false);
    let whole = Waypoints::read(&pack, &unlisted).unwrap();
    let ask = |waypoints: &Waypoints| points(|each| waypoints.named("QAA", HERE, 9, each));
    let (found, how) = ask(&whole);
    assert_eq!((found.len(), how.left_out), (1, 0));
    // An entry of a kind that the reader does not know is noticed, and which it was is not.
    pack[16 + 8] = 99;
    let (found, how) = ask(&Waypoints::read(&pack, &unlisted).unwrap());
    assert_eq!((found.len(), how.left_out), (0, 1));
}

/// The last of the texts are at the end of the file, and nothing else would tell that they are gone.
#[test]
fn a_file_that_was_cut_short_is_refused_without_a_sum() {
    let unlisted = Listed {
        sha256_hex: None,
        effective_ymd: None,
    };
    let mut without_text = ENTRIES;
    without_text[10].2 = "";
    for older in [false, true] {
        for entries in [ENTRIES, without_text] {
            let whole = packed(&entries, older);
            assert!(Waypoints::read(&whole, &unlisted).is_ok());
            for cut in [1, 5, whole.len() / 2] {
                let read = Waypoints::read(&whole[..whole.len() - cut], &unlisted);
                assert_eq!(read.err(), Some(NavDbError::Unreadable), "{cut}");
            }
        }
    }
}

/// The first entry in the place of the last, and one without a text that says it is far beyond the
/// end.
#[test]
fn the_texts_need_not_be_in_the_order_of_the_entries() {
    let mut pack = packed(&ENTRIES, false);
    let (first, rest) = pack[HEADER_SIZE..].split_at_mut(V2_RECORD_STRIDE);
    first.swap_with_slice(&mut rest[9 * V2_RECORD_STRIDE..10 * V2_RECORD_STRIDE]);
    let without_text = HEADER_SIZE + 5 * V2_RECORD_STRIDE;
    pack[without_text + 20..without_text + 24].fill(0xff);
    let waypoints = read(&pack).unwrap();
    assert_eq!(one(&waypoints, "QAA").name, "North Meadow");
    assert_eq!(one(&waypoints, "QAE").name, "West Meadow");
    assert_eq!(one(&waypoints, "QAF").name, "");
}

/// A sound table without any station, so that whether it was read shows on every computer: a
/// damaged one could claim more memory than there is.
#[test]
fn the_frequencies_behind_the_texts_are_not_read() {
    let mut pack = packed(&ENTRIES, false);
    let table: Vec<u8> = [1_u32, 0, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    pack.extend(&table);
    pack.extend((table.len() as u64).to_le_bytes());
    pack.extend(FBCOMM01_MAGIC);
    let whole = SimWptIndex::from_bytes(&pack).unwrap();
    assert!(whole.comms().is_some());
    let waypoints = read(&pack).unwrap();
    assert!(waypoints.pack.comms().is_none());
    assert_eq!(one(&waypoints, "QAA").khz, Some(112_350));
}

#[test]
fn a_listed_file_of_another_kind_or_without_content_is_refused() {
    let mut other = packed(&ENTRIES, false);
    other[0] ^= 1;
    let unknown: [Entry; 1] = [("QAA", 99, "", 10.0, -30.0)];
    for pack in [
        Vec::new(),
        other,
        packed(&[], false),
        packed(&unknown, false),
    ] {
        assert_eq!(read(&pack).err(), Some(NavDbError::Unreadable));
    }
}

#[test]
fn what_the_reader_passes_over_is_counted() {
    let mut entries = ENTRIES;
    entries[0].1 = 99;
    // Nowhere on earth.
    entries[1].3 = 95.0;
    let waypoints = read(&packed(&entries, false)).unwrap();
    let (near, found) = points(|each| waypoints.nearest(PointKind::Vor, HERE, 9, each));
    assert_eq!(near.len(), 1);
    assert_eq!(found.left_out, 2);
    let mut each = |_: &_| ControlFlow::Continue(());
    let marked = waypoints.navaid_marks(AROUND, 9, &mut each).unwrap();
    assert_eq!(marked.left_out, 1);
    let (_, whole) = points(|each| self::waypoints().nearest(PointKind::Vor, HERE, 9, each));
    assert_eq!(whole.left_out, 0);
}

#[test]
fn the_nearest_comes_first_and_a_range_has_radials() {
    let waypoints = waypoints();
    for (kind, expected) in [
        (PointKind::Vor, &["QAA", "QAB", "QAF"][..]),
        (PointKind::Ndb, &["QAE"]),
        (PointKind::Fix, &["QQAAA", "QQAAB", "QQAAB"]),
        (PointKind::VisualPoint, &["VPQQA"]),
    ] {
        let near = idents(|each| waypoints.nearest(kind, HERE, 9, each));
        assert_eq!(near, expected, "{kind:?}");
    }
    let (near, found) = points(|each| waypoints.nearest(PointKind::Vor, HERE, 1, each));
    assert_eq!(near.len(), 1);
    assert_eq!(found.ended, Ended::Limit);
    assert!(!found.covered);
    let mut each = |_: &NavPoint| ControlFlow::Continue(());
    let nowhere = LatLon::new(f64::NAN, 0.0);
    let asked = waypoints.nearest(PointKind::Vor, nowhere, 3, &mut each);
    assert_eq!(asked, Err(NavDbError::NotCovered));
}

#[test]
fn of_two_with_one_name_the_nearer_comes_first() {
    let waypoints = waypoints();
    for lon_deg in [179.0, -179.0] {
        let near = LatLon::new(-10.0, lon_deg);
        let (both, _) = points(|each| waypoints.named("QQAAB", near, 9, each));
        assert_eq!(both.len(), 2);
        assert!((both[0].at.lon_deg - lon_deg).abs() < 1.0);
    }
}

#[test]
fn points_are_found_by_a_part_of_their_names() {
    let waypoints = waypoints();
    let begun = idents(|each| waypoints.starting_with("QA", HERE, 9, each));
    assert_eq!(begun, ["QAA", "QAC", "QAD", "QAE", "QAB", "QAF"]);
    let named = idents(|each| waypoints.searching("MEADOW", false, HERE, 9, each));
    assert_eq!(named, ["QAA", "QAC", "QAE", "QAB"]);
    for no_name in ["center", "mhz", "qaf"] {
        let none = idents(|each| waypoints.searching(no_name, false, HERE, 9, each));
        assert!(none.is_empty(), "{no_name}");
    }
    let mut each = |_: &NavPoint| ControlFlow::Continue(());
    let asked = waypoints.searching("Meadow", true, HERE, 9, &mut each);
    assert_eq!(asked, Err(NavDbError::Missing));
}

#[test]
fn an_airport_is_not_among_them() {
    let waypoints = waypoints();
    let (none, found) = points(|each| waypoints.named("QQAA", HERE, 9, each));
    assert!(none.is_empty());
    assert!(!found.covered);
    // Nor is it one that could not be read.
    assert_eq!(found.left_out, 0);
    let mut each = |_: &NavPoint| ControlFlow::Continue(());
    let asked = waypoints.nearest(PointKind::Airport, HERE, 9, &mut each);
    assert_eq!(asked, Err(NavDbError::Missing));
    let asked = waypoints.within(AROUND, &[PointKind::Airport], 9, &mut each);
    assert_eq!(asked, Err(NavDbError::Missing));
    assert_eq!(
        waypoints.airport("QQAA", &mut |_| ()),
        Err(NavDbError::Missing)
    );
    assert!(waypoints.has(Database::Navigation));
    assert!(!waypoints.has(Database::Terrain));
}

#[test]
fn a_map_has_the_more_important_first() {
    let waypoints = waypoints();
    let kinds = [PointKind::VisualPoint, PointKind::Fix, PointKind::Vor];
    let there = idents(|each| waypoints.within(AROUND, &kinds, 9, each));
    assert_eq!(there, ["QAA", "QAB", "QQAAA", "VPQQA"]);
    let corners = [LatLon::new(-11.0, 179.0), LatLon::new(-9.0, -179.0)];
    let there = idents(|each| waypoints.within(corners, &[PointKind::Fix], 9, each));
    assert_eq!(there.len(), 2);
}

#[test]
fn a_map_marks_every_navaid_as_what_it_is() {
    let mut marks = Vec::new();
    let found = waypoints().navaid_marks(AROUND, 9, &mut |mark| {
        marks.push((mark.point.ident.to_string(), mark.kind));
        ControlFlow::Continue(())
    });
    assert_eq!(found.unwrap().ended, Ended::All);
    let expected = [
        ("QAA", NavaidKind::Vortac),
        ("QAB", NavaidKind::Vor),
        ("QAC", NavaidKind::Tacan),
        ("QAD", NavaidKind::Dme),
        ("QAE", NavaidKind::Ndb),
    ];
    assert_eq!(
        marks,
        expected.map(|(ident, kind)| (ident.to_string(), kind))
    );
}

#[test]
fn the_dates_are_those_of_the_list() {
    let pack = packed(&ENTRIES, false);
    let sum = lower_hex(&Sha256::digest(&pack));
    for (effective_ymd, cycle) in [
        (Some([2026, 11, 26]), "2612"),
        (Some([2026, 11, 27]), ""),
        (None, ""),
    ] {
        let listed = Listed {
            sha256_hex: Some(&sum),
            effective_ymd,
        };
        let waypoints = Waypoints::read(&pack, &listed).unwrap();
        let mut editions = Vec::new();
        let asked = waypoints.editions(&mut |edition| {
            editions.push((edition.cycle.to_string(), edition.is_undated()));
            ControlFlow::Continue(())
        });
        assert!(asked.is_ok());
        assert_eq!(editions, [(cycle.to_string(), cycle.is_empty())]);
    }
}
