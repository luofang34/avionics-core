// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A made-up database whose third airport cannot be read.

use core::ops::ControlFlow::{self, Break, Continue};
use std::vec::Vec;

use super::*;
use crate::demo::{field, point};
use crate::earth::LatLon;
use crate::memory::Ident;
use crate::navdata::{
    Airport, AirportCriteria, AirportMark, Airspace, AirspaceClass, AirspaceId, Beside, EmptyNavDb,
    Limit, MagneticField, NavDb, NavPoint, PointKind, PublishedLimit, WantedSurface,
};

const HERE: LatLon = LatLon::new(39.0, -75.5);
/// The edition in use. The one before it was number 6.
const EDITION: u32 = 7;
/// Its airports, each 50 miles farther than the last. The page of the third is damaged.
const AIRPORTS: [&str; 6] = ["K1", "K2", "BAD", "K4", "K5", "K6"];

struct Damaged;

impl NavDb for Damaged {
    fn nearest(
        &self,
        kind: PointKind,
        _near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(most);
        for (nm, ident) in [10.0, 60.0, 110.0, 160.0, 210.0, 260.0]
            .into_iter()
            .zip(AIRPORTS)
        {
            if count
                .give(|| each(&point(ident, kind, 90.0, nm)))
                .is_break()
            {
                break;
            }
        }
        Ok(count.found())
    }
    fn within(
        &self,
        _corners: [LatLon; 2],
        _kinds: &[PointKind],
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        self.nearest(PointKind::Airport, HERE, most, each)
    }
    fn airport(&self, ident: &str, take: &mut dyn FnMut(&Airport<'_>)) -> Result<bool, NavDbError> {
        if ident == "BAD" {
            return Err(NavDbError::Unreadable);
        }
        field(&mut |airport| {
            let mut airport = airport.clone();
            airport.point.ident = Ident::new(ident).expect("a short one");
            take(&airport);
        });
        Ok(true)
    }
    fn airspaces(
        &self,
        _near: LatLon,
        _radius_nm: f64,
        most: usize,
        each: &mut dyn FnMut(&Airspace<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(most);
        count.uncovered();
        let space = Airspace {
            id: AirspaceId {
                edition: EDITION,
                number: 0,
            },
            name: "TEST",
            class: AirspaceClass::D,
            floor: Limit {
                published: PublishedLimit::Surface,
                above_sea_ft: None,
            },
            ceiling: Limit::above_sea(2_500.0),
            beside: Beside::default(),
            ident: None,
            agency: None,
            hours: None,
        };
        let _ended = count.give(|| each(&space));
        Ok(count.found())
    }
    fn airspace_frequencies(
        &self,
        id: AirspaceId,
        most: usize,
        each: &mut dyn FnMut(&crate::navdata::AirportFrequency<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        if id.edition != EDITION {
            return Err(NavDbError::OtherEdition);
        }
        let mut count = Count::of(most);
        field(&mut |airport| {
            for frequency in airport.frequencies {
                if count.give(|| each(frequency)).is_break() {
                    break;
                }
            }
        });
        Ok(count.found())
    }
}

/// The airports found, and how the search went.
fn nearest(most: usize, enough: usize) -> (Vec<Ident>, Found) {
    let mut idents = Vec::new();
    let any = AirportCriteria {
        surface: WantedSurface::Any,
        ..AirportCriteria::default()
    };
    let found = Damaged.nearest_airports(HERE, &any, most, &mut |airport| {
        idents.push(airport.point.ident);
        if idents.len() == enough {
            Break(())
        } else {
            Continue(())
        }
    });
    (idents, found.expect("an answer"))
}

const fn found(ended: Ended, left_out: u32) -> Found {
    Found {
        ended,
        left_out,
        covered: true,
    }
}

#[test]
fn an_entry_that_cannot_be_read_is_counted_and_hides_none_behind_it() {
    let (idents, went) = nearest(9, 9);
    assert_eq!(idents, ["K1", "K2", "K4"], "those farther off are too far");
    assert_eq!(went, found(Ended::All, 1));
}

#[test]
fn a_search_says_why_it_ended() {
    assert_eq!(nearest(3, 9).1, found(Ended::All, 1), "just as many");
    assert_eq!(nearest(2, 9).1, found(Ended::Limit, 1), "one more");
    assert_eq!(nearest(9, 1).1, found(Ended::Enough, 0));
    assert_eq!(nearest(0, 9), (Vec::new(), found(Ended::Limit, 0)));
}

#[test]
fn a_mark_does_not_know_of_an_approach_where_nobody_can_tell() {
    let mut marks = Vec::new();
    let searched = Damaged.airport_marks([HERE; 2], 4, &mut |mark: &AirportMark| {
        marks.push((mark.point.ident, mark.instrument));
        Continue(())
    });
    assert_eq!(searched, Ok(found(Ended::Limit, 1)));
    let names = ["K1", "K2", "K4", "K5"].map(|name| Ident::new(name).expect("a short one"));
    assert_eq!(marks, names.map(|ident| (ident, None)));
}

#[test]
fn what_is_called_may_ask_again_and_an_old_airspace_is_refused() {
    let db: &dyn NavDb = &Damaged;
    let mut heard = Vec::new();
    let mut told = None;
    let searched = db.airspaces(HERE, 5.0, 9, &mut |space| {
        told = Some(space.id);
        let asked = db.airspace_frequencies(space.id, 9, &mut |frequency| {
            heard.push(frequency.khz);
            Continue(())
        });
        assert_eq!(asked, Ok(found(Ended::All, 0)));
        Continue(())
    });
    assert_eq!(searched.map(|went| went.covered), Ok(false));
    assert_eq!(heard, [110_300]);
    let old = AirspaceId {
        edition: EDITION - 1,
        ..told.expect("an airspace")
    };
    let asked = db.airspace_frequencies(old, 9, &mut |_| Continue(()));
    assert_eq!(asked, Err(NavDbError::OtherEdition));
}

#[test]
fn a_sequence_is_given_whole_or_not_at_all() {
    let give = |pieces: &[Result<u8, NavDbError>], most| {
        let mut given = Vec::new();
        let went = give_whole(pieces.iter().copied(), most, &mut |piece| {
            given.push(*piece)
        });
        (went, given)
    };
    let sound = [Ok(1), Ok(2), Ok(3)];
    assert_eq!(give(&sound, 3), (Ok(true), [1, 2, 3].to_vec()));
    assert_eq!(give(&sound, 2), (Err(NavDbError::TooLong), Vec::new()));
    let bad = [Ok(1), Ok(2), Err(NavDbError::Unreadable)];
    assert_eq!(give(&bad, 3), (Err(NavDbError::Unreadable), Vec::new()));
    assert_eq!(give(&[], 3), (Ok(false), Vec::new()));
}

#[test]
fn a_database_that_is_not_there_never_says_that_there_is_nothing() {
    let missing = Err(NavDbError::Missing);
    let near = EmptyNavDb.landings_within(HERE, 5.0, 9, &mut |_| Continue(()));
    assert_eq!(near, missing);
    assert_eq!(
        EmptyNavDb.airport("KTST", &mut |_| ()),
        Err(NavDbError::Missing)
    );
    assert_eq!(EmptyNavDb.terrain_ft(HERE), Err(NavDbError::Missing));
    let station = EmptyNavDb.final_station("KTST", "V09");
    assert_eq!(station, Err(NavDbError::Missing));
    assert_eq!(EmptyNavDb.variation_deg(HERE), Err(NavDbError::Missing));
}
