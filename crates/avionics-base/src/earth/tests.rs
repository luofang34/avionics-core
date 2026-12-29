// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Where a great circle leads, and where two of them meet.

use std::format;

use libm::{atan, tan};

use super::*;

/// A place and the true course that leaves it, degrees.
type Line = (LatLon, f64);

fn line(lat_deg: f64, lon_deg: f64, course_deg: f64) -> Line {
    (LatLon::new(lat_deg, lon_deg), course_deg)
}

/// Where the lines meet, which has to be the same in either order.
fn crossing(one: Line, two: Line) -> Option<LatLon> {
    let found = one.0.crossing(one.1, two.0, two.1);
    let turned = two.0.crossing(two.1, one.0, one.1);
    assert_eq!(found, turned, "the order of {one:?} and {two:?} matters");
    found
}

/// Asserts that two places are not a foot apart.
#[track_caller]
fn assert_near(found: LatLon, wanted: LatLon, what: &str) {
    let feet = found.distance_nm(wanted) * FEET_PER_NM;
    assert!(feet < 1.0, "{what}: {found:?} is {feet} ft from {wanted:?}");
}

/// Asserts that the lines meet, and that each leads there over the distance from its start.
#[track_caller]
fn assert_leads_back(one: Line, two: Line) -> LatLon {
    let place = crossing(one, two).unwrap();
    assert!(place.is_on_earth(), "{place:?}");
    for (start, course_deg) in [one, two] {
        let back = start.moved(course_deg, start.distance_nm(place));
        assert_near(back, place, &format!("from {start:?} on {course_deg}"));
    }
    place
}

/// At a pole too, where the courses count from the meridian of the place: a waypoint can be made so
/// far from one there.
#[test]
fn a_place_lies_on_the_course_that_leads_there() {
    for lat_deg in [90.0, 89.999, 60.0, 0.0, -45.0, -89.999, -90.0] {
        for course in 0..36 {
            let course_deg = f64::from(course) * 10.0;
            let start = LatLon::new(lat_deg, 20.0);
            let place = start.moved(course_deg, 30.0);
            let what = format!("from {lat_deg} on {course_deg}");
            assert!((start.distance_nm(place) - 30.0).abs() < 1e-3, "{what}");
            let off_deg = wrap_180(start.course_deg(place) - course_deg).abs();
            assert!(off_deg < 1e-3, "{what}: {off_deg} off");
        }
    }
}

#[test]
fn a_meridian_meets_the_equator_where_it_stands_on_it() {
    let place = crossing(line(0.0, -10.0, 90.0), line(20.0, 5.0, 180.0)).unwrap();
    assert_near(place, LatLon::new(0.0, 5.0), "east and south");
}

/// Two that leave the equator at 45 degrees, a quarter of the way around apart, meet midway.
#[test]
fn two_slanting_circles_meet_midway() {
    let place = crossing(line(0.0, 0.0, 45.0), line(0.0, 90.0, 315.0)).unwrap();
    let lat_deg = atan(sin(45.0_f64.to_radians())).to_degrees();
    assert_near(place, LatLon::new(lat_deg, 45.0), "midway");
}

#[test]
fn both_starts_lead_to_the_place_over_its_distance() {
    let place = assert_leads_back(line(39.0, -75.5, 47.3), line(39.4, -74.6, 291.8));
    assert!(LatLon::new(39.0, -75.5).distance_nm(place) < 60.0);
    assert_leads_back(line(-33.9, 151.2, 10.0), line(-31.0, 153.0, 250.0));
    // A course may be told beyond the full circle, or as a negative one.
    let turned = crossing(line(39.0, -75.5, 407.3), line(39.4, -74.6, -68.2)).unwrap();
    assert_near(turned, place, "the same courses");
}

#[test]
fn a_place_beyond_the_180th_meridian_has_its_own_longitude() {
    let east = assert_leads_back(line(10.0, 179.5, 80.0), line(9.0, -179.0, 350.0));
    assert!(east.lon_deg < -179.0 && east.lon_deg > -180.0, "{east:?}");
    let west = assert_leads_back(line(10.0, -179.5, 280.0), line(9.0, 179.0, 10.0));
    assert!(west.lon_deg > 179.0 && west.lon_deg < 180.0, "{west:?}");
    let on_it = crossing(line(0.0, 170.0, 90.0), line(20.0, 180.0, 180.0)).unwrap();
    assert_near(on_it, LatLon::new(0.0, 180.0), "on the meridian");
}

#[test]
fn circles_meet_at_a_pole_and_near_it() {
    let north = crossing(line(60.0, 20.0, 0.0), line(50.0, 100.0, 0.0)).unwrap();
    assert_near(north, LatLon::new(90.0, 0.0), "two meridians");
    let south = crossing(line(-60.0, 20.0, 180.0), line(10.0, -100.0, 180.0)).unwrap();
    assert_near(south, LatLon::new(-90.0, 0.0), "two meridians southward");
    let near = assert_leads_back(line(89.0, 0.0, 10.0), line(88.5, 120.0, 355.0));
    assert!(near.lat_deg > 89.5, "{near:?}");
}

/// A mile apart on the equator, and a tenth of a degree from parallel.
#[test]
fn nearly_parallel_courses_meet_far_away() {
    let mile = 1.0 / EARTH_RADIUS_NM;
    let beside = line(0.0, mile.to_degrees(), 359.9);
    let place = assert_leads_back(line(0.0, 0.0, 0.0), beside);
    // In a triangle with a right angle at the first start.
    let arc = atan(tan(89.9_f64.to_radians()) * sin(mile));
    assert_near(place, LatLon::new(arc.to_degrees(), 0.0), "far away");
}

/// A degree apart, one before the other, and a ten-thousandth of a degree from the same circle.
#[test]
fn nearly_the_same_great_circle_still_has_a_place() {
    let place = assert_leads_back(line(0.0, 0.0, 0.000_05), line(1.0, 0.0, 0.000_1));
    assert!(
        (place.lat_deg - 2.0).abs() < 0.001,
        "as far again: {place:?}"
    );
}

/// On the courses the other way about it is the place opposite that is ahead of both.
#[test]
fn of_the_two_places_the_one_ahead_of_both_is_meant() {
    let ahead = crossing(line(0.0, -10.0, 90.0), line(20.0, 5.0, 180.0)).unwrap();
    assert_near(ahead, LatLon::new(0.0, 5.0), "ahead");
    let opposite = crossing(line(0.0, -10.0, 270.0), line(20.0, 5.0, 0.0)).unwrap();
    assert_near(opposite, LatLon::new(0.0, -175.0), "opposite");
}

#[test]
fn a_place_behind_either_start_is_none() {
    assert_eq!(
        crossing(line(0.0, -10.0, 270.0), line(20.0, 5.0, 180.0)),
        None
    );
    assert_eq!(crossing(line(0.0, -10.0, 90.0), line(20.0, 5.0, 0.0)), None);
}

/// Nor is a place that is a start itself: one line passes through where the other begins.
#[test]
fn a_place_at_a_start_is_none() {
    assert_eq!(crossing(line(0.0, 0.0, 90.0), line(0.0, 5.0, 30.0)), None);
    let start = LatLon::new(39.0, -75.5);
    let from = LatLon::new(39.6, -74.0);
    let through = (from, from.course_deg(start));
    assert_eq!(crossing((start, 200.0), through), None);
}

#[test]
fn the_same_great_circle_has_no_one_place() {
    for (one, two) in [(90.0, 90.0), (90.0, 270.0), (270.0, 90.0)] {
        let found = crossing(line(0.0, 0.0, one), line(0.0, 30.0, two));
        assert_eq!(found, None, "{one} and {two} on the equator");
    }
    let (start, course_deg) = line(39.0, -75.5, 63.0);
    let further = start.moved(course_deg, 200.0);
    let toward = (further, further.course_deg(start));
    assert_eq!(crossing((start, course_deg), toward), None, "each other");
}

#[test]
fn starts_at_one_place_have_no_crossing() {
    let (lat, lon) = (39.0, -75.5);
    assert_eq!(crossing(line(lat, lon, 10.0), line(lat, lon, 100.0)), None);
    assert_eq!(crossing(line(lat, lon, 10.0), line(lat, lon, 10.0)), None);
    let one_place = (line(10.0, 180.0, 10.0), line(10.0, -180.0, 100.0));
    assert_eq!(crossing(one_place.0, one_place.1), None, "two names");
    let opposite = (line(10.0, 20.0, 10.0), line(-10.0, -160.0, 100.0));
    assert_eq!(crossing(opposite.0, opposite.1), None, "opposite");
}

#[test]
fn what_is_not_finite_meets_nothing() {
    let whole = [39.0, -75.5, 47.3];
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for place in 0..3 {
            let mut values = whole;
            values[place] = bad;
            let [lat, lon, course] = values;
            let found = crossing(line(lat, lon, course), line(39.4, -74.6, 291.8));
            assert_eq!(found, None, "{bad} as value {place}");
        }
    }
}
