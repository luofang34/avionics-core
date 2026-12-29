// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use std::path::{Path, PathBuf};

use super::{ManifestError, instant, read_blocking};

/// Three cycles that follow each other, as they are published: from when until when.
pub(crate) const CYCLES: [[&str; 2]; 3] = [
    ["2026-11-26T09:01:00Z", "2026-12-24T09:01:00Z"],
    ["2026-12-24T09:01:00Z", "2027-01-21T09:01:00Z"],
    ["2027-01-21T09:01:00Z", "2027-02-18T09:01:00Z"],
];
/// When each of them begins, seconds from 1970.
pub(crate) const BEGIN: [i64; 3] = [1_795_683_660, 1_798_102_860, 1_800_522_060];

/// The folder `name` in `cycles` with `text` as its manifest.
pub(crate) fn folder(cycles: &Path, name: &str, text: &str) -> PathBuf {
    let folder = cycles.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("manifest.json"), text).unwrap();
    folder
}

/// A folder with a cycle of `authority` that was corrected so many times.
pub(crate) fn cycle(
    cycles: &Path,
    name: &str,
    [from, until]: [&str; 2],
    (authority, corrected): (&str, u64),
) -> PathBuf {
    let correction = match corrected {
        0 => String::new(),
        number => format!(r#", "correction": {{"number": {number}, "reason": "a runway"}}"#),
    };
    let text = format!(
        r#"{{"effective_from_utc": "{from}", "effective_until_utc": "{until}",
        "upstream_nasr": {{"authority": "{authority}"}}{correction}}}"#
    );
    folder(cycles, name, &text)
}

#[test]
fn a_moment_is_read_as_it_is_published() {
    for ([from, _], begins) in CYCLES.into_iter().zip(BEGIN) {
        assert_eq!(instant(from).map(|(utc_s, _)| utc_s), Some(begins));
    }
    assert_eq!(instant("1970-01-01T00:00:00Z"), Some((0, [1970, 1, 1])));
    let leap_day = instant("2028-02-29T00:00:01Z");
    assert_eq!(leap_day, Some((1_835_395_201, [2028, 2, 29])));
    for wrong in [
        "",
        "2026-12-24",
        "2026-12-24T09:01:00",
        "2026-12-24T24:00:00Z",
        "2026-13-01T00:00:00Z",
        "2026-02-29T00:00:00Z",
        "2100-02-29T00:00:00Z",
        "2026-12-00T00:00:00Z",
        "2026-12-24-1T00:00:00Z",
    ] {
        assert_eq!(instant(wrong), None, "{wrong}");
    }
}

#[test]
fn a_manifest_says_whose_it_is_and_how_often_it_was_corrected() {
    let cycles = tempfile::tempdir().unwrap();
    let first = cycle(cycles.path(), "a", CYCLES[1], ("faa_nasr", 0));
    let second = cycle(cycles.path(), "b", CYCLES[1], ("faa_nasr", 2));
    let next = cycle(cycles.path(), "c", CYCLES[2], ("faa_nasr", 3));
    let other = cycle(cycles.path(), "d", CYCLES[1], ("nav_canada", 3));
    let [first, second, next, other] =
        [first, second, next, other].map(|folder| read_blocking(&folder).unwrap());
    assert_eq!(first.first_day, [2026, 12, 24]);
    assert_eq!(first.window, [BEGIN[1], BEGIN[2]]);
    assert!(second.corrects(&first) && !first.corrects(&second));
    assert!(!first.corrects(&first));
    assert!(!next.corrects(&first), "another cycle");
    assert!(!other.corrects(&first), "another authority");
}

/// The manifest of the waypoints names its authority in another place, and counts first.
#[test]
fn the_manifest_of_the_waypoints_counts_before_that_of_the_edition() {
    let cycles = tempfile::tempdir().unwrap();
    let both = cycle(cycles.path(), "a", CYCLES[0], ("faa_nasr", 0));
    let [from, until] = CYCLES[1];
    let of_waypoints = format!(
        r#"{{"authority": "faa_nasr_waypoints",
        "effective_from_utc": "{from}", "effective_until_utc": "{until}"}}"#
    );
    let name = "waypoints_faa_nasr_waypoints.json";
    std::fs::write(both.join(name), of_waypoints).unwrap();
    let read = read_blocking(&both).unwrap();
    assert_eq!(read.authority.as_deref(), Some("faa_nasr_waypoints"));
    assert_eq!(read.first_day, [2026, 12, 24]);
}

#[test]
fn each_name_of_a_manifest_is_known_and_the_first_of_them_counts() {
    let cycles = tempfile::tempdir().unwrap();
    let [from, until] = CYCLES[1];
    // From the last to the first, so that each new one takes the place of those before it.
    for (day, name) in (10..).zip([
        "manifest.json",
        "flightbag_nasr_manifest.json",
        "waypoints_faa_nasr_waypoints.json",
    ]) {
        let from = from.replace("-24T", &format!("-{day}T"));
        let text =
            format!(r#"{{"effective_from_utc": "{from}", "effective_until_utc": "{until}"}}"#);
        std::fs::write(cycles.path().join(name), text).unwrap();
        let read = read_blocking(cycles.path()).unwrap();
        assert_eq!(read.first_day, [2026, 12, day], "{name}");
    }
}

#[test]
fn a_manifest_that_says_no_time_is_refused_and_named() {
    let cycles = tempfile::tempdir().unwrap();
    let [from, until] = CYCLES[1];
    let of_time = |from: &str, until: &str| {
        format!(r#"{{"effective_from_utc": "{from}", "effective_until_utc": "{until}"}}"#)
    };
    let read = |name, text: &str| read_blocking(&folder(cycles.path(), name, text));
    let cut = read("cut", "{\"effective_from_utc\": ");
    assert!(matches!(cut, Err(ManifestError::Unreadable { .. })));
    let silent = read("silent", "{}");
    assert!(matches!(silent, Err(ManifestError::Unreadable { .. })));
    let backwards = read("backwards", &of_time(until, from));
    assert!(matches!(backwards, Err(ManifestError::Window { .. })));
    let days = read("days", &of_time("2026-12-24", "2027-01-21")).unwrap_err();
    assert!(days.to_string().contains("days"), "{days}");
    let nothing = read_blocking(&cycles.path().join("nothing"));
    assert!(matches!(nothing, Err(ManifestError::None { .. })));
}
