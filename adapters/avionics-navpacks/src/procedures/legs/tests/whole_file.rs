// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Every leg of a whole cycle, which is too large to keep with the sources. The text file is
//! looked for in the folder that `SIMULATE_NAVDATA_DIR` names, and nothing is tested without it.

use alloc::borrow::ToOwned;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};
use std::path::Path as FilePath;
use std::time::Instant;

use avionics_base::earth::{LatLon, wrap_180, wrap_360};
use avionics_base::legs::{Begin, End, Leg, Pace, Path, Row, Segment, Turning, Wind};
use avionics_base::navdata::ProcedureKind;

use super::super::coding::LegProblem;
use super::super::{LEG_COLUMNS, ProcedureName, PublishedLegs, Route, phase_of, shown, text};
use crate::procedures::error::ProcedureError;
use crate::procedures::{ENROUTE_PHASE, RUNWAY_PHASE};

/// No piece begins farther than this from the end of the one before, nautical miles.
const GAP_NM: f64 = 1e-6;
/// No piece leaves in another direction than the one before it came in, but for this,
/// degrees: courses are published to a tenth, places to a hundredth of a second.
const KINK_DEG: f64 = 2.0;
/// No leg that goes straight turns farther, degrees: to a published side as far as such a turn may
/// go, onto the line, and off it at the next fix.
const TURN_DEG: f64 = 315.0 + 45.0 + 60.0;

pub(super) fn whole_file() -> Option<Vec<u8>> {
    let folder = std::env::var_os("SIMULATE_NAVDATA_DIR")?;
    let path = FilePath::new(&folder).join("FAACIFP18");
    let is_there = path.is_file();
    is_there.then(|| std::fs::read(path).expect("it is readable"))
}

const fn kind(name: ProcedureName) -> ProcedureKind {
    match name.part {
        b'D' => ProcedureKind::Departure,
        b'E' => ProcedureKind::Arrival,
        _ => ProcedureKind::Approach,
    }
}

impl PublishedLegs {
    /// Every way through a procedure: each runway end with each transition, and those that
    /// do without.
    pub(super) fn ways(&self, name: ProcedureName) -> Vec<(Option<String>, Option<String>)> {
        let idents = |phase| {
            let records = self.records_of(name);
            let of_phase = records.filter(|record| phase_of(name.part, record) == phase);
            let idents: BTreeSet<String> = of_phase
                .map(|record| text(record, 20, 25).to_owned())
                .collect();
            let or_none = if idents.is_empty() || phase == ENROUTE_PHASE {
                vec![None]
            } else {
                Vec::new()
            };
            or_none.into_iter().chain(idents.into_iter().map(Some))
        };
        idents(RUNWAY_PHASE)
            .flat_map(|runway| {
                idents(ENROUTE_PHASE).map(move |transition| (runway.clone(), transition))
            })
            .collect()
    }
}

/// What reading all legs came to.
#[derive(Debug, Default)]
struct Read {
    /// By the letters of their kind.
    legs: BTreeMap<String, usize>,
    unreadable: usize,
}

impl Read {
    fn read(&mut self, published: &PublishedLegs, name: ProcedureName) {
        for record in published.records_of(name) {
            let letters = text(record, 47, 49);
            match published.leg(name, record, None) {
                Ok(read) => {
                    assert_eq!(read.leg.code().letters(), letters);
                    let of_kind = self.legs.entry(letters.to_owned()).or_default();
                    *of_kind = of_kind.wrapping_add(1);
                }
                Err(ProcedureError::Leg {
                    airport,
                    procedure,
                    sequence,
                    source: source @ LegProblem::Place { .. },
                }) => {
                    tracing::info!("{airport} {procedure} {sequence} {letters}: {source}");
                    self.unreadable = self.unreadable.wrapping_add(1);
                }
                // What a file does not have cannot be flown to. Anything else would be read
                // wrongly here.
                Err(other) => panic!("{other}: {other:?}"),
            }
        }
    }
}

/// What drawing all procedures came to.
#[derive(Debug, Default)]
struct Drawn {
    ways: usize,
    legs: usize,
    pieces: usize,
    gap_nm: f64,
    longest_nm: f64,
    kink_deg: f64,
    kink_at: String,
    /// Legs that no line was drawn for, by the letters of their kind.
    without: BTreeMap<&'static str, usize>,
    /// Legs whose way has more pieces than there is room for.
    too_long: Vec<String>,
    /// Legs that never come to the line, the distance or the bearing they are to end at, by
    /// the letters of their kind: only the crew ends them.
    unmet: BTreeMap<&'static str, usize>,
    /// Legs that lead past the line of the next one, by the letters of their kind: how many,
    /// and after how many of them the next leg still flies that line before its fix.
    missed: BTreeMap<&'static str, (usize, usize)>,
    /// Procedure turns that leave the distance they are to stay in, with that distance and
    /// how far they go, nautical miles.
    outside: BTreeMap<String, (f64, f64)>,
    /// Ways drawn from their first leg to their last.
    whole: usize,
    /// The leg of each kind that turns the farthest, degrees.
    turns: BTreeMap<&'static str, (f64, String)>,
}

impl Drawn {
    fn draw(&mut self, name: ProcedureName, legs: &[Leg], begin: Begin, pace: &Pace) {
        self.ways = self.ways.wrapping_add(1);
        let mut begin = begin;
        let mut is_whole = true;
        for (index, leg) in legs.iter().enumerate() {
            self.legs = self.legs.wrapping_add(1);
            let row = Row::of(leg, legs.get(index + 1), &begin, pace);
            if row.is_err() {
                let (airport, ident) = (shown(&name.airport), shown(&name.ident));
                self.too_long.push(format!("{airport} {ident} {index}"));
            }
            let Some(row) = row.ok().flatten() else {
                let without = self.without.entry(leg.code().letters()).or_default();
                *without = without.wrapping_add(1);
                is_whole = false;
                // As if the next leg were the first.
                let at = leg.fix().map_or(begin.at, |fix| fix.at);
                begin = Begin::from(at, begin.course_deg);
                continue;
            };
            let (airport, ident) = (shown(&name.airport), shown(&name.ident));
            let letters = leg.code().letters();
            let name = format!("{airport} {ident} {index} {letters}");
            self.measure(&begin, &row, &name);
            if let (Path::Reversal { within_nm, .. }, Some(fix)) = (leg.path(), leg.fix()) {
                let far_nm = farthest_nm(&row, fix.at);
                if far_nm > *within_nm {
                    self.outside.insert(name.clone(), (*within_nm, far_nm));
                }
            }
            let turns = row.segments.iter().map(|piece| piece.turned_deg().abs());
            let turned_deg = turns.sum();
            let most = self.turns.entry(letters).or_default();
            if turned_deg > most.0 {
                *most = (turned_deg, name);
            }
            if row.open && !matches!(leg.end(), End::Altitude(_) | End::Crew) {
                let unmet = self.unmet.entry(letters).or_default();
                *unmet = unmet.wrapping_add(1);
                // Only one that leads to no line of its own is left to the crew.
                let next = legs.get(index + 1).map(Leg::path);
                assert!(
                    !matches!(next, Some(Path::Course { .. })),
                    "{airport} {ident}"
                );
            }
            let next = legs.get(index + 1).filter(|_| row.missed);
            if let Some(next) = next {
                // One that is too long is counted when its own turn comes.
                let row = Row::of(next, legs.get(index + 2), &row.next, pace);
                let row = row.ok().flatten();
                let missed = self.missed.entry(letters).or_default();
                missed.0 = missed.0.wrapping_add(1);
                missed.1 += usize::from(row.is_some_and(|row| comes_to_line(next, &row)));
            }
            begin = row.next;
        }
        self.whole += usize::from(is_whole);
    }

    fn measure(&mut self, begin: &Begin, row: &Row, name: &str) {
        let (mut at, mut course_deg) = (begin.at, begin.course_deg);
        for segment in &row.segments {
            let length_nm = segment.length_nm();
            assert!(length_nm.is_finite() && length_nm > 0.0, "{name}");
            let gap_nm = at.distance_nm(segment.start());
            assert!(gap_nm < GAP_NM, "{name}: a gap of {gap_nm}");
            let kink_deg = wrap_180(segment.course_at(0.0) - course_deg).abs();
            // Behind a leg without a line it is not known where the aircraft comes from.
            if kink_deg > self.kink_deg && begin.fix.is_some() {
                self.kink_deg = kink_deg;
                name.clone_into(&mut self.kink_at);
            }
            self.gap_nm = self.gap_nm.max(gap_nm);
            self.longest_nm = self.longest_nm.max(length_nm);
            self.pieces = self.pieces.wrapping_add(1);
            (at, course_deg) = (segment.end(), segment.end_course_deg());
        }
        // It is known where the leg ends, and the next begins there.
        assert!(row.next.at.distance_nm(at) < GAP_NM, "{name}");
    }
}

/// Whether `row` is flown on the published line of `leg` before its fix.
fn comes_to_line(leg: &Leg, row: &Row) -> bool {
    let (Path::Course { deg, .. }, Some(fix)) = (leg.path(), leg.fix()) else {
        return false;
    };
    row.segments.iter().any(|piece| {
        let is_line = matches!(piece, Segment::Line { .. });
        let about = piece.end().about(fix.at, *deg);
        let off_deg = wrap_180(piece.end_course_deg() - deg);
        is_line && off_deg.abs() < 0.5 && about.across_nm.abs() < 0.05 && about.along_nm < 0.05
    })
}

/// How far from the fix `at` a way comes once it has been there, nautical miles.
fn farthest_nm(row: &Row, at: LatLon) -> f64 {
    let mut ends = row.segments.iter().map(Segment::end);
    let over = ends.position(|end| end.distance_nm(at) < 0.05);
    let behind = row.segments.iter().skip(over.map_or(0, |piece| piece + 1));
    let places = behind.flat_map(|piece| {
        (0..=40).map(move |step| piece.place(piece.length_nm() * f64::from(step) / 40.0))
    });
    places
        .map(|place| place.distance_nm(at))
        .fold(0.0, f64::max)
}

/// Where the first of `legs` is begun, and how: a departure at the end of its runway where
/// it takes off, anything else six miles before its first fix.
fn takes_up(legs: &[Leg], runway: Option<LatLon>) -> Begin {
    let mut fixes = legs.iter().filter_map(Leg::fix).map(|fix| fix.at);
    // A departure can be headings alone, which lead on from any place.
    let first = fixes.next().unwrap_or(LatLon::new(40.0, -75.0));
    let course_deg = match legs.first().map(Leg::path) {
        Some(Path::Course { deg, .. } | Path::Heading { deg }) => *deg,
        _ => fixes
            .find(|fix| fix.distance_nm(first) > 0.1)
            .map_or(0.0, |next| first.course_deg(next)),
    };
    let before = first.moved(wrap_360(course_deg + 180.0), 6.0);
    let mut begin = Begin::from(runway.unwrap_or(before), course_deg);
    // The first climb of a departure begins on the ground, whose height is not known here.
    let climb_ft = legs.iter().find_map(|leg| match leg.end() {
        End::Altitude(ft) => Some(ft - 400.0),
        _ => None,
    });
    begin.altitude_ft = runway.and(climb_ft).or(Some(3_000.0));
    begin
}

impl PublishedLegs {
    /// Where the aircraft begins that takes off by `transition` of `airport`. A transition
    /// for parallel runways is flown from one of them.
    fn runway(&self, name: ProcedureName, transition: Option<&str>) -> Option<LatLon> {
        let ident = transition.filter(|ident| name.part == b'D' && ident.starts_with("RW"))?;
        let number = ident.trim_end_matches(char::is_alphabetic);
        let sides = [ident.to_owned(), format!("{number}L"), format!("{number}R")];
        sides.iter().find_map(|ident| {
            self.places
                .fix(*b"PG", ident.as_bytes(), *b"  ", name.airport)
        })
    }
}

/// The pace of a light aircraft in a west wind.
const fn pace(airspeed_kt: f64, wind_kt: f64) -> Pace {
    Pace {
        airspeed_kt,
        wind: Wind {
            from_deg: 270.0,
            kt: wind_kt,
        },
        climb_ft_nm: 300.0,
        limit_deg: 25.0,
        turning: Turning {
            bank_deg: 15.0,
            steep_deg: 30.0,
            margin_deg: 3.0,
            most_deg: 120.0,
            most_nm: 5.0,
            join_deg: 45.0,
        },
    }
}

#[test]
fn every_leg_of_a_cycle_is_read_and_drawn() {
    tracing_subscriber::fmt().with_test_writer().try_init().ok();
    let Some(bytes) = whole_file() else {
        tracing::info!("skipped: there is no text file of a whole cycle");
        return;
    };
    let start = Instant::now();
    let published = PublishedLegs::read(&bytes).expect("the file is readable");
    let names: BTreeSet<ProcedureName> = published.procedures.keys().copied().collect();
    let records = published.records.len() / LEG_COLUMNS;
    let took = start.elapsed();
    tracing::info!("{} procedures, {records} legs in {took:.2?}", names.len());

    let mut read = Read::default();
    for name in &names {
        read.read(&published, *name);
    }
    tracing::info!("{read:?}");
    assert_eq!(read.legs.values().sum::<usize>() + read.unreadable, records);

    // With the least distance a procedure turn has room in: five miles are for slow aircraft,
    // and less than that is a slip in the file, where the chart prints ten times as much.
    for (airspeed_kt, wind_kt, room_nm) in [
        (90.0, 0.0, 5.0),
        (90.0, 20.0, 5.0),
        (140.0, 0.0, 10.0),
        (140.0, 20.0, 10.0),
        (180.0, 0.0, 10.0),
    ] {
        let pace = pace(airspeed_kt, wind_kt);
        let mut drawn = Drawn::default();
        for name in &names {
            for (runway, transition) in published.ways(*name) {
                let route = Route {
                    runway: runway.as_deref(),
                    transition: transition.as_deref(),
                };
                let (airport, ident) = (shown(&name.airport), shown(&name.ident));
                match published.of(&airport, kind(*name), &ident, route) {
                    Ok(legs) => {
                        let legs: Vec<_> = legs.into_iter().map(|to| to.leg).collect();
                        let from = published.runway(*name, route.runway);
                        drawn.draw(*name, &legs, takes_up(&legs, from), &pace);
                    }
                    Err(error) => assert!(matches!(error, ProcedureError::Leg { .. })),
                }
            }
        }
        tracing::info!("{airspeed_kt} kt, wind {wind_kt} kt: {drawn:?}");
        assert!(drawn.kink_deg < KINK_DEG, "{}", drawn.kink_at);
        for (letters, (turned_deg, name)) in &drawn.turns {
            let is_bent = matches!(*letters, "AF" | "RF" | "HA" | "HF" | "HM" | "PI");
            assert!(is_bent || *turned_deg < TURN_DEG, "{name}");
        }
        for (name, (within_nm, far_nm)) in &drawn.outside {
            assert!(*within_nm < room_nm, "{name}: {far_nm}");
        }
        assert_eq!(drawn.too_long, Vec::<String>::new());
        assert_eq!(drawn.without, BTreeMap::new());
        assert_eq!(drawn.whole, drawn.ways);
    }
}
