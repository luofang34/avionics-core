// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{
    AirspaceClass, AirspaceId, FrequencyUse, Limit, NavDb, NavDbError, PublishedLimit,
};

use super::fixtures::{Shelf, airspace_archive};
use super::{AirspaceError, Airspaces};

/// At this level a tile ends at 75.9375 degrees west and at 40.98 degrees north, so all of
/// these are cut into pieces.
const CORNERS: [f64; 4] = [40.6, -76.4, 41.2, -75.6];
const MIDDLE: LatLon = LatLon::new(40.9, -76.0);

fn shelf(part: &'static str, class: &'static str, floor: i32, top: i32) -> Shelf {
    Shelf {
        corners: CORNERS,
        hole: None,
        words: vec![
            ("airspace_key", "TST"),
            ("ident", "TST"),
            ("name", "TESTVILLE"),
            ("class", class),
            ("local_type", class),
            ("part", part),
            ("lower_datum", if floor == 0 { "sfc" } else { "msl" }),
            ("upper_datum", "msl"),
        ],
        numbers: vec![("lower_ft", floor), ("upper_ft", top)],
    }
}

fn read(shelves: &[Shelf]) -> Airspaces {
    Airspaces::read(&airspace_archive(shelves)).expect("the fixture is an archive")
}

struct OwnedSpace {
    id: AirspaceId,
    name: String,
    ident: Option<String>,
    class: AirspaceClass,
    floor: Limit,
    ceiling: Limit,
    is_inside: bool,
    edge_nm: f64,
    hours: Option<String>,
}

fn collect_near(
    spaces: &Airspaces,
    at: LatLon,
    radius_nm: f64,
    ground_ft: impl Fn(LatLon) -> Option<f64>,
) -> Vec<OwnedSpace> {
    let mut out = Vec::new();
    spaces
        .airspaces_near(at, radius_nm, ground_ft, usize::MAX, &mut |a| {
            out.push(OwnedSpace {
                id: a.id,
                name: a.name.into(),
                ident: a.ident.map(Into::into),
                class: a.class,
                floor: a.floor,
                ceiling: a.ceiling,
                is_inside: a.beside.is_inside,
                edge_nm: a.beside.edge_nm,
                hours: a.hours.map(Into::into),
            });
            ControlFlow::Continue(())
        })
        .expect("airspaces query");
    out
}

fn outline_of(spaces: &Airspaces, id: AirspaceId, coarse_nm: f64) -> Vec<Vec<LatLon>> {
    let mut rings = Vec::new();
    spaces
        .airspace_outline(id, coarse_nm, &mut |ring| {
            rings.push(ring.to_vec());
            ControlFlow::Continue(())
        })
        .expect("outline query");
    rings
}

#[test]
fn the_pieces_of_an_airspace_are_joined_to_one_outline() {
    let airspaces = read(&[shelf("full", "D", 0, 2_600)]);
    assert_eq!(airspaces.len(), 1);
    assert_eq!(airspaces.cycle(), "2611");
    let near = collect_near(&airspaces, MIDDLE, 1.0, |_| Some(0.0));
    assert_eq!(near[0].name, "TESTVILLE");
    assert_eq!(near[0].ident.as_deref(), Some("TST"));
    assert_eq!(near[0].class, AirspaceClass::D);
    assert!(near[0].is_inside);
    assert_eq!(near[0].floor.published, PublishedLimit::Surface);
    assert_eq!(near[0].ceiling.published, PublishedLimit::AboveSea(2_600.0));
    assert_eq!(near[0].ceiling.above_sea_ft, Some(2_600.0));
    assert!(!near[0].ceiling.is_worked_out());
    let rings = outline_of(&airspaces, near[0].id, 0.0);
    assert_eq!(rings.len(), 1);
    assert_eq!(rings[0].len(), 4, "{rings:?}");
    let [south, west, north, east] = CORNERS;
    for corner in &rings[0] {
        let off = |at: f64, edges: [f64; 2]| {
            edges
                .map(|edge| (at - edge).abs())
                .into_iter()
                .fold(1.0, f64::min)
        };
        assert!(off(corner.lat_deg, [south, north]) < 1e-3, "{corner:?}");
        assert!(off(corner.lon_deg, [west, east]) < 1e-3, "{corner:?}");
    }
}

#[test]
fn a_stepped_airspace_is_one_volume_for_each_floor() {
    let with_top = |mut shelf: Shelf| {
        shelf.numbers.push(("sector_upper_ft", 7_000));
        shelf.words.push(("sector_upper_datum", "msl"));
        shelf
    };
    let steps = || {
        [
            shelf("walls", "B", 0, 1_500),
            shelf("floor", "B", 1_500, 3_000),
            shelf("walls", "B", 1_500, 3_000),
            shelf("floor", "B", 3_000, 7_000),
            shelf("roof", "B", 3_000, 7_000),
        ]
    };
    let heights = |airspaces: &Airspaces| {
        let near = collect_near(airspaces, MIDDLE, 1.0, |_| Some(0.0));
        let mut out: Vec<_> = near
            .iter()
            .map(|a| (a.floor.above_sea_ft, a.ceiling.above_sea_ft))
            .collect();
        out.sort_by(|a, b| a.0.unwrap_or(0.0).total_cmp(&b.0.unwrap_or(0.0)));
        out
    };
    let expected = [
        (Some(0.0), Some(7_000.0)),
        (Some(1_500.0), Some(7_000.0)),
        (Some(3_000.0), Some(7_000.0)),
    ];
    assert_eq!(heights(&read(&steps().map(with_top))), expected);
    assert_eq!(heights(&read(&steps())), expected);
}

#[test]
fn special_use_areas_keep_their_kind() {
    let kinds = [
        ("P", AirspaceClass::Prohibited),
        ("R", AirspaceClass::Restricted),
        ("W", AirspaceClass::Warning),
        ("A", AirspaceClass::Alert),
        ("MOA", AirspaceClass::Military),
        ("NSA", AirspaceClass::Other),
    ];
    for (code, class) in kinds {
        let near = collect_near(&read(&[shelf("full", code, 0, 9_000)]), MIDDLE, 1.0, |_| {
            Some(0.0)
        });
        assert_eq!(near[0].class, class, "{code}");
    }
}

#[test]
fn the_areas_beside_the_archive_are_airspaces_like_the_others() {
    let square = "[[40.8,-76.1],[40.8,-75.9],[41.0,-75.9],[41.0,-76.1],[40.8,-76.1]]";
    let area = |name: &str, kind: &str, floor: &str, ceiling: &str| {
        format!(r#"["{name}","{kind}",{floor},{ceiling},{square}]"#)
    };
    let areas = [
        area("TEST TRSA", "TRSA", r#"[2500,"MSL"]"#, r#"[7500,"MSL"]"#),
        area("TEST MODE C", "MODE-C", r#"[0,"SFC"]"#, r#"[10000,"MSL"]"#),
        area("TEST ADIZ", "ADIZ", r#"[0,"SFC"]"#, "null"),
        area("TEST RULES", "SATA", r#"[500,"SFC"]"#, r#"[3000,"MSL"]"#),
    ];
    let file = format!(
        r#"{{"effective":"2026/12/23","areas":[{}]}}"#,
        areas.join(",")
    );
    let mut spaces = read(&[shelf("full", "D", 0, 2_600)]);
    assert_eq!(spaces.add_areas(file.as_bytes()).unwrap(), "2026/12/23");
    let near = collect_near(&spaces, MIDDLE, 1.0, |_| Some(300.0));
    let known: Vec<_> = near
        .iter()
        .map(|a| {
            (
                a.name.as_str(),
                a.class,
                a.floor.above_sea_ft,
                a.ceiling.above_sea_ft,
            )
        })
        .collect();
    assert_eq!(known.len(), 5);
    assert!(known.contains(&("TESTVILLE", AirspaceClass::D, Some(300.0), Some(2_600.0))));
    assert!(known.contains(&(
        "TEST TRSA",
        AirspaceClass::RadarService,
        Some(2_500.0),
        Some(7_500.0)
    )));
    assert!(known.contains(&(
        "TEST MODE C",
        AirspaceClass::ModeCVeil,
        Some(300.0),
        Some(10_000.0)
    )));
    assert!(known.contains(&(
        "TEST ADIZ",
        AirspaceClass::Identification,
        Some(300.0),
        None
    )));
    assert!(known.contains(&(
        "TEST RULES",
        AirspaceClass::Other,
        Some(800.0),
        Some(3_000.0)
    )));
    let refused = spaces.add_areas(b"{\"areas\":[]}");
    assert!(matches!(refused, Err(AirspaceError::Damaged { .. })));
}

#[test]
fn an_airspace_is_near_from_its_edge_not_its_middle() {
    let airspaces = read(&[shelf("full", "C", 0, 4_000)]);
    // Its south edge is 40.6 north: six nautical miles from here.
    let south = LatLon::new(40.5, -76.0);
    assert!(collect_near(&airspaces, south, 5.5, |_| Some(0.0)).is_empty());
    let found = collect_near(&airspaces, south, 6.5, |_| Some(0.0));
    assert_eq!(found.len(), 1);
    assert!(!found[0].is_inside);
    assert!((found[0].edge_nm - 6.0).abs() < 0.2, "{}", found[0].edge_nm);
    let ahead = airspaces
        .airspace_ahead_nm(found[0].id, south, 0.0, 20.0)
        .expect("ahead query")
        .expect("should hit");
    assert!((ahead - 6.0).abs() < 0.2, "{ahead}");
    assert_eq!(
        airspaces.airspace_ahead_nm(found[0].id, MIDDLE, 0.0, 20.0),
        Ok(None)
    );
}

#[test]
fn an_id_of_another_edition_is_refused() {
    let airspaces = read(&[shelf("full", "D", 0, 2_600)]);
    let stale = AirspaceId {
        edition: airspaces.edition_id().wrapping_add(99),
        number: 0,
    };
    assert_eq!(
        airspaces.airspace_ahead_nm(stale, MIDDLE, 0.0, 10.0),
        Err(NavDbError::OtherEdition)
    );
    assert_eq!(
        airspaces.airspace_outline(stale, 0.0, &mut |_| ControlFlow::Continue(())),
        Err(NavDbError::OtherEdition)
    );
    assert_eq!(
        airspaces.airspace_frequencies(stale, 10, &mut |_| ControlFlow::Continue(())),
        Err(NavDbError::OtherEdition)
    );
}

#[test]
fn a_damaged_archive_is_refused() {
    let archive = airspace_archive(&[shelf("full", "D", 0, 2_600)]);
    let half = &archive[..archive.len() / 2];
    let mut scrambled = archive.clone();
    scrambled[130..150].fill(0xff);
    for bytes in [&[][..], half, &scrambled] {
        let refused = Airspaces::read(bytes);
        assert!(matches!(refused, Err(AirspaceError::Damaged { .. })));
    }
}

#[test]
fn an_airspace_has_the_frequencies_of_who_controls_it() {
    let mut tower = shelf("full", "D", 0, 2_600);
    let published = "123.95|ATIS|WILMINGTON|;126.00|TWR|WILMINGTON|;\
                     118.35|APCH|PHILADELPHIA|LOW;285.60|APCH|PHILADELPHIA|;?|TWR|X|";
    tower.words.push(("freqs", published));
    let mut silent = shelf("full", "D", 0, 2_600);
    silent.words.push(("airspace_key", "OTHER"));
    silent.words.push(("name", "OTHER"));
    let airspaces = read(&[tower, silent]);
    let near = collect_near(&airspaces, MIDDLE, 1.0, |_| Some(0.0));
    let freqs_of = |name: &str| {
        let space = near.iter().find(|s| s.name == name).unwrap();
        let mut out = Vec::new();
        airspaces
            .airspace_frequencies(space.id, usize::MAX, &mut |f| {
                out.push((
                    String::from(f.service),
                    f.khz,
                    f.usable,
                    f.notes.iter().map(|n| String::from(*n)).collect::<Vec<_>>(),
                ));
                ControlFlow::Continue(())
            })
            .expect("frequencies query");
        out
    };
    let offered = freqs_of("TESTVILLE");
    let called: Vec<_> = offered.iter().map(|f| (f.0.as_str(), f.1)).collect();
    assert_eq!(
        called,
        [
            ("WILMINGTON ATIS", 123_950),
            ("WILMINGTON Tower", 126_000),
            ("PHILADELPHIA Approach", 118_350),
        ]
    );
    assert_eq!(offered[0].2, FrequencyUse::ReceiveOnly);
    assert_eq!(offered[1].2, FrequencyUse::TalkAndListen);
    assert_eq!(offered[2].3, ["Sector: LOW"]);
    assert!(freqs_of("OTHER").is_empty());
}

#[test]
fn a_hole_in_an_airspace_is_outside_and_kept_in_its_outline() {
    let mut donut = shelf("full", "B", 1_500, 7_000);
    donut.hole = Some([40.8, -76.1, 41.0, -75.9]);
    let airspaces = read(&[donut]);

    // MIDDLE (40.9, -76.0) sits inside the hole: 6 NM from the hole's north/south edges.
    let at_hole = collect_near(&airspaces, MIDDLE, 10.0, |_| Some(0.0));
    assert_eq!(at_hole.len(), 1);
    assert!(
        !at_hole[0].is_inside,
        "inside a hole must not count as inside"
    );
    assert!(
        at_hole[0].edge_nm > 2.0 && at_hole[0].edge_nm < 7.0,
        "{}",
        at_hole[0].edge_nm
    );

    // In the solid ring west of the hole: inside the airspace.
    let in_ring = collect_near(&airspaces, LatLon::new(40.9, -76.25), 10.0, |_| Some(0.0));
    assert_eq!(in_ring.len(), 1);
    assert!(in_ring[0].is_inside);

    // Outline yields both outer ring (CCW: positive signed area) and hole ring (CW: negative).
    let rings = outline_of(&airspaces, at_hole[0].id, 0.0);
    assert_eq!(rings.len(), 2, "expected outer ring plus hole: {rings:?}");
    let signed_area2 = |ring: &[LatLon]| -> f64 {
        let len = ring.len();
        (0..len)
            .map(|i| {
                let a = ring[i];
                let b = ring[(i + 1) % len];
                a.lon_deg * b.lat_deg - b.lon_deg * a.lat_deg
            })
            .sum()
    };
    assert!(signed_area2(&rings[0]) > 0.0, "outer ring must be CCW");
    assert!(signed_area2(&rings[1]) < 0.0, "hole ring must be CW");
}

#[test]
fn agl_and_surface_limits_use_actual_terrain_and_stay_unknown_without_it() {
    let mut low = shelf("full", "MOA", 500, 1_500);
    low.words.push(("lower_datum", "agl"));
    low.words.push(("upper_datum", "agl"));
    let sfc = shelf("full", "D", 0, 2_600);

    // Terrain slopes sharply west-to-east so mean corner (~-76.0) differs from query point (-76.3).
    let query = LatLon::new(40.9, -76.3);
    let sloped = |at: LatLon| {
        if at.lon_deg < -76.2 {
            Some(2_400.0)
        } else {
            Some(400.0)
        }
    };
    let spaces = read(&[low]);
    let near = collect_near(&spaces, query, 1.0, sloped);
    assert_eq!(near[0].floor.published, PublishedLimit::AboveGround(500.0));
    assert_eq!(near[0].floor.above_sea_ft, Some(2_900.0));
    assert_eq!(near[0].ceiling.above_sea_ft, Some(3_900.0));
    assert!(near[0].floor.is_worked_out());

    // When terrain is unknown, AGL must stay None rather than pretending sea level.
    let unknown = collect_near(&spaces, query, 1.0, |_| None);
    assert_eq!(unknown[0].floor.above_sea_ft, None);
    assert_eq!(unknown[0].ceiling.above_sea_ft, None);

    // Surface floor uses terrain height when known and None when unknown.
    let d_spaces = read(&[sfc]);
    let known_sfc = collect_near(&d_spaces, query, 1.0, |_| Some(1_200.0));
    assert_eq!(known_sfc[0].floor.published, PublishedLimit::Surface);
    assert_eq!(known_sfc[0].floor.above_sea_ft, Some(1_200.0));
    assert!(known_sfc[0].floor.is_worked_out());
    let unknown_sfc = collect_near(&d_spaces, query, 1.0, |_| None);
    assert_eq!(unknown_sfc[0].floor.above_sea_ft, None);
}

#[test]
fn operating_hours_are_preserved_when_published() {
    let mut restricted = shelf("full", "R", 0, 10_000);
    restricted
        .words
        .push(("hours", "  MON-FRI 0700-1700 LOCAL  "));
    let mut blank = shelf("full", "D", 0, 2_600);
    blank.words.push(("airspace_key", "OTHER"));
    blank.words.push(("name", "OTHER"));
    blank.words.push(("hours", "   "));
    let spaces = read(&[restricted, blank]);
    let near = collect_near(&spaces, MIDDLE, 1.0, |_| Some(0.0));
    let hours_of = |name: &str| {
        near.iter()
            .find(|s| s.name == name)
            .and_then(|s| s.hours.as_deref())
    };
    assert_eq!(hours_of("TESTVILLE"), Some("MON-FRI 0700-1700 LOCAL"));
    assert_eq!(hours_of("OTHER"), None);
}

#[test]
fn class_e_airspaces_above_the_surface_are_kept() {
    let mut e_700 = shelf("full", "E", 700, 18_000);
    e_700.words.push(("airspace_key", "E700"));
    e_700.words.push(("lower_datum", "agl"));
    let mut e_1200 = shelf("full", "E", 1_200, 18_000);
    e_1200.words.push(("airspace_key", "E1200"));
    e_1200.words.push(("lower_datum", "agl"));
    let e_sfc = shelf("full", "E", 0, 2_600);
    let spaces = read(&[e_sfc, e_700, e_1200]);
    let near = collect_near(&spaces, MIDDLE, 1.0, |_| Some(100.0));
    let mut floors: Vec<_> = near
        .iter()
        .map(|a| (a.class, a.floor.published, a.floor.above_sea_ft))
        .collect();
    floors.sort_by(|a, b| a.2.unwrap_or(0.0).total_cmp(&b.2.unwrap_or(0.0)));
    assert_eq!(
        floors,
        [
            (AirspaceClass::E, PublishedLimit::Surface, Some(100.0)),
            (
                AirspaceClass::E,
                PublishedLimit::AboveGround(700.0),
                Some(800.0)
            ),
            (
                AirspaceClass::E,
                PublishedLimit::AboveGround(1_200.0),
                Some(1_300.0)
            ),
        ]
    );
}

#[test]
fn an_unknown_area_type_does_not_fail_the_whole_file() {
    let square = "[[40.8,-76.1],[40.8,-75.9],[41.0,-75.9],[41.0,-76.1],[40.8,-76.1]]";
    let file = format!(
        r#"{{"effective":"2026/12/23","areas":[
            ["KNOWN TRSA","TRSA",[2500,"MSL"],[7500,"MSL"],{square}],
            ["NEW AREA","FUTURE-TYPE",[1000,"MSL"],[4000,"MSL"],{square}]
        ]}}"#
    );
    let mut spaces = Airspaces::default();
    let effective = spaces
        .add_areas(file.as_bytes())
        .expect("unknown area type must not fail the whole file");
    assert_eq!(effective, "2026/12/23");
    let near = collect_near(&spaces, MIDDLE, 1.0, |_| Some(0.0));
    let mut found: Vec<_> = near.iter().map(|a| (a.name.as_str(), a.class)).collect();
    found.sort_by_key(|(name, _)| *name);
    assert_eq!(
        found,
        [
            ("KNOWN TRSA", AirspaceClass::RadarService),
            ("NEW AREA", AirspaceClass::Other),
        ]
    );
}
