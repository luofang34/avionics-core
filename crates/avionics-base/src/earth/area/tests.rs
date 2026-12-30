// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use super::*;

/// The corners of a square of so many degrees to each side of a middle.
const fn square(middle: [f64; 2], half: f64) -> [LatLon; 4] {
    let [lat, lon] = middle;
    [
        LatLon::new(lat - half, lon - half),
        LatLon::new(lat - half, lon + half),
        LatLon::new(lat + half, lon + half),
        LatLon::new(lat + half, lon - half),
    ]
}

/// Nautical miles in a degree of latitude.
const DEGREE: f64 = 60.040_461;

#[track_caller]
fn near(value: Option<f64>, wanted: f64) {
    let value = value.expect("a distance");
    assert!((value - wanted).abs() < 0.01, "{value} is not {wanted}");
}

#[test]
fn a_place_in_the_hole_of_an_area_is_not_in_the_area() {
    let (outer, hole) = (square([0.0, 10.0], 1.0), square([0.0, 10.0], 0.5));
    for rings in [
        [outer.as_slice(), &hole],
        [&hole, &outer],
        [&outer, &[hole[3], hole[2], hole[1], hole[0], hole[3]]],
    ] {
        let area = Area(&rings);
        assert!(!area.holds(LatLon::new(0.0, 10.0)), "in the hole");
        assert!(area.holds(LatLon::new(0.0, 10.75)));
        assert!(area.holds(LatLon::new(-0.75, 9.25)));
        assert!(!area.holds(LatLon::new(0.0, 11.25)));
        assert!(!area.holds(LatLon::new(0.0, 8.75)));
        // The edge of the hole is one too.
        near(area.edge_nm(LatLon::new(0.0, 10.0)), 0.5 * DEGREE);
        near(area.edge_nm(LatLon::new(0.0, 10.6)), 0.1 * DEGREE);
        near(area.edge_nm(LatLon::new(0.0, 11.25)), 0.25 * DEGREE);
    }
}

#[test]
fn the_nearest_edge_may_be_a_corner() {
    let outline = square([60.0, 0.0], 1.0);
    let at = LatLon::new(61.3, 1.8);
    // At this latitude a degree to the east is not half as long as one to the north.
    let east = 0.8 * DEGREE * cos(61.3_f64.to_radians());
    near(Area(&[&outline]).edge_nm(at), hypot(east, 0.3 * DEGREE));
}

#[test]
fn the_first_edge_ahead_is_the_nearest_on_the_course() {
    let outline = square([0.0, 1.5], 0.5);
    let area = Area(&[&outline]);
    let from = LatLon::new(0.0, 0.0);
    let exact = area.edge_ahead_nm(from, 90.0, 400.0).expect("a distance");
    near(Some(exact), DEGREE);
    assert_eq!(area.edge_ahead_nm(from, 90.0, exact), Some(exact));
    // Also where the far side is told last.
    let turned = [outline[2], outline[3], outline[0], outline[1]];
    near(Area(&[&turned]).edge_ahead_nm(from, 90.0, 400.0), DEGREE);
    near(area.edge_ahead_nm(from, 90.0, DEGREE + 0.01), DEGREE);
    assert_eq!(area.edge_ahead_nm(from, 90.0, DEGREE - 0.01), None);
    assert_eq!(area.edge_ahead_nm(from, 270.0, 400.0), None, "behind");
    assert_eq!(area.edge_ahead_nm(from, 60.0, 400.0), None, "beside");
    // The way out.
    near(
        area.edge_ahead_nm(LatLon::new(0.0, 1.5), 0.0, 100.0),
        0.5 * DEGREE,
    );
}

#[test]
fn no_way_out_slips_through_a_corner() {
    // Exactly through one.
    let corners = [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];
    let outline = corners.map(|[lat, lon]| LatLon::new(lat, lon));
    let area = Area(&[&outline]);
    assert!(area.holds(LatLon::new(0.2, 0.2)));
    assert!(!area.holds(LatLon::new(0.7, 0.7)));
    near(area.edge_ahead_nm(LatLon::default(), 0.0, 100.0), DEGREE);
    let from = LatLon::new(47.3, 8.1);
    let outline: std::vec::Vec<_> = (0..40)
        .map(|corner| {
            let far = if corner % 2 == 0 { 7.0 } else { 23.0 };
            from.moved(f64::from(corner) * 9.0, far)
        })
        .collect();
    let area = Area(&[&outline]);
    for corner in &outline {
        let [east, north] = {
            let narrow = cos(from.lat_deg.to_radians());
            [
                (corner.lon_deg - from.lon_deg) * narrow,
                corner.lat_deg - from.lat_deg,
            ]
        };
        let course_deg = libm::atan2(east, north).to_degrees();
        let ahead = area.edge_ahead_nm(from, course_deg, 100.0);
        near(ahead, hypot(east, north) * DEGREE);
    }
}

#[test]
fn an_area_across_the_180th_meridian_is_in_one_piece() {
    let outline = [
        LatLon::new(50.0, 178.0),
        LatLon::new(50.0, -178.0),
        LatLon::new(52.0, -178.0),
        LatLon::new(52.0, 178.0),
    ];
    let area = Area(&[&outline]);
    for lon in [178.5, 179.9, 180.0, -180.0, -179.9, -178.5] {
        assert!(area.holds(LatLon::new(51.0, lon)), "{lon}");
    }
    for lon in [177.5, -177.5, 0.0, 1.0, -1.0, 90.0] {
        assert!(!area.holds(LatLon::new(51.0, lon)), "{lon}");
    }
    let from = LatLon::new(51.0, 177.0);
    let wide = DEGREE * cos(51.0_f64.to_radians());
    near(area.edge_ahead_nm(from, 90.0, 100.0), wide);
    near(area.edge_nm(LatLon::new(51.0, -177.0)), wide);
}

#[test]
fn what_has_no_edge_or_no_number_holds_nothing() {
    let nowhere = LatLon::new(f64::NAN, f64::NAN);
    let outline = square([0.0, 0.0], 1.0);
    let broken = [nowhere; 3];
    for (rings, at) in [
        (Area(&[]), LatLon::default()),
        (Area(&[&[]]), LatLon::default()),
        (Area(&[&broken]), LatLon::default()),
        (Area(&[&outline]), nowhere),
    ] {
        assert!(!rings.holds(at));
        assert_eq!(rings.edge_nm(at), None);
        assert_eq!(rings.edge_ahead_nm(at, 90.0, 1e9), None);
    }
    // A ring that is broken takes nothing from the others.
    for rings in [[outline.as_slice(), &broken], [&broken, &outline]] {
        near(Area(&rings).edge_nm(LatLon::default()), DEGREE);
    }
    let point = [LatLon::new(0.0, 1.0)];
    near(Area(&[&point]).edge_nm(LatLon::default()), DEGREE);
}
