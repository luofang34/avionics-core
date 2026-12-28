// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{
    Database, Ended, Found, FrequencyUse, NavDb, NavDbError, NavPoint, PointKind, RunwayLights,
    RunwaySurface, Site, Surface,
};
use flightbag_core::AirportDatabase;
use flightbag_core::airport::AirportRecord;

use super::{Airports, told};

pub(crate) mod made_up;

use made_up::{DISPLACED_M, NORTH_MEADOW, records};

const HERE: LatLon = LatLon::new(NORTH_MEADOW.0, NORTH_MEADOW.1);
const FEET_IN_NM: f64 = 6_076.12;

type Each<'a> = &'a mut dyn FnMut(&NavPoint) -> ControlFlow<()>;

fn packed(records: Vec<AirportRecord>) -> Vec<u8> {
    AirportDatabase::from_records(records)
        .to_pack_bytes()
        .unwrap()
}

fn airports() -> Airports {
    Airports::read(&packed(records())).unwrap()
}

fn idents(ask: impl FnOnce(Each<'_>) -> Result<Found, NavDbError>) -> (Vec<String>, Found) {
    let mut idents = Vec::new();
    let found = ask(&mut |point| {
        idents.push(point.ident.to_string());
        ControlFlow::Continue(())
    });
    (idents, found.unwrap())
}

#[test]
fn an_airport_has_its_runways_with_both_ends() {
    let mut seen = false;
    let told = airports().airport("QQAA", &mut |airport| {
        seen = true;
        assert_eq!(airport.point.name, "North Meadow");
        assert_eq!(airport.city, "Sampleton");
        assert_eq!(airport.point.region, "QQ");
        assert_eq!(airport.point.elevation_ft, Some(328.1));
        assert!(airport.point.towered);
        assert!(airport.point.at.distance_nm(HERE) < 0.01);
        // Longest first.
        let lengths: Vec<_> = airport.runways.iter().map(|r| r.length_ft).collect();
        assert_eq!(lengths, [9_842.5, 3_937.0]);
        assert_eq!(airport.point.longest_runway_ft, Some(9_842.5));
        let surfaces: Vec<_> = airport.runways.iter().map(|r| r.surface).collect();
        assert_eq!(surfaces, [RunwaySurface::Hard, RunwaySurface::Turf]);
        let ends = airport.runways[0].ends.each_ref();
        assert_eq!(ends.map(|end| end.ident), ["09", "27"]);
        assert_eq!(ends.map(|end| end.course_deg), [90.0, 270.0]);
    });
    assert_eq!(told, Ok(true));
    assert!(seen);
}

#[test]
fn an_airport_abroad_has_the_country_for_a_region() {
    let mut region = String::new();
    let told = airports().airport("QQBA", &mut |airport| {
        region = airport.point.region.to_string();
    });
    assert_eq!(told, Ok(true));
    assert_eq!(region, "ZZ");
}

#[test]
fn a_displaced_threshold_lies_that_far_along_the_runway() {
    let told = airports().airport("QQAA", &mut |airport| {
        let runway = &airport.runways[0];
        let [one, other] = &runway.ends;
        let off_ft = f64::from(DISPLACED_M) / 0.3048;
        assert!(
            (one.displaced_ft - off_ft).abs() < 0.1,
            "{}",
            one.displaced_ft
        );
        assert!(other.displaced_ft.abs() < f64::EPSILON);
        let left_ft = one.threshold.distance_nm(other.threshold) * FEET_IN_NM;
        let expected_ft = runway.length_ft - off_ft;
        assert!(
            (left_ft - expected_ft).abs() < expected_ft * 0.005,
            "{left_ft} for {expected_ft}"
        );
    });
    assert_eq!(told, Ok(true));
}

#[test]
fn an_airport_that_the_pack_lacks_is_not_said_to_be_none() {
    let airports = airports();
    let asked = airports.airport("XXXX", &mut |_| ());
    assert_eq!(asked, Err(NavDbError::NotCovered));
    assert_eq!(airports.surface("XXXX"), Err(NavDbError::NotCovered));
    let (none, found) = idents(|each| airports.named("XXXX", HERE, 9, each));
    assert!(none.is_empty());
    assert!(!found.covered);
}

#[test]
fn of_several_airports_with_one_identifier_the_first_of_the_pack_is_told() {
    let mut records = records();
    let mut second = records[0].clone();
    second.name = "Another".into();
    let mut third = second.clone();
    third.name = "A third".into();
    let ident = second.ids.primary.as_str().to_string();
    let first = records[0].name.to_string();
    records.extend([second, third]);
    let airports = Airports::read(&packed(records)).unwrap();
    let mut told = String::new();
    let asked = airports.airport(&ident, &mut |airport| {
        told = airport.point.name.to_string();
    });
    assert_eq!((asked, told), (Ok(true), first));
}

#[test]
fn an_airport_with_a_name_that_does_not_fit_is_left_out() {
    let mut records = records();
    records[0].name = "x".repeat(129).into();
    let airports = Airports::read(&packed(records)).unwrap();
    let asked = airports.airport("QQAB", &mut |_| ());
    assert_eq!(asked, Err(NavDbError::Unreadable));
    let (near, _) = idents(|each| airports.nearest(PointKind::Airport, HERE, 9, each));
    assert_eq!(near.len(), 4);
    assert!(!near.contains(&"QQAB".to_string()));
}

#[test]
fn the_nearest_comes_first_and_no_more_than_asked_for() {
    let airports = airports();
    let (near, found) = idents(|each| airports.nearest(PointKind::Airport, HERE, 2, each));
    assert_eq!(near, ["QQAA", "QQAB"]);
    assert_eq!(found.ended, Ended::Limit);
    assert!(!found.covered);
    let nowhere = LatLon::new(f64::NAN, 0.0);
    let mut each = |_: &NavPoint| ControlFlow::Continue(());
    let asked = airports.nearest(PointKind::Airport, nowhere, 3, &mut each);
    assert_eq!(asked, Err(NavDbError::NotCovered));
}

#[test]
fn names_and_cities_are_searched_by_a_part_of_them() {
    let airports = airports();
    let (named, _) = idents(|each| airports.searching("meadow", false, HERE, 9, each));
    assert_eq!(named, ["QQAA", "QQAB"]);
    let (city, _) = idents(|each| airports.searching("ELSE", true, HERE, 9, each));
    assert_eq!(city.len(), 3);
    let (none, _) = idents(|each| airports.searching("meadow", true, HERE, 9, each));
    assert!(none.is_empty());
    let (begun, _) = idents(|each| airports.starting_with("QQC", HERE, 9, each));
    assert_eq!(begun.len(), 2);
    let (whole, _) = idents(|each| airports.named("QQAB", HERE, 9, each));
    assert_eq!(whole, ["QQAB"]);
}

#[test]
fn a_map_over_the_date_line_has_both_sides_and_nothing_else() {
    let airports = airports();
    let corners = [LatLon::new(-25.0, 170.0), LatLon::new(0.0, -165.0)];
    let kinds = [PointKind::Airport];
    let (mut both, found) = idents(|each| airports.within(corners, &kinds, usize::MAX, each));
    both.sort_unstable();
    assert_eq!(both, ["QQBA", "QQCA"]);
    assert_eq!(found.ended, Ended::All);
}

#[test]
fn the_airports_that_matter_most_come_first_on_a_map() {
    let airports = airports();
    let corners = [LatLon::new(9.0, -31.0), LatLon::new(11.0, -29.0)];
    let (both, _) = idents(|each| airports.within(corners, &[PointKind::Airport], 9, each));
    assert_eq!(both, ["QQAA", "QQAB"]);
}

#[test]
fn what_the_pack_has_nothing_of_is_missing() {
    let airports = airports();
    let mut each = |_: &NavPoint| ControlFlow::Continue(());
    let asked = airports.nearest(PointKind::Vor, HERE, 3, &mut each);
    assert_eq!(asked, Err(NavDbError::Missing));
    let asked = airports.within([HERE, HERE], &[PointKind::Ndb], 3, &mut each);
    assert_eq!(asked, Err(NavDbError::Missing));
    assert_eq!(airports.localizer("IQQA", HERE), Err(NavDbError::Missing));
    assert!(airports.has(Database::Navigation));
    assert!(!airports.has(Database::Obstacle));
}

#[test]
fn a_common_frequency_is_marked_with_whoever_has_it() {
    let airports = airports();
    let asked = airports.airport("QQAA", &mut |airport| {
        let told = airport.frequencies.iter();
        let told: Vec<_> = told
            .map(|f| (f.service, f.khz, f.is_common(), f.usable))
            .collect();
        assert_eq!(
            told,
            [
                ("Tower", 118_100, true, FrequencyUse::TalkAndListen),
                ("ATIS", 127_000, false, FrequencyUse::ReceiveOnly),
            ]
        );
    });
    assert_eq!(asked, Ok(true));
    // Nobody's own, so it stands for itself.
    let asked = airports.airport("QQAB", &mut |airport| {
        let called = airport.called().unwrap();
        assert_eq!((called.service, called.khz), ("Other", 122_800));
        assert!(called.is_common());
    });
    assert_eq!(asked, Ok(true));
}

#[test]
fn lights_are_told_only_where_they_are_published() {
    let airports = airports();
    for (ident, expected) in [
        ("QQAA", RunwayLights::FullTime),
        ("QQAB", RunwayLights::Piloted(122_800)),
        ("QQBA", RunwayLights::Unknown),
    ] {
        let asked = airports.airport(ident, &mut |airport| {
            assert!(
                airport.runways.iter().all(|r| r.lights == expected),
                "{ident}"
            );
        });
        assert_eq!(asked, Ok(true));
    }
}

#[test]
fn the_oldest_airport_says_how_long_the_pack_is_good() {
    let mut records = records();
    for (day, cycle) in [
        ([2026, 1, 22], "2601"),
        // No edition begins on that day.
        ([2026, 1, 23], ""),
    ] {
        records[1].effective_ymd = day;
        let airports = Airports::read(&packed(records.clone())).unwrap();
        let mut told = None;
        let asked = airports.editions(&mut |edition| {
            told = Some((edition.cycle.to_string(), edition.is_undated()));
            ControlFlow::Continue(())
        });
        assert!(asked.is_ok());
        assert_eq!(told, Some((cycle.to_string(), cycle.is_empty())));
    }
}

#[test]
fn a_pack_has_one_edition_and_says_when_it_is_undated() {
    let mut abroad = records();
    abroad.drain(..2);
    // Those abroad have older dates, which end nothing.
    for (records, cycle) in [(records(), "2612"), (abroad, "")] {
        let airports = Airports::read(&packed(records)).unwrap();
        let mut editions = Vec::new();
        let asked = airports.editions(&mut |edition| {
            editions.push((edition.cycle.to_string(), edition.is_undated()));
            ControlFlow::Continue(())
        });
        assert_eq!(asked.unwrap().ended, Ended::All);
        assert_eq!(editions, [(cycle.to_string(), cycle.is_empty())]);
    }
}

#[test]
fn a_damaged_pack_is_refused_and_so_is_an_empty_one() {
    let whole = packed(records());
    assert!(Airports::read(&whole).is_ok());
    let mut changed = whole.clone();
    let middle = changed.len() / 2;
    changed[middle] ^= 1;
    for bad in [&[], &whole[..middle], &changed, &packed(Vec::new())] {
        assert_eq!(Airports::read(bad).err(), Some(NavDbError::Unreadable));
    }
}

#[test]
fn a_pack_is_read_as_it_is() {
    let airports = airports();
    let (all, _) = idents(|each| airports.nearest(PointKind::Airport, HERE, 99, each));
    assert_eq!(all.len(), records().len());
}

#[test]
fn the_airports_within_the_program_can_be_read_and_found() {
    let airports = Airports::built_in().unwrap();
    assert!(!airports.pack.is_empty());
    for record in airports.pack.records() {
        let point = told::point(record).unwrap();
        assert!(point.at.is_on_earth(), "{}", point.ident);
        assert!(!point.ident.is_empty(), "{}", point.name);
    }
}

/// They need not stand in the pack in the order of their identifiers.
#[test]
fn every_airport_is_found_by_its_identifier() {
    let built_in = Airports::built_in().unwrap();
    for airports in [built_in, airports()] {
        let mut first = BTreeMap::new();
        for record in airports.pack.records() {
            first.entry(super::ident_of(record)).or_insert(record);
        }
        for (ident, record) in first {
            assert!(core::ptr::eq(airports.one(ident).unwrap(), record));
        }
        for none in ["", "0", "QQA", "QQAAA", "~"] {
            assert!(airports.one(none).is_err(), "{none}");
        }
    }
}

#[test]
fn an_airport_is_what_its_runways_are_made_of() {
    let airports = airports();
    for (ident, surface, site) in [
        ("QQAA", Surface::Hard, Site::Land),
        ("QQBA", Surface::Soft, Site::Land),
        ("QQCA", Surface::Soft, Site::Water),
        ("QQCB", Surface::Unknown, Site::Land),
    ] {
        assert_eq!(airports.surface(ident), Ok(Some(surface)), "{ident}");
        let asked = airports.airport(ident, &mut |airport| assert_eq!(airport.site, site));
        assert_eq!(asked, Ok(true));
    }
}
