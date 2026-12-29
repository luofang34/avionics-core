// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Procedures as published, leg by leg.

mod damaged;
mod flown;
mod minimums;
mod phases;
mod radio_aids;
mod whole_file;

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::earth::wrap_180;
use avionics_base::legs::{About, By, End, Leg, Length, Path, Side, SpeedKind};
use avionics_base::navdata::{AltitudeLimit, FixRole, PointKind, ProcedureKind};

use super::coding::LegProblem;
use super::{PublishedLegs, Route};
use crate::procedures::error::ProcedureError;

use ProcedureKind::{Approach, Arrival, Departure};

/// Lines of `FAACIFP18`, cycle 2612, with every place they name.
///
/// Wilmington's ILS 01 holds in place of a procedure turn, and its RNAV 01 has a service
/// level. Lancaster's VOR/DME 08 has arcs, Reedsville's LOC 06 a procedure turn, Trenton's
/// RNAV (RNP) Y 24 radius legs. At Charleston's VOR/DME 21, Duluth's ILS 09 and Helena's
/// ILS Y 27 aircraft turn back at a station that is not on the final segment by that name.
/// Millville's LEEAH SIX is a departure, Philadelphia's BOJID FOUR an arrival. The first leg
/// of Santa Ana's MUSEL EIGHT passes over the localizer that ends it. In the missed approaches
/// of Medford's ILS 14 and Baltimore's ILS 15L a heading leads past the line it is to meet.
/// These three are of cycle 2613.
pub(super) const LEG_TEXT: &[u8] = include_bytes!("tests/faacifp18_excerpt.txt");

fn published() -> PublishedLegs {
    PublishedLegs::read(LEG_TEXT).expect("the excerpt is readable")
}

fn legs(airport: &str, kind: ProcedureKind, ident: &str, route: Route<'_>) -> Vec<Leg> {
    let read = published().of(airport, kind, ident, route);
    let read = read.expect("each leg is readable").into_iter();
    read.map(|published| published.leg).collect()
}

fn from(transition: &str) -> Route<'_> {
    Route {
        transition: Some(transition),
        runway: None,
    }
}

/// The letters of each leg with its fix, `VI` where it has none.
fn told(legs: &[Leg]) -> Vec<String> {
    let name = |leg: &Leg| {
        let fix = leg.fix().map(|fix| format!(" {}", fix.ident));
        format!("{}{}", leg.code().letters(), fix.unwrap_or_default())
    };
    legs.iter().map(name).collect()
}

fn near(a_deg: f64, b_deg: f64) -> bool {
    wrap_180(a_deg - b_deg).abs() < 0.05
}

#[test]
fn the_kind_of_a_fix_is_that_of_the_section_it_is_in() {
    let read = published().of("KHLN", Approach, "I27-Y", from("HLN"));
    let read = read.expect("each leg is readable");
    let kind = |ident: &str| {
        let mut kinds = read.iter().filter_map(|to| Some((to.leg.fix()?, to.kind)));
        kinds.find_map(|(fix, kind)| (fix.ident == ident).then_some(kind))
    };
    assert_eq!(kind("HLN"), Some(PointKind::Vor));
    assert_eq!(kind("HAU"), Some(PointKind::Ndb));
    assert_eq!(kind("RW27"), Some(PointKind::Runway));
    assert_eq!(kind("WOKEN"), Some(PointKind::Fix));
}

#[test]
fn a_hold_in_place_of_a_procedure_turn_leads_to_the_fix_behind_it() {
    let legs = legs("KILG", Approach, "I01", from("BAINS"));
    assert_eq!(
        told(&legs),
        [
            "IF BAINS", "TF HADIN", "HF HADIN", "CF RW01", "CA", "DF HADIN", "HM HADIN"
        ]
    );
    assert!(legs[1].overfly);
    let Path::Hold {
        inbound_deg,
        turn,
        length,
    } = *legs[2].path()
    else {
        panic!("not a hold: {:?}", legs[2]);
    };
    // Published as 15.1 degrees magnetic; the airport's variation is 10 degrees west.
    assert!(near(inbound_deg, 5.1), "{inbound_deg}");
    assert_eq!((turn, length), (Side::Left, Length::Time(60.0)));
    assert_eq!(*legs[2].end(), End::Fix);
    assert_eq!(
        legs.iter().map(|leg| leg.role).collect::<Vec<_>>(),
        [
            FixRole::Initial,
            FixRole::Enroute,
            FixRole::Final,
            FixRole::MissedApproachPoint,
            FixRole::Missed,
            FixRole::Missed,
            FixRole::Missed,
        ]
    );
    // The hold takes the altitude the final segment gives the same fix.
    assert_eq!(legs[2].altitude, Some(AltitudeLimit::AtOrAbove(1_900.0)));
    assert_eq!(legs[3].angle_deg, Some(-3.0));
    assert!(legs[3].overfly);
    assert_eq!(*legs[4].end(), End::Altitude(900.0));
    assert_eq!(legs[4].altitude, None);
    assert_eq!(*legs[6].end(), End::Crew);
}

#[test]
fn a_heading_meets_the_line_of_the_leg_behind_it() {
    let legs = legs("KILG", Approach, "I01", from("BLARE"));
    assert_eq!(
        told(&legs)[..5],
        ["IF BLARE", "VI", "CF ZEMAR", "CF HADIN", "CF RW01"]
    );
    let Path::Heading { deg } = *legs[1].path() else {
        panic!("not a heading: {:?}", legs[1]);
    };
    // Published as 300 degrees magnetic.
    assert!(near(deg, 290.0), "{deg}");
    assert_eq!(*legs[1].end(), End::NextLeg);
}

#[test]
fn a_final_segment_alone_begins_at_its_first_fix() {
    let legs = legs("KILG", Approach, "I01", Route::default());
    assert_eq!(told(&legs)[..3], ["IF ZEMAR", "CF HADIN", "CF RW01"]);
}

#[test]
fn an_arc_goes_round_its_station_to_the_final_course() {
    for (transition, side, begins) in [
        ("WILEN", Side::Left, "IF WILEN"),
        ("LRP", Side::Right, "IF LRP"),
    ] {
        let legs = legs("KLNS", Approach, "D08", from(transition));
        let told = told(&legs);
        let at = told
            .iter()
            .position(|leg| leg == "AF VADUC")
            .expect("an arc");
        assert_eq!(told[0], begins);
        assert_eq!(
            told[at + 1..],
            ["CF NUNCE", "CF TOBUY", "CA", "CF KUPPS", "HM KUPPS"]
        );
        let Path::Arc {
            about,
            centre,
            turn,
        } = *legs[at].path()
        else {
            panic!("not an arc: {:?}", legs[at]);
        };
        assert_eq!((about, turn), (About::Station, side));
        // Published as the 11.0 mile arc of Lancaster.
        let radius = centre.distance_nm(legs[at].fix().expect("a fix").at);
        assert!((radius - 11.0).abs() < 0.05, "{radius}");
    }
}

#[test]
fn a_procedure_turn_comes_back_to_its_fix() {
    let legs = legs("KRVL", Approach, "L06", from("PSB"));
    assert_eq!(
        told(&legs),
        [
            "IF PSB", "TF OTUCA", "PI OTUCA", "CF OTUCA", "CF RW06", "CA", "VI", "CF HERDA",
            "HM HERDA"
        ]
    );
    let Path::Reversal {
        barb_deg,
        turn,
        within_nm,
    } = *legs[2].path()
    else {
        panic!("not a procedure turn: {:?}", legs[2]);
    };
    assert_eq!((turn, within_nm), (Side::Right, 10.0));
    let Path::Course { deg, by: By::To } = *legs[3].path() else {
        panic!("not a course: {:?}", legs[3]);
    };
    // Published as 193.8 and 59.0 degrees magnetic: out on the final course, then 45 degrees
    // to the left, and round to the right.
    assert!(near(barb_deg, 183.8), "{barb_deg}");
    assert!(near(deg, 49.0), "{deg}");
    assert_eq!(legs[3].role, FixRole::Final);
}

/// The letters, the fix and the role of the legs of an approach up to its missed approach.
fn joined(airport: &str, ident: &str, transition: &str) -> Vec<(String, FixRole)> {
    let legs = legs(airport, Approach, ident, from(transition));
    let roles = legs.iter().map(|leg| leg.role);
    let told = told(&legs).into_iter().zip(roles);
    told.take_while(|(_, role)| *role != FixRole::Missed)
        .collect()
}

#[test]
fn a_procedure_turn_at_a_station_beside_the_runway_leads_to_the_final_approach_fix() {
    // The outer fix of the final segment, 10 miles out, is for aircraft on vectors.
    assert_eq!(
        joined("KCHS", "D21", "CHS"),
        [
            ("PI CHS".to_owned(), FixRole::Initial),
            ("CF ANGIE".to_owned(), FixRole::Final),
            ("CF NASPE".to_owned(), FixRole::MissedApproachPoint),
        ]
    );
}

#[test]
fn a_hold_over_the_final_approach_fix_leads_down_the_final_approach() {
    // The beacon of the hold and the final approach fix are one place with two names.
    assert_eq!(
        joined("KDLH", "I09", "DLH"),
        [
            ("IF DLH".to_owned(), FixRole::Initial),
            ("TF DL".to_owned(), FixRole::Enroute),
            ("HF DL".to_owned(), FixRole::Final),
            ("CF RW09".to_owned(), FixRole::MissedApproachPoint),
        ]
    );
    // The station of the hold lies behind the final approach fix, which is not gone back to.
    assert_eq!(
        joined("KHLN", "I27-Y", "SWEDD"),
        [
            ("IF SWEDD".to_owned(), FixRole::Initial),
            ("TF HAU".to_owned(), FixRole::Enroute),
            ("HF HAU".to_owned(), FixRole::Final),
            ("CF RW27".to_owned(), FixRole::MissedApproachPoint),
        ]
    );
}

#[test]
fn radius_legs_go_round_centres_of_their_own() {
    let legs = legs("KTTN", Approach, "H24-Y", from("HAMMA"));
    assert_eq!(
        told(&legs),
        [
            "IF HAMMA", "TF CAXES", "RF JORUT", "RF FEMVU", "TF RW24", "TF ZUBAX", "HM ZUBAX"
        ]
    );
    for (index, published_nm) in [(2, 2.6), (3, 2.67)] {
        let Path::Arc {
            about,
            centre,
            turn,
        } = *legs[index].path()
        else {
            panic!("not an arc: {:?}", legs[index]);
        };
        assert_eq!((about, turn), (About::Point, Side::Left));
        for leg in [index - 1, index] {
            let radius = centre.distance_nm(legs[leg].fix().expect("a fix").at);
            assert!((radius - published_nm).abs() < 0.01, "{radius}");
        }
    }
    let speed = legs[1].speed.expect("a speed");
    assert_eq!((speed.kt, speed.kind), (210.0, SpeedKind::AtOrBelow));
    assert_eq!(legs[2].rnp_nm, Some(1.0));
    assert_eq!(legs[3].rnp_nm, Some(0.3));
    assert_eq!(legs[2].role, FixRole::Final);
    let Path::Hold { length, .. } = *legs[6].path() else {
        panic!("not a hold: {:?}", legs[6]);
    };
    assert_eq!(length, Length::Distance(4.0));
}

#[test]
fn a_departure_is_flown_from_its_runway_to_its_transition() {
    let route = |runway| Route {
        runway: Some(runway),
        transition: Some("ENO"),
    };
    let from_28 = legs("KMIV", Departure, "LEEAH6", route("RW28"));
    assert_eq!(told(&from_28), ["VA", "VI", "CF LEEAH", "TF ENO"]);
    assert_eq!(*from_28[0].end(), End::Altitude(485.0));
    assert_eq!(from_28[1].turn, Some(Side::Right));
    assert_eq!(from_28[2].altitude, Some(AltitudeLimit::AtOrAbove(1_800.0)));
    let from_10 = legs("KMIV", Departure, "LEEAH6", route("RW10"));
    assert_eq!(told(&from_10), ["VI", "CF LEEAH", "TF ENO"]);
    // The course is counted from the zero bearing of the station it is flown by, which is a
    // degree off the magnetic north of the airport.
    let Path::Course { deg, .. } = *from_10[1].path() else {
        panic!("not a course: {:?}", from_10[1]);
    };
    assert!(near(deg, 154.0 + variation("D ", "OOD")), "{deg}");
    assert!(!near(deg, 154.0 + variation("PA", "KMIV")), "{deg}");
}

#[test]
fn a_localizers_distance_counts_on_the_way_out() {
    let route = Route {
        runway: Some("RW20R"),
        transition: None,
    };
    let first = legs("KSNA", Departure, "MUSEL8", route).swap_remove(0);
    let End::Distance {
        station,
        nm,
        outbound,
    } = *first.end()
    else {
        panic!("not a distance: {first:?}");
    };
    // The runway begins farther than that from the localizer behind its other end, and the
    // chart turns the aircraft there.
    let runway = published()
        .places
        .fix(*b"PG", b"RW20R", *b"K2", *b"KSNA")
        .expect("a runway");
    assert!(station.distance_nm(runway) > nm);
    assert!(outbound && nm == 1.0);
}

/// The variation written in the line of a station or an airport.
fn variation(section: &str, ident: &str) -> f64 {
    let text = core::str::from_utf8(LEG_TEXT).expect("it is text");
    let line = text
        .lines()
        .find(|line| match section {
            "D " => &line[4..6] == section && line[13..17].trim() == ident,
            _ => &line[4..5] == "P" && &line[12..13] == "A" && &line[6..10] == ident,
        })
        .expect("a line");
    let column = if section == "D " { 74 } else { 51 };
    let tenths: f64 = line[column + 1..column + 5].parse().expect("a number");
    match &line[column..=column] {
        "W" => -tenths / 10.0,
        _ => tenths / 10.0,
    }
}

#[test]
fn an_arrival_joins_its_branches_where_they_meet() {
    let route = Route {
        runway: Some("RW27B"),
        transition: Some("PSB"),
    };
    let legs = legs("KPHL", Arrival, "BOJID4", route);
    assert_eq!(
        told(&legs),
        [
            "IF PSB", "TF HAR", "TF LRP", "TF TRAGG", "TF BUNTS", "TF SCOOL", "TF BOJID",
            "TF HIFAL", "TF EYRIE", "TF FERUS", "VM"
        ]
    );
    assert_eq!(*legs[10].end(), End::Crew);
}

#[test]
fn what_the_file_does_not_have_has_no_legs() {
    let published = published();
    let none = |airport, ident| {
        let read = published.of(airport, Approach, ident, Route::default());
        read.expect("nothing to misread").is_empty()
    };
    assert!(none("KILG", "I19"));
    assert!(none("KDOV", "I01"));
    assert!(none("A NAME TOO LONG", "I01"));
}

/// The excerpt with the first `from` in the leg records of Wilmington changed to `to`.
fn changed(from: &str, to: &str) -> Vec<u8> {
    let text = core::str::from_utf8(LEG_TEXT).expect("it is text");
    assert_eq!(from.len(), to.len());
    let at = text.find(from).expect("it is there");
    [&text[..at], to, &text[at + to.len()..]]
        .concat()
        .into_bytes()
}

#[test]
fn a_leg_that_is_not_readable_is_named_with_the_reason() {
    let problem = |text: Vec<u8>| {
        let published = PublishedLegs::read(&text).expect("the rest is readable");
        let read = published.of("KILG", Approach, "I01", from("BAINS"));
        match read.expect_err("it has lost a leg") {
            ProcedureError::Leg {
                airport,
                procedure,
                sequence,
                source,
            } => (format!("{airport} {procedure} {sequence}"), source),
            other => panic!("{other}"),
        }
    };
    let hold = "030HADINK6PC0EE AL   HF IL  K6      000000000151T010";
    assert_eq!(
        problem(changed(hold, &hold.replace("HF", "XX"))),
        (
            "KILG I01 030".to_owned(),
            LegProblem::Code {
                letters: "XX".to_owned()
            }
        )
    );
    assert_eq!(
        problem(changed(hold, &hold.replace("HADIN", "NADIH"))).1,
        LegProblem::Place {
            what: "fix",
            ident: "NADIH".to_owned()
        }
    );
    let lacks = |text| match problem(text).1 {
        LegProblem::Lacks { lacking } => format!("{lacking:?}"),
        other => panic!("{other}"),
    };
    assert_eq!(
        lacks(changed(hold, &hold.replace("0151", "    "))),
        "Course"
    );
    assert_eq!(
        lacks(changed(hold, &hold.replace("T010", "    "))),
        "Length"
    );
}

/// They are most of what is kept for the whole flight.
#[test]
fn the_records_take_no_more_room_than_they_need() {
    let records = published().records;
    assert_eq!(records.capacity(), records.len());
}

#[test]
fn a_file_without_legs_is_refused() {
    assert!(matches!(
        PublishedLegs::read(b"HDR01FAACIFP18\nHDR02\n"),
        Err(ProcedureError::NoProcedures { .. })
    ));
    let text = core::str::from_utf8(LEG_TEXT).expect("it is text");
    let leg = text.find("SUSAP KILGK6FI01").expect("a leg");
    let line = text[..leg].lines().count() + 1;
    assert!(matches!(
        PublishedLegs::read(&LEG_TEXT[..leg + 100]),
        Err(ProcedureError::LegRecord { line: at, columns: 100 }) if at == line
    ));
}
