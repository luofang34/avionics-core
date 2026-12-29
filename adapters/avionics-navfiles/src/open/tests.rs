// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{NavDb, NavDbError, PointKind};
use avionics_navpacks::Packs;
use flightbag_core::AirportDatabase;
use flightbag_core::waypoints::{KIND_VOR, SIMWPT01_MAGIC};

use super::open_blocking;
use crate::manifest::tests::{BEGIN, CYCLES, cycle};

const HERE: LatLon = LatLon::new(40.0, -75.0);
const FAA: (&str, u64) = ("faa_nasr", 0);
/// The day before the first of the cycles, on which no airports are in force.
const BEFORE: i64 = BEGIN[0] - 86_400;

const NAME: &[u8; 6] = b"Meadow";

/// A pack of one range, `ident`, at [`HERE`]. Its name comes last.
fn waypoints(ident: &[u8; 3]) -> Vec<u8> {
    let mut pack = SIMWPT01_MAGIC.to_vec();
    pack.extend(1_u32.to_le_bytes());
    pack.extend(1_u32.to_le_bytes());
    pack.extend(ident);
    pack.extend([0; 5]);
    pack.extend([KIND_VOR, 6]);
    pack.extend(b"DE");
    pack.extend(40_000_000_i32.to_le_bytes());
    pack.extend((-75_000_000_i32).to_le_bytes());
    pack.extend(0_u32.to_le_bytes());
    pack.extend(NAME);
    pack
}

/// A pack with `how_many` of the program's own airports, good from `first_day`.
fn some_airports(first_day: [u16; 3], how_many: usize) -> Vec<u8> {
    let built_in = flightbag_airports::decode_builtin().unwrap();
    let american = |record: &&flightbag_core::airport::AirportRecord| {
        record.authority == flightbag_core::AuthoritySource::FaaNasr
    };
    let records = built_in.records().iter().filter(american).take(how_many);
    let mut records: Vec<_> = records.cloned().collect();
    for record in &mut records {
        record.effective_ymd = first_day;
    }
    let some = AirportDatabase::from_records(records);
    some.to_pack_bytes().unwrap()
}

/// The text file of `cycle` with one airport, whose departure is called `departure`.
fn procedures(cycle: &str, departure: &str) -> Vec<u8> {
    let airport = "SQQQP QAAAQQA        0          N40000000W075000000";
    let leg = format!("SQQQP QAAAQQD{departure}5      010QAAA QQPA0        IF");
    let first = format!("HDR01FAACIFP18         P01320000002{cycle}");
    let lines = [first.as_str(), airport, &leg].map(|line| format!("{line:132}\r\n"));
    lines.concat().into_bytes()
}

/// The departures of the airport, or why there are none.
fn departures(packs: &Packs) -> Result<String, NavDbError> {
    let mut departures = Vec::new();
    packs.procedures("QAAA", 9, &mut |head| {
        departures.push(head.title.to_string());
        ControlFlow::Continue(())
    })?;
    Ok(departures.join(" "))
}

fn write(folder: &Path, name: &str, bytes: &[u8]) {
    std::fs::write(folder.join(name), bytes).unwrap();
}

/// The names of the ranges, and the cycle of each pack.
fn told(packs: &Packs) -> (Vec<String>, Vec<String>) {
    let mut ranges = Vec::new();
    let asked = packs.nearest(PointKind::Vor, HERE, 9, &mut |point| {
        ranges.push(point.ident.to_string());
        ControlFlow::Continue(())
    });
    assert!(asked.is_ok() || asked == Err(NavDbError::Missing));
    let mut cycles = Vec::new();
    let asked = packs.editions(&mut |edition| {
        // bounded: a field with this name, not the iterator.
        cycles.push(edition.cycle.to_string());
        ControlFlow::Continue(())
    });
    assert!(asked.is_ok());
    (ranges, cycles)
}

fn airports(packs: &Packs) -> usize {
    let mut airports = 0;
    let asked = packs.nearest(PointKind::Airport, HERE, usize::MAX, &mut |_| {
        airports += 1;
        ControlFlow::Continue(())
    });
    assert!(asked.is_ok());
    airports
}

#[test]
fn a_pack_is_of_the_cycle_that_the_manifest_beside_it_names() {
    let root = tempfile::tempdir().unwrap();
    let dated = cycle(root.path(), "dated", CYCLES[1], FAA);
    write(&dated, "nasr_waypoints.bin", &waypoints(b"QAA"));
    let opened = open_blocking(&[dated], BEGIN[1]).unwrap();
    let (ranges, cycles) = told(&opened);
    assert_eq!(ranges, ["QAA"]);
    assert_eq!(cycles[1], "2613");
    write(root.path(), "nasr_waypoints.bin", &waypoints(b"QAB"));
    let opened = open_blocking(&[root.path().to_owned()], BEGIN[1]).unwrap();
    let (ranges, cycles) = told(&opened);
    assert_eq!((ranges, &*cycles[1]), (vec!["QAB".to_owned()], ""));
}

/// The folder `none` has no file. In `short` only the name is gone, and there is no sum to tell. The
/// sum of `changed` is another's, and that of `garbled` is no text.
#[test]
fn the_first_folder_that_has_a_sound_one_counts() {
    let root = tempfile::tempdir().unwrap();
    let named = |name| cycle(root.path(), name, CYCLES[1], FAA);
    let places = [
        "none", "cut", "short", "changed", "garbled", "whole", "later",
    ]
    .map(named);
    let pack = waypoints(b"QAA");
    write(&places[1], "nasr_waypoints.bin", &pack[..9]);
    write(&places[2], "nasr_waypoints.bin", &pack[..pack.len() - 1]);
    write(&places[3], "nasr_waypoints.bin", &pack);
    let sum = format!("{}  nasr_waypoints.bin\n", "0".repeat(64));
    write(&places[3], "nasr_waypoints.bin.sha256", sum.as_bytes());
    write(&places[4], "nasr_waypoints.bin", &pack);
    write(&places[4], "nasr_waypoints.bin.sha256", &[0xff, 0xfe]);
    write(&places[5], "nasr_waypoints.bin", &waypoints(b"QAB"));
    write(&places[6], "nasr_waypoints.bin", &waypoints(b"QAC"));
    let (ranges, _) = told(&open_blocking(&places, BEGIN[1]).unwrap());
    assert_eq!(ranges, ["QAB"]);
}

#[test]
fn the_airports_are_the_newer_ones_that_are_in_force() {
    let root = tempfile::tempdir().unwrap();
    let place = [root.path().to_owned()];
    let within = airports(&open_blocking(&[], BEGIN[1]).unwrap());
    assert!(within > 1_000, "{within}");
    write(
        root.path(),
        "global_airports.bin",
        &some_airports([2027, 1, 21], 1),
    );
    for (utc_s, expected) in [(BEGIN[2] - 1, within), (BEGIN[2], 1), (BEFORE, 1)] {
        let found = airports(&open_blocking(&place, utc_s).unwrap());
        assert_eq!(found, expected, "{utc_s}");
    }
    write(
        root.path(),
        "global_airports.bin",
        &some_airports([2025, 12, 25], 1),
    );
    let found = airports(&open_blocking(&place, BEGIN[1]).unwrap());
    assert_eq!(found, within, "an older one does not take their place");
    write(root.path(), "global_airports.bin", b"damaged");
    let found = airports(&open_blocking(&place, BEGIN[2]).unwrap());
    assert_eq!(found, within);
}

/// The first folder has older ones than the program, the next ones that have not begun.
#[test]
fn the_airports_of_a_later_folder_count_where_they_are_newer() {
    let root = tempfile::tempdir().unwrap();
    let places = ["old", "next", "now", "same"].map(|name| {
        let folder = root.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    });
    let days = [
        [2025, 12, 25],
        [2027, 1, 21],
        [2026, 12, 24],
        [2026, 12, 24],
    ];
    for (at, (folder, day)) in places.iter().zip(days).enumerate() {
        write(folder, "global_airports.bin", &some_airports(day, at + 1));
    }
    let found = |utc_s| airports(&open_blocking(&places, utc_s).unwrap());
    assert_eq!(found(BEGIN[1]), 3, "of two that are equally new the first");
    assert_eq!(found(BEGIN[2]), 2);
}

#[test]
fn without_any_file_there_are_the_airports_of_the_program_alone() {
    let opened = open_blocking(&[], BEGIN[1]).unwrap();
    let (ranges, cycles) = told(&opened);
    assert!(ranges.is_empty());
    assert_eq!(cycles.len(), 1);
}

/// What the log warns of when these are opened.
///
/// While there is one log alone, a thread without a log that comes to a warning first switches it off
/// for all. So the threads of the other tests get one that nobody reads.
fn warned(places: &[PathBuf], utc_s: i64) -> String {
    let unread = tracing_subscriber::fmt().with_writer(std::io::sink);
    unread.try_init().ok();
    let folder = tempfile::tempdir().unwrap();
    let log = folder.path().join("log");
    let of_warnings = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_writer(Arc::new(std::fs::File::create(&log).unwrap()))
        .finish();
    let opened = tracing::subscriber::with_default(of_warnings, || open_blocking(places, utc_s));
    assert!(opened.is_ok());
    std::fs::read_to_string(log).unwrap()
}

/// They are used all the same, because older ones are better than none.
#[test]
fn an_edition_that_has_ended_is_a_warning() {
    let root = tempfile::tempdir().unwrap();
    let place = [cycle(root.path(), "dated", CYCLES[1], FAA)];
    write(&place[0], "nasr_waypoints.bin", &waypoints(b"QAA"));
    let of_the_day = some_airports([2026, 12, 24], 1);
    write(&place[0], "global_airports.bin", &of_the_day);
    let (airports, navaids) = ("the airports are not", "the navaids and fixes are not");
    let last = BEGIN[2] - 1;
    for (utc_s, has_ended) in [(BEGIN[1], false), (last, false), (BEGIN[2], true)] {
        let log = warned(&place, utc_s);
        let told = [airports, navaids].map(|words| log.contains(words));
        assert_eq!(told, [has_ended; 2], "{log}");
    }
    // Those of the program are as old as the program.
    assert!(warned(&[], BEGIN[2]).contains(airports));
    std::fs::remove_file(place[0].join("manifest.json")).unwrap();
    let log = warned(&place, BEGIN[1]);
    assert!(log.contains("nobody can tell of which cycle"), "{log}");
}

#[test]
fn the_procedures_are_the_newest_that_have_begun() {
    let root = tempfile::tempdir().unwrap();
    let places = ["none", "old", "next", "now", "same"].map(|name| {
        let folder = root.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    });
    let files = [
        ("2612", "OLDDD1"),
        ("2701", "NEXTT1"),
        ("2613", "NOWWW1"),
        ("2613", "SAMEE1"),
    ];
    for (folder, (cycle, departure)) in places[1..].iter().zip(files) {
        write(folder, "FAACIFP18", &procedures(cycle, departure));
    }
    let found = |places: &[PathBuf], utc_s| departures(&open_blocking(places, utc_s).unwrap());
    let told = |departure: &str| Ok(departure.to_owned());
    assert_eq!(found(&places, BEGIN[0]), told("OLDDD1"));
    assert_eq!(found(&places, BEGIN[1]), told("NOWWW1"));
    assert_eq!(found(&places, BEGIN[2]), told("NEXTT1"));
    // What has not begun is better than nothing.
    assert_eq!(found(&places[2..3], BEGIN[0]), told("NEXTT1"));
    let missing = Err(NavDbError::Missing);
    assert_eq!(found(&places[..1], BEGIN[1]), missing);
    assert_eq!(found(&[], BEGIN[1]), missing);
    let cycles = told_cycles(&places, BEGIN[1]);
    assert_eq!(cycles.last().map(String::as_str), Some("2613"));
}

fn told_cycles(places: &[PathBuf], utc_s: i64) -> Vec<String> {
    told(&open_blocking(places, utc_s).unwrap()).1
}

/// In `cut` the last record is gone, and the sum of `changed` is another's.
#[test]
fn damaged_procedures_give_way_to_older_ones() {
    let root = tempfile::tempdir().unwrap();
    let places = ["cut", "changed", "older", "oldest"].map(|name| {
        let folder = root.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    });
    let newest = procedures("2701", "NEWWW1");
    write(&places[0], "FAACIFP18", &newest[..newest.len() - 134]);
    write(&places[1], "FAACIFP18", &newest);
    let sum = format!("{}  FAACIFP18\n", "0".repeat(64));
    write(&places[1], "FAACIFP18.sha256", sum.as_bytes());
    write(&places[2], "FAACIFP18", &procedures("2613", "OLDER1"));
    write(&places[3], "FAACIFP18", &procedures("2612", "OLDES1"));
    let opened = open_blocking(&places, BEGIN[2]).unwrap();
    assert_eq!(departures(&opened), Ok("OLDER1".to_owned()));
    let log = warned(&places, BEGIN[2]);
    for reason in ["has 1 records, and not 2", "the sum of the text file"] {
        assert!(log.contains(reason), "{reason}: {log}");
    }
}

#[test]
fn procedures_out_of_force_are_a_warning() {
    let root = tempfile::tempdir().unwrap();
    let place = [root.path().to_owned()];
    let warning = "the procedures are not known to be in force";
    assert!(warned(&place, BEGIN[1]).contains("there are no procedures"));
    write(&place[0], "FAACIFP18", &procedures("2613", "NOWWW1"));
    let is_warned = |utc_s| warned(&place, utc_s).contains(warning);
    let moments = [BEGIN[1] - 1, BEGIN[1], BEGIN[2] - 1, BEGIN[2]];
    assert_eq!(moments.map(is_warned), [true, false, false, true]);
}
