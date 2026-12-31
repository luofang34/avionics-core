// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use std::path::{Path, PathBuf};

use super::{Folders, cycles_in_force_blocking};
use crate::manifest::tests::{BEGIN, CYCLES, cycle, folder};

const DAY_S: i64 = 86_400;
const FAA: (&str, u64) = ("faa_nasr", 0);

#[test]
fn the_next_cycle_waits_until_its_minute() {
    let cycles = tempfile::tempdir().unwrap();
    let names = ["2026-11-26", "2026-12-24", "2027-01-21"];
    let [ended, now, next] = [0, 1, 2].map(|at| cycle(cycles.path(), names[at], CYCLES[at], FAA));
    let [_, christmas_eve, january] = BEGIN;
    for (utc_s, folder) in [
        (christmas_eve - 1, &ended),
        (christmas_eve, &now),
        (january - 7 * DAY_S, &now),
        (january - 1, &now),
        (january, &next),
    ] {
        let chosen = cycles_in_force_blocking(cycles.path(), utc_s);
        assert_eq!(chosen, std::slice::from_ref(folder), "{utc_s}");
    }
}

#[test]
fn a_cycle_that_has_not_begun_is_never_chosen() {
    let cycles = tempfile::tempdir().unwrap();
    let chosen = |utc_s| cycles_in_force_blocking(cycles.path(), utc_s);
    let next = cycle(cycles.path(), "next", CYCLES[2], FAA);
    assert!(chosen(BEGIN[2] - 1).is_empty());
    // Those that have ended are nearer to what holds today, and of them the last.
    cycle(cycles.path(), "older", CYCLES[0], FAA);
    let ended = cycle(cycles.path(), "ended", CYCLES[1], FAA);
    assert_eq!(chosen(BEGIN[2] - 1), [ended.as_path()]);
    assert_eq!(chosen(BEGIN[2]), [next.as_path()]);
    std::fs::remove_dir_all(next).unwrap();
    assert_eq!(chosen(BEGIN[2] + 60 * DAY_S), [ended]);
    let nowhere = cycles_in_force_blocking(&cycles.path().join("none"), BEGIN[2]);
    assert!(nowhere.is_empty());
}

/// Whatever the folders are called, and only among those of one authority.
#[test]
fn the_later_correction_of_a_cycle_comes_first() {
    let cycles = tempfile::tempdir().unwrap();
    let of = |name, authority, number| cycle(cycles.path(), name, CYCLES[1], (authority, number));
    let tenth = of("a", "faa_nasr", 10);
    let ninth = of("b", "faa_nasr", 9);
    let published = of("c", "faa_nasr", 0);
    let abroad = of("d", "nav_canada", 11);
    let chosen = cycles_in_force_blocking(cycles.path(), BEGIN[1]);
    assert_eq!(chosen, [tenth, ninth, published, abroad]);
}

#[test]
fn a_folder_without_a_readable_manifest_is_no_cycle() {
    let cycles = tempfile::tempdir().unwrap();
    let whole = cycle(cycles.path(), "2026-11-26", CYCLES[0], FAA);
    // Each would come last by its name, and none is in the way of the one that is whole.
    std::fs::create_dir_all(cycles.path().join("2026-12-24-a")).unwrap();
    folder(cycles.path(), "2026-12-24-b", "{\"airac_code\": ");
    std::fs::write(cycles.path().join("2027-01-21"), b"no folder").unwrap();
    assert_eq!(cycles_in_force_blocking(cycles.path(), BEGIN[1]), [whole]);
}

fn made(folder: PathBuf) -> PathBuf {
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn folders(root: &Path) -> (Folders, PathBuf, PathBuf) {
    let folders = Folders {
        named: None,
        of_programs: Some(root.join("programs")),
        home: Some(root.join("home")),
    };
    let own = made(root.join("programs/Simulate/navdata"));
    let built = made(root.join("home/Flightbag/dist/cycles"));
    (folders, own, built)
}

#[test]
fn the_users_own_folder_comes_first_whatever_its_cycle() {
    let root = tempfile::tempdir().unwrap();
    let (folders, own, built) = folders(root.path());
    let dist = root.path().join("home/Flightbag/dist");
    let now = cycle(&built, "now", CYCLES[1], FAA);
    // Nobody can tell its cycle, then it is an old one.
    assert_eq!(
        folders.places_blocking(BEGIN[1]),
        [own.clone(), now.clone(), dist.clone()]
    );
    cycle(&own, ".", CYCLES[0], FAA);
    assert_eq!(
        folders.places_blocking(BEGIN[1]),
        [own, now.clone(), dist.clone()]
    );
    let named = made(root.path().join("named"));
    let other = Folders {
        named: Some(named.clone()),
        ..folders.clone()
    };
    assert_eq!(
        other.places_blocking(BEGIN[1]),
        [named, now.clone(), dist.clone()]
    );
    let gone = Folders {
        named: Some(root.path().join("gone")),
        ..folders
    };
    assert_eq!(gone.places_blocking(BEGIN[1]), [now, dist]);
}

#[test]
fn a_correction_of_the_users_own_cycle_comes_before_it() {
    let root = tempfile::tempdir().unwrap();
    let (folders, own, built) = folders(root.path());
    let dist = root.path().join("home/Flightbag/dist");
    cycle(&own, ".", CYCLES[1], ("faa_nasr", 1));
    let published = cycle(&built, "a", CYCLES[1], ("faa_nasr", 0));
    let corrected = cycle(&built, "b", CYCLES[1], ("faa_nasr", 2));
    let abroad = cycle(&built, "c", CYCLES[1], ("nav_canada", 5));
    let places = folders.places_blocking(BEGIN[1]);
    assert_eq!(places, [corrected, own, published, abroad, dist]);
}

#[test]
fn a_computer_without_any_of_them_has_no_place() {
    assert!(Folders::default().places_blocking(BEGIN[1]).is_empty());
    let root = tempfile::tempdir().unwrap();
    let nothing = Folders {
        named: None,
        of_programs: Some(root.path().to_owned()),
        home: Some(root.path().to_owned()),
    };
    assert!(nothing.places_blocking(BEGIN[1]).is_empty());
}

#[test]
fn flightbag_dist_is_the_last_fallback_without_duplicates() {
    let root = tempfile::tempdir().unwrap();
    let (folders, own, built) = folders(root.path());
    let now = cycle(&built, "now", CYCLES[1], FAA);
    let dist = made(root.path().join("home/Flightbag/dist"));
    assert_eq!(
        folders.places_blocking(BEGIN[1]),
        [own.clone(), now.clone(), dist.clone()]
    );
    // When named directly it is not listed a second time at the end.
    let named_dist = Folders {
        named: Some(dist.clone()),
        ..folders.clone()
    };
    assert_eq!(named_dist.places_blocking(BEGIN[1]), [dist.clone(), now]);
    // When nothing else exists, the fallback alone is returned.
    let only_dist = Folders {
        named: None,
        of_programs: None,
        home: Some(root.path().join("home")),
    };
    std::fs::remove_dir_all(&built).unwrap();
    assert_eq!(only_dist.places_blocking(BEGIN[1]), [dist]);
    // A missing dist directory is omitted.
    std::fs::remove_dir_all(root.path().join("home/Flightbag/dist")).unwrap();
    assert!(only_dist.places_blocking(BEGIN[1]).is_empty());
}
