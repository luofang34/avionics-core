// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
mod crafted;
pub(crate) mod made_up;

use alloc::borrow::ToOwned;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::{format, vec};
use core::error::Error as _;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::legs::{End, LegFault, Path};
use avionics_base::navdata::ApproachGuidance::{Ils, Lnav, Localizer, Lpv, Vor};
use avionics_base::navdata::ProcedureKind::{Approach, Arrival, Departure};
use avionics_base::navdata::{
    ApproachGuidance, Database, Ended, Found, NavDb, NavDbError, ProcedureKind,
};

use sha2::{Digest as _, Sha256};

use super::{LegProblem, ProcedureError, Procedures, SatelliteChannel};
use made_up::{damaged, file, file_of_cycle, leg, records};

fn read(records: &[String]) -> Procedures {
    Procedures::read(file(records, "\r\n").as_bytes(), None).unwrap()
}

type Told = (
    String,
    String,
    ProcedureKind,
    Option<String>,
    ApproachGuidance,
    String,
);

fn heads(procedures: &Procedures, airport: &str, most: usize) -> (Vec<Told>, Found) {
    let mut heads = Vec::new();
    let found = procedures.procedures(airport, most, &mut |head| {
        heads.push((
            head.key.to_owned(),
            head.title.to_owned(),
            head.kind,
            head.runway.map(ToOwned::to_owned),
            head.guidance,
            head.transitions.join(" "),
        ));
        ControlFlow::Continue(())
    });
    (heads, found.unwrap())
}

fn keys(procedures: &Procedures, airport: &str) -> Vec<(String, Option<String>)> {
    let (heads, _) = heads(procedures, airport, usize::MAX);
    let told = heads
        .into_iter()
        .map(|(key, _, _, runway, ..)| (key, runway));
    told.collect()
}

/// The fixes of the legs, a dash for a leg without one.
fn flown(procedures: &Procedures, airport: &str, key: &str, transition: Option<&str>) -> String {
    let mut idents = Vec::new();
    let known = procedures.procedure(airport, key, transition, &mut |leg| {
        let point = leg.point.as_ref();
        assert_eq!(
            point.map(|point| point.ident),
            leg.leg.fix().map(|fix| fix.ident)
        );
        idents.push(point.map_or("-".to_owned(), |point| point.ident.to_string()));
    });
    assert_eq!(known, Ok(!idents.is_empty()));
    idents.join(" ")
}

#[test]
fn an_airport_has_its_departures_arrivals_and_approaches() {
    let (heads, found) = heads(&read(&records()), "QQAA", 99);
    let told = |key: &str, title: &str, kind, runway: Option<&str>, guidance, transitions: &str| {
        let runway = runway.map(ToOwned::to_owned);
        (
            key.to_owned(),
            title.to_owned(),
            kind,
            runway,
            guidance,
            transitions.to_owned(),
        )
    };
    let ways = "DELTA ECHOO";
    assert_eq!(
        heads,
        [
            told("MEADO1.RW09", "MEADO1", Departure, Some("09"), Lnav, ways),
            told("MEADO1.RW27", "MEADO1", Departure, Some("27"), Lnav, ways),
            told("GREEN2", "GREEN2", Arrival, None, Lnav, "DELTA"),
            told("I09", "ILS 09", Approach, Some("09"), Ils, "CHARL"),
            told("B27", "LOC BC 27", Approach, Some("27"), Localizer, ""),
            told("R27-Y", "RNAV Y 27", Approach, Some("27"), Lpv, ""),
            told("VOR-A", "VOR-A", Approach, None, Vor, ""),
        ]
    );
    assert_eq!(
        found,
        Found {
            ended: Ended::All,
            left_out: 0,
            covered: true
        }
    );
}

#[test]
fn no_more_procedures_are_given_than_were_asked_for() {
    let procedures = read(&records());
    let (two, found) = heads(&procedures, "QQAA", 2);
    assert_eq!((two.len(), found.ended), (2, Ended::Limit));
    let mut given = 0;
    let found = procedures.procedures("QQAA", 9, &mut |_| {
        given = 1;
        ControlFlow::Break(())
    });
    assert_eq!((given, found.unwrap().ended), (1, Ended::Enough));
}

#[test]
fn a_branch_for_both_sides_is_for_each_runway_that_lies_side_by_side() {
    let procedures = read(&records());
    let own = |end: &str| (format!("PARAL3.RW{end}"), Some(end.to_owned()));
    let all = vec![
        own("04C"),
        own("04L"),
        own("04R"),
        ("EVERY1".to_owned(), None),
    ];
    assert_eq!(keys(&procedures, "QQAD"), all);
    for key in ["PARAL3.RW04L", "PARAL3.RW04C", "PARAL3.RW04R"] {
        assert_eq!(flown(&procedures, "QQAD", key, None), "-", "{key}");
    }
    // The strip beside them is not one of them, and `B` is no runway.
    for key in ["PARAL3.RW04W", "PARAL3.RW04B", "PARAL3"] {
        assert_eq!(flown(&procedures, "QQAD", key, None), "", "{key}");
    }
}

#[test]
fn legs_for_every_runway_are_flown_to_every_runway() {
    let procedures = read(&records());
    assert_eq!(flown(&procedures, "QQAD", "EVERY1", None), "QQAD RW04L");
}

#[test]
fn a_runway_that_lost_its_nought_has_it_back() {
    let shorter: Vec<_> = records()
        .iter()
        .map(|line| line.replace("4RW09 ", "4RW9  "))
        .collect();
    let procedures = read(&shorter);
    let first = ("MEADO1.RW09".to_owned(), Some("09".to_owned()));
    assert_eq!(keys(&procedures, "QQAA").first(), Some(&first));
    assert_eq!(
        flown(&procedures, "QQAA", "MEADO1.RW09", None),
        "- ALFAA CHARL"
    );
}

#[test]
fn what_nobody_can_choose_is_counted() {
    let procedures = read(&records());
    // V34 has a way in and no final segment.
    assert_eq!(heads(&procedures, "QQAD", 99).1.left_out, 1);
    assert_eq!(flown(&procedures, "QQAD", "V34", None), "");
    assert_eq!(flown(&procedures, "QQAD", "V34", Some("QQV")), "");
    let elsewhere: Vec<_> = records()
        .iter()
        .map(|line| line.replace("RW04B", "RW13B"))
        .collect();
    let (heads, found) = heads(&read(&elsewhere), "QQAD", 99);
    assert_eq!((heads.len(), found.left_out), (1, 2));
}

#[test]
fn a_procedure_is_flown_by_its_runway_and_its_transition() {
    let procedures = read(&records());
    let flown = |key: &str, transition| flown(&procedures, "QQAA", key, transition);
    assert_eq!(flown("MEADO1.RW09", None), "- ALFAA CHARL");
    assert_eq!(flown("MEADO1.RW27", Some("DELTA")), "- BRAVO CHARL DELTA");
    assert_eq!(flown("MEADO1.RW09", Some("ECHOO")), "- ALFAA CHARL ECHOO");
    assert_eq!(flown("GREEN2", None), "CHARL BRAVO");
    assert_eq!(flown("GREEN2", Some("DELTA")), "DELTA CHARL BRAVO");
    assert_eq!(flown("I09", Some("CHARL")), "CHARL BRAVO RW09");
    assert_eq!(flown("I09", None), "BRAVO RW09");
    for (key, transition) in [
        ("MEADO1", None),
        ("MEADO1.RW18", None),
        ("MEADO1.RW09", Some("CHARL")),
        ("GREEN2.RW09", None),
        ("GREEN2", Some("ECHOO")),
        ("I09.RW09", None),
        ("I09", Some("DELTA")),
        ("I27", None),
        ("", None),
    ] {
        assert_eq!(flown(key, transition), "", "{key} {transition:?}");
    }
}

/// The first leg of the departure follows a magnetic course, where north is 10 degrees east.
#[test]
fn a_leg_is_flown_as_published() {
    let procedures = read(&records());
    let legs = procedures.legs("QQAA", "MEADO1.RW09", Some("DELTA"));
    let legs = legs.unwrap().unwrap();
    assert!(matches!(
        legs[0].leg.path(),
        Path::Course { deg, .. } if (deg - 90.0).abs() < 1e-9
    ));
    assert_eq!(legs[0].leg.end(), &End::Altitude(500.0));
    let limit = legs[3].leg.altitude.map(|limit| limit.named_ft());
    assert_eq!(limit, Some(8_000.0));
}

#[test]
fn the_points_of_the_legs_have_what_the_file_tells_of_them() {
    let procedures = read(&records());
    let points = |key: &str| {
        let legs = procedures.legs("QQAA", key, None).unwrap().unwrap();
        let points = legs.into_iter().filter_map(|leg| leg.point);
        let told = points.map(|point| (point.name.to_string(), point.khz, point.elevation_ft));
        told.collect::<Vec<_>>()
    };
    let bare = (String::new(), None, None);
    let range = ("MEADOW".to_owned(), Some(113_400), None);
    assert_eq!(points("VOR-A"), [range, bare.clone()]);
    let threshold = (String::new(), None, Some(100.0));
    assert_eq!(points("B27"), [bare, threshold]);
}

#[test]
fn an_airport_has_its_localizer_and_the_place_of_its_antenna() {
    let procedures = read(&records());
    let told = |airport: &str| {
        procedures.localizers(airport, |all| {
            let all = all.iter().map(|one| (one.service.to_owned(), one.khz));
            all.collect::<Vec<_>>()
        })
    };
    assert_eq!(told("QQAA"), [("ILS 09".to_owned(), 110_300)]);
    assert_eq!(told("QQAD"), []);
    let near = LatLon::new(10.0, -30.0);
    let antenna = procedures.localizer("IQQA", near).unwrap().unwrap();
    let place = LatLon::new(10.0, -(29.0 + 58.0 / 60.0 + 20.0 / 3_600.0));
    assert!(antenna.distance_nm(place) < 1e-6);
    assert_eq!(procedures.localizer("IQQB", near), Ok(None));
    let nowhere = LatLon::new(f64::NAN, 0.0);
    assert_eq!(
        procedures.localizer("IQQA", nowhere),
        Err(NavDbError::NotCovered)
    );
}

#[test]
fn an_airport_that_the_file_does_not_have_is_not_said_to_have_none() {
    let procedures = read(&records());
    let (none, found) = heads(&procedures, "QQAE", 99);
    assert_eq!((none.len(), found.covered), (0, true));
    let mut nothing = |_: &_| {};
    assert_eq!(
        procedures.procedure("QQAE", "I09", None, &mut nothing),
        Ok(false)
    );
    assert_eq!(procedures.path_point("QQAE", "R27-Y"), Ok(None));
    for elsewhere in ["QQZZ", "", "QQAAA"] {
        let (none, found) = heads(&procedures, elsewhere, 99);
        assert_eq!((none.len(), found.covered), (0, false), "{elsewhere}");
        assert_eq!(
            procedures.procedure(elsewhere, "I09", None, &mut nothing),
            Err(NavDbError::NotCovered)
        );
        assert_eq!(
            procedures.path_point(elsewhere, "R27-Y"),
            Err(NavDbError::NotCovered)
        );
    }
}

#[test]
fn an_approach_by_satellites_has_its_path_point_and_its_channel() {
    let procedures = read(&records());
    let point = procedures.path_point("QQAA", "R27-Y").unwrap().unwrap();
    let threshold = LatLon::new(10.0, -29.975);
    assert!(point.threshold.distance_nm(threshold) < 1e-6);
    assert_eq!((point.crossing_ft, point.angle_deg), (50.0, Some(3.0)));
    assert!((point.elevation_ft - 10.0 / 0.3048).abs() < 1e-6);
    let channel = SatelliteChannel {
        number: 54_321,
        ident: "W27B".to_owned(),
    };
    assert_eq!(procedures.satellite_channel("QQAA", "R27-Y"), Some(channel));
    assert_eq!(procedures.path_point("QQAA", "I09"), Ok(None));
    assert_eq!(procedures.satellite_channel("QQAA", "I09"), None);
}

#[test]
fn a_leg_that_cannot_be_read_fails_the_ways_it_is_on_with_its_reason() {
    // The course to the runway is gone.
    let procedures = read(&damaged("RW09 QQPG0", 70, "    "));
    let error = procedures.legs("QQAA", "I09", None).unwrap_err();
    assert_eq!(
        error,
        ProcedureError::Leg {
            airport: "QQAA".to_owned(),
            procedure: "I09".to_owned(),
            sequence: "020".to_owned(),
            source: LegProblem::Lacks {
                lacking: LegFault::Course
            },
        }
    );
    assert!(error.source().unwrap().to_string().contains("Course"));
    let mut given = 0;
    let answer = procedures.procedure("QQAA", "I09", Some("CHARL"), &mut |_| given = 1);
    assert_eq!((answer, given), (Err(NavDbError::Unreadable), 0));
    // The airport still has it, and all others are flown.
    assert_eq!(heads(&procedures, "QQAA", 99).0.len(), 7);
    assert_eq!(flown(&procedures, "QQAA", "GREEN2", None), "CHARL BRAVO");
}

/// The transition to ECHOO comes to a fix of which the file has no place.
#[test]
fn a_leg_that_cannot_be_read_leaves_the_other_ways_as_they_are() {
    let procedures = read(&damaged("6ECHOO 020", 29, "NOWHR"));
    let lost = procedures.legs("QQAA", "MEADO1.RW09", Some("ECHOO"));
    assert!(matches!(
        lost,
        Err(ProcedureError::Leg {
            source: LegProblem::Place { .. },
            ..
        })
    ));
    let way = flown(&procedures, "QQAA", "MEADO1.RW09", Some("DELTA"));
    assert_eq!(way, "- ALFAA CHARL DELTA");
}

#[test]
fn a_procedure_longer_than_the_avionics_take_is_refused_as_a_whole() {
    let long = |legs: usize| {
        let mut records = records();
        for at in 0..legs {
            let sequence = format!("{at:03}");
            let fix = if at % 2 == 0 {
                "QQAA QQPA"
            } else {
                "QQAD QQPA"
            };
            records.push(leg(["QQAE", "E", "LONGG1", "5", &sequence], fix, "TF", &[]));
        }
        let mut given = 0;
        let answer = read(&records).procedure("QQAE", "LONGG1", None, &mut |_| {
            given = given.max(1);
        });
        (answer, given)
    };
    assert_eq!(long(100), (Ok(true), 1));
    assert_eq!(long(101), (Err(NavDbError::TooLong), 0));
}

#[test]
fn only_the_file_that_is_listed_is_read() {
    let text = file(&records(), "\n");
    let sum = flightbag_core::lower_hex(&Sha256::digest(&text));
    for listed in [None, Some(sum.to_uppercase()), Some(sum)] {
        assert!(Procedures::read(text.as_bytes(), listed.as_deref()).is_ok());
    }
    for wrong in ["", &"0".repeat(64)] {
        let read = Procedures::read(text.as_bytes(), Some(wrong));
        assert_eq!(read.unwrap_err(), ProcedureError::Sum);
    }
}

#[test]
fn the_first_line_alone_tells_when_the_file_is_in_force() {
    let text = file(&records(), "\r\n");
    let window = Some([1_798_102_860, 1_800_522_060]);
    for head in [&text[..], &text[..132], &text[..39]] {
        assert_eq!(Procedures::window_utc_s(head.as_bytes()), window);
    }
    for other in [&text[..38], &text[1..], ""] {
        assert_eq!(Procedures::window_utc_s(other.as_bytes()), None);
    }
    let no_cycle = file_of_cycle(&records(), "\n", "2614");
    assert_eq!(Procedures::window_utc_s(no_cycle.as_bytes()), None);
}

#[test]
fn the_edition_is_the_one_that_the_first_line_names() {
    let edition = |cycle: &str| {
        let text = file_of_cycle(&records(), "\n", cycle);
        let procedures = Procedures::read(text.as_bytes(), None).unwrap();
        assert!(procedures.has(Database::Navigation));
        assert!(!procedures.has(Database::Terrain));
        let mut told = Vec::new();
        let found = procedures.editions(&mut |edition| {
            assert_eq!(edition.coverage, "Procedures, US");
            let dates = [edition.cycle, edition.effective, edition.expires];
            told.push((dates.join(" "), edition.is_undated()));
            ControlFlow::Continue(())
        });
        assert_eq!(found.unwrap().ended, Ended::All);
        told
    };
    let december = "2613 24-DEC-2026 21-JAN-2027".to_owned();
    assert_eq!(edition("2613"), [(december, false)]);
    // That year has 13 cycles.
    assert_eq!(edition("2614"), [("  ".to_owned(), true)]);
}
