// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Path points as published.

use alloc::borrow::ToOwned;
use alloc::vec::Vec;

use avionics_base::earth::LatLon;
use avionics_base::navdata::PathPoint;

use super::super::tests::LEG_TEXT;
use super::super::{Damaged, PublishedLegs};

/// The path point of the runway 01 of Wilmington, with `from` changed to `to` in its lines.
fn wilmington((from, to): (&str, &str)) -> Result<Option<PathPoint>, Damaged> {
    let text = core::str::from_utf8(LEG_TEXT).expect("it is text");
    let lines = text.lines().map(|line| {
        if line.starts_with("SUSAP KILGK6PR01") {
            assert_eq!(from.len(), to.len());
            line.replace(from, to)
        } else {
            line.to_owned()
        }
    });
    let text = lines.collect::<Vec<_>>().join("\n");
    let published = PublishedLegs::read(text.as_bytes()).expect("the excerpt is readable");
    published.path_point("KILG", "R01")
}

fn read(change: (&str, &str)) -> PathPoint {
    let point = wilmington(change).expect("it is readable");
    point.expect("it leads to the runway")
}

#[test]
fn a_path_point_has_the_threshold_the_angle_and_the_height_over_it() {
    let point = read(("", ""));
    let threshold = LatLon::new(39.669_291_8, -75.603_823_3);
    assert!(point.threshold.distance_nm(threshold) < 0.000_1);
    let course = point.threshold.course_deg(point.beyond);
    assert!((course - 5.052).abs() < 0.01, "{course}");
    let figures = [
        (point.elevation_ft, 75.13),
        (point.crossing_ft, 52.4),
        (point.angle_deg.expect("a descent"), 3.0),
        (point.half_width_ft, 349.41),
    ];
    for (read, wanted) in figures {
        assert!((read - wanted).abs() < 0.01, "{read} {wanted}");
    }
}

#[test]
fn what_a_path_point_does_not_have_is_not_made_up() {
    // Without vertical guidance its angle is nought.
    let level = read(("0300N3941", "0000N3941"));
    assert_eq!(level.angle_deg, None);
    // 52.4 metres.
    let metres = read(("000524F", "000524M"));
    assert!((metres.crossing_ft - 171.92).abs() < 0.01);
    for damaged in [
        ("+00229LPV", "      LPV"),
        ("N3940094505", "N39400945 5"),
        ("000524F", "000524X"),
        ("10650", "1O650"),
    ] {
        assert_eq!(wilmington(damaged), Err(Damaged), "{damaged:?}");
    }
}

#[test]
fn an_approach_with_a_path_point_has_the_channel_of_its_chart() {
    let channel = |lines: &str| {
        let published = PublishedLegs::read(lines.as_bytes()).expect("the excerpt is readable");
        published.satellite_channel("KILG", "R01")
    };
    let text = core::str::from_utf8(LEG_TEXT).expect("it is text");
    let known = channel(text).expect("it has one");
    assert_eq!((known.number, known.ident.as_str()), (65_815, "W01A"));
    for none in ["00000", "     "] {
        assert!(text.contains("65815"));
        assert_eq!(channel(&text.replace("65815", none)), None, "{none:?}");
    }
}
