// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{Database, Ended, Found, NavDb, NavDbError, NavPoint, PointKind};
use flightbag_core::AirportDatabase;

use super::Packs;
use crate::airports::tests::made_up::{NORTH_MEADOW, records};
use crate::procedures::tests::made_up as made_up_procedures;
use crate::waypoints::tests::made_up::{ENTRIES, packed};
use crate::{Airports, Listed, Procedures, Waypoints};

const HERE: LatLon = LatLon::new(NORTH_MEADOW.0, NORTH_MEADOW.1);
const AROUND: [LatLon; 2] = [LatLon::new(9.0, -31.0), LatLon::new(11.0, -29.0)];

type Each<'a> = &'a mut dyn FnMut(&NavPoint) -> ControlFlow<()>;

fn airports() -> Airports {
    let pack = AirportDatabase::from_records(records()).to_pack_bytes();
    Airports::read(&pack.unwrap()).unwrap()
}

fn both() -> Packs {
    let listed = Listed {
        sha256_hex: None,
        effective_ymd: Some([2026, 12, 24]),
    };
    let waypoints = Waypoints::read(&packed(&ENTRIES, false), &listed).unwrap();
    Packs::new(airports(), Some(waypoints))
}

fn idents(ask: impl FnOnce(Each<'_>) -> Result<Found, NavDbError>) -> (Vec<String>, Found) {
    let mut idents = Vec::new();
    let found = ask(&mut |point| {
        idents.push(point.ident.to_string());
        ControlFlow::Continue(())
    });
    (idents, found.unwrap())
}

/// The pack of waypoints has QQAA too, with another name and no runway.
#[test]
fn an_airport_comes_once_and_from_the_pack_of_airports() {
    let both = both();
    let mut names = Vec::new();
    let found = both.named("QQAA", HERE, 9, &mut |point| {
        names.push(point.name.to_string());
        ControlFlow::Continue(())
    });
    assert_eq!(found.unwrap().ended, Ended::All);
    assert_eq!(names, ["North Meadow"]);
    assert_eq!(both.airport("QQAA", &mut |_| {}), Ok(true));
    assert!(both.surface("QQAA").unwrap().is_some());
}

#[test]
fn a_search_gives_the_nearest_first_from_whichever_pack() {
    let both = both();
    let (all, how) = idents(|each| both.starting_with("QQ", HERE, 99, each));
    // An airport, a fix, an airport; then across the ocean two fixes and three airports.
    assert_eq!(all[..3], ["QQAA", "QQAAA", "QQAB"]);
    assert_eq!(all.len(), 8);
    assert_eq!((how.ended, how.covered), (Ended::All, false));
    let mut last_nm = 0.0;
    let searched = both.starting_with("Q", HERE, 99, &mut |point| {
        let nm = point.at.distance_nm(HERE);
        assert!(nm >= last_nm, "{}", point.ident);
        last_nm = nm;
        ControlFlow::Continue(())
    });
    assert!(searched.is_ok());
    let (called, _) = idents(|each| both.searching("meadow", false, HERE, 99, each));
    assert_eq!(called[..3], ["QQAA", "QAA", "QAC"]);
    assert!(called.contains(&"QQAB".to_string()) && called.contains(&"QAE".to_string()));
}

/// Whichever pack has the one that is too many.
#[test]
fn it_gives_no_more_than_was_asked_for_and_says_that_there_are_more() {
    let both = both();
    for most in [0, 1, 2, 3] {
        let (found, how) = idents(|each| both.starting_with("QQ", HERE, most, each));
        assert_eq!((found.len(), how.ended), (most, Ended::Limit));
        let (found, how) = idents(|each| both.within(AROUND, &KINDS, most, each));
        assert_eq!((found.len(), how.ended), (most, Ended::Limit));
    }
    let mut seen = 0;
    let found = both.within(AROUND, &KINDS, 99, &mut |_| {
        seen += 1;
        ControlFlow::Break(())
    });
    assert_eq!((found.unwrap().ended, seen), (Ended::Enough, 1));
}

const KINDS: [PointKind; 3] = [PointKind::Airport, PointKind::Vor, PointKind::Fix];

#[test]
fn a_map_gets_the_airports_before_the_others() {
    let both = both();
    let (found, _) = idents(|each| both.within(AROUND, &KINDS, 99, each));
    assert_eq!(found[..2], ["QQAA", "QQAB"]);
    assert!(found.contains(&"QAA".to_string()) && found.contains(&"QQAAA".to_string()));
    let (vors, _) = idents(|each| both.within(AROUND, &[PointKind::Vor], 99, each));
    assert!(!vors.is_empty() && vors.iter().all(|ident| ident.len() == 3));
    let mut marks = 0;
    let marked = both.navaid_marks(AROUND, 99, &mut |_| {
        marks += 1;
        ControlFlow::Continue(())
    });
    assert_eq!((marked.unwrap().ended, marks), (Ended::All, 5));
}

#[test]
fn what_only_one_pack_knows_that_one_is_asked() {
    let both = both();
    let (near, _) = idents(|each| both.nearest(PointKind::Airport, HERE, 1, each));
    assert_eq!(near, ["QQAA"]);
    let (near, _) = idents(|each| both.nearest(PointKind::Vor, HERE, 1, each));
    assert_eq!(near, ["QAA"]);
    let (in_city, _) = idents(|each| both.searching("sample", true, HERE, 9, each));
    assert_eq!(in_city, ["QQAA", "QQAB"]);
    let user = both.nearest(PointKind::User, HERE, 1, &mut |_| ControlFlow::Continue(()));
    assert_eq!(user, Err(NavDbError::Missing));
    let user = both.within(AROUND, &[PointKind::User], 1, &mut |_| {
        ControlFlow::Continue(())
    });
    assert_eq!(user, Err(NavDbError::Missing));
}

/// What the pack of waypoints has lost could have been any of those asked for.
#[test]
fn a_search_in_both_says_how_many_entries_were_lost() {
    let mut entries = ENTRIES;
    entries[0].1 = 99;
    let listed = Listed {
        sha256_hex: None,
        effective_ymd: None,
    };
    let waypoints = Waypoints::read(&packed(&entries, false), &listed).unwrap();
    let packs = Packs::new(airports(), Some(waypoints));
    for (asked, lost) in [(&packs, 1), (&both(), 0)] {
        let (_, how) = idents(|each| asked.named("QQAA", HERE, 9, each));
        assert_eq!(how.left_out, lost);
        let (_, how) = idents(|each| asked.starting_with("Q", HERE, 99, each));
        assert_eq!(how.left_out, lost);
    }
}

#[test]
fn each_pack_keeps_its_own_dates() {
    let mut cycles = Vec::new();
    let found = both().editions(&mut |edition| {
        cycles.push((edition.coverage.to_string(), edition.cycle.to_string()));
        ControlFlow::Continue(())
    });
    assert_eq!(found.unwrap().ended, Ended::All);
    let cycles: Vec<_> = cycles.iter().map(|(of, no)| (&**of, &**no)).collect();
    assert_eq!(
        cycles,
        [("Airports", "2612"), ("Navaids and fixes, US", "2613")]
    );
    let mut asked = 0;
    let first = both().editions(&mut |_| {
        asked += 1;
        ControlFlow::Break(())
    });
    assert_eq!((first.unwrap().ended, asked), (Ended::Enough, 1));
}

#[test]
fn without_waypoints_the_airports_are_there() {
    let alone = Packs::new(airports(), None);
    assert!(alone.has(Database::Navigation));
    let (found, how) = idents(|each| alone.starting_with("QQA", HERE, 9, each));
    assert_eq!(found, ["QQAA", "QQAB"]);
    assert!(!how.covered);
    let (found, how) = idents(|each| alone.within(AROUND, &KINDS, 9, each));
    assert_eq!((found.len(), how.covered), (2, false));
    let go_on = |_: &NavPoint| ControlFlow::Continue(());
    let missing = Err(NavDbError::Missing);
    let vors = alone.nearest(PointKind::Vor, HERE, 9, &mut { go_on });
    assert_eq!(vors, missing);
    let vors = alone.within(AROUND, &[PointKind::Vor], 9, &mut { go_on });
    assert_eq!(vors, missing);
    let marks = alone.navaid_marks(AROUND, 9, &mut |_| ControlFlow::Continue(()));
    assert_eq!(marks, missing);
}

fn with_procedures() -> Packs {
    let text = made_up_procedures::file(&made_up_procedures::records(), "\r\n");
    let procedures = Procedures::read(text.as_bytes(), None).unwrap();
    both().with_procedures(Some(procedures))
}

#[test]
fn the_procedures_are_a_part_with_dates_of_its_own() {
    let packs = with_procedures();
    let mut cycles = Vec::new();
    let found = packs.editions(&mut |edition| {
        cycles.push((edition.coverage.to_string(), edition.cycle.to_string()));
        ControlFlow::Continue(())
    });
    assert_eq!(found.unwrap().ended, Ended::All);
    let last = ("Procedures, US".to_string(), "2613".to_string());
    assert_eq!((cycles.len(), cycles.last()), (3, Some(&last)));
    let mut procedures = Vec::new();
    let found = packs.procedures("QQAA", 9, &mut |head| {
        procedures.push(head.key.to_string());
        ControlFlow::Continue(())
    });
    assert_eq!(found.unwrap().ended, Ended::All);
    assert_eq!(procedures.len(), 7);
    let mut legs = 0;
    assert_eq!(
        packs.procedure("QQAA", "I09", None, &mut |_| legs += 1),
        Ok(true)
    );
    assert_eq!(legs, 2);
    assert!(packs.path_point("QQAA", "R27-Y").unwrap().is_some());
    assert_eq!(packs.final_station("QQAA", "R27-Y"), Ok(None));
    assert!(packs.localizer("IQQA", HERE).unwrap().is_some());
    let channel = packs.published().unwrap();
    assert!(channel.satellite_channel("QQAA", "R27-Y").is_some());
    // What else is asked is answered as without them.
    let (found, _) = idents(|each| packs.within(AROUND, &KINDS, 99, each));
    let (without, _) = idents(|each| both().within(AROUND, &KINDS, 99, each));
    assert_eq!(found, without);
}

#[test]
fn without_procedures_nobody_says_that_there_are_none() {
    let packs = both();
    let missing = NavDbError::Missing;
    let asked = packs.procedures("QQAA", 9, &mut |_| ControlFlow::Continue(()));
    assert_eq!(asked, Err(missing));
    let asked = packs.procedure("QQAA", "I09", None, &mut |_| {});
    assert_eq!(asked, Err(missing));
    assert_eq!(packs.path_point("QQAA", "R27-Y"), Err(missing));
    assert_eq!(packs.final_station("QQAA", "R27-Y"), Err(missing));
    assert_eq!(packs.localizer("IQQA", HERE), Err(missing));
    assert_eq!(packs.published().unwrap_err(), missing);
}

#[test]
fn a_localizer_comes_behind_the_other_frequencies_of_its_airport() {
    let list = |packs: &Packs, ident: &str| {
        let mut list = Vec::new();
        let known = packs.airport(ident, &mut |airport| {
            let told = airport.frequencies.iter();
            list.extend(told.map(|one| (one.service.to_string(), one.khz)));
        });
        assert_eq!(known, Ok(true));
        list
    };
    let (without, with) = (both(), with_procedures());
    let mut expected = list(&without, "QQAA");
    assert!(!expected.is_empty());
    expected.push(("ILS 09".to_string(), 110_300));
    assert_eq!(list(&with, "QQAA"), expected);
    assert_eq!(list(&with, "QQAB"), list(&without, "QQAB"));
    let unknown = with.airport("QQZZ", &mut |_| {});
    assert_eq!(unknown, Err(NavDbError::NotCovered));
}

/// The approach from the other side is flown on the back of the same localizer.
#[test]
fn an_approach_finds_the_radio_aid_it_is_flown_on() {
    let packs = with_procedures();
    let mut found = Vec::new();
    let asked = packs.procedures("QQAA", 9, &mut |head| {
        let mut legs = Vec::new();
        let read = packs.procedure("QQAA", head.key, None, &mut |leg| legs.push(leg.clone()));
        assert_eq!(read, Ok(true));
        let known = packs.airport("QQAA", &mut |airport| {
            let aid = head.aid(airport, &legs);
            found.extend(aid.map(|aid| (head.title.to_string(), aid.to_string(), aid.khz())));
        });
        assert_eq!(known, Ok(true));
        ControlFlow::Continue(())
    });
    assert!(asked.is_ok());
    let aid = |title: &str, aid: &str, khz| (title.to_string(), aid.to_string(), khz);
    assert_eq!(
        found,
        [
            aid("ILS 09", "ILS 09", 110_300),
            aid("LOC BC 27", "ILS 09", 110_300),
            aid("VOR-A", "VOR QQV", 113_400),
        ]
    );
}

#[test]
fn nothing_is_near_a_place_that_is_not_on_earth() {
    let nowhere = LatLon::new(f64::NAN, 0.0);
    let asked = both().named("QAA", nowhere, 9, &mut |_| ControlFlow::Continue(()));
    assert_eq!(asked, Err(NavDbError::NotCovered));
}
