// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Files of which not everything can be read.

use std::collections::BTreeMap;

use serde_json::json;

use super::*;
use crate::MemoryError;

#[test]
fn an_entry_that_is_damaged_is_lost_whole_and_alone_and_is_named() {
    let damaged = [
        json!(7),
        json!({ "khz": 118_100 }),
        json!({ "khz": "118.1", "volume": 0.35 }),
    ];
    for entry in damaged {
        let folder = tempfile::tempdir().unwrap();
        let mut text = serde_json::to_value(BOTH).unwrap();
        text["upper"] = entry.clone();
        let text = text.to_string();
        let (mut memory, found) = read(folder.path(), &text);
        let left = Shelf {
            upper: None,
            ..BOTH
        };
        assert_eq!(found.memory, left, "{entry}");
        assert_eq!(found.lost, ["upper"], "{entry}");
        assert!(matches!(found.damage, Some(MemoryError::Damaged { .. })));
        let aside = folder.path().join("shelf.unusable.json");
        assert_eq!(std::fs::read_to_string(aside).unwrap(), text);
        assert_eq!(stands(folder.path()), None);
        // What is left is written though nothing of it has changed.
        memory.keep_blocking(left).unwrap();
        assert_eq!(stands(folder.path()), Some(left));
        let again = file(folder.path()).read_blocking().unwrap();
        assert_eq!((again.memory, again.lost.len()), (left, 0));
        assert!(again.damage.is_none());
    }
}

#[test]
fn a_file_that_is_no_memory_leaves_nothing_known() {
    for text in ["", "null", "[1, 2]", "\0"] {
        let folder = tempfile::tempdir().unwrap();
        let (_, found) = read(folder.path(), text);
        assert_eq!(found.memory, Shelf::default(), "{text}");
        assert_eq!(found.lost, ["lower", "upper"], "{text}");
        assert_eq!(stands(folder.path()), None);
    }
    let new = tempfile::tempdir().unwrap();
    assert!(file(new.path()).read_blocking().is_none());
}

#[test]
fn of_a_file_that_is_cut_off_all_before_the_cut_is_kept_and_the_rest_is_named() {
    let whole = serde_json::to_string(&BOTH).unwrap();
    let second = whole.find("\"lower\"").unwrap();
    for end in 0..whole.len() {
        let folder = tempfile::tempdir().unwrap();
        let (_, found) = read(folder.path(), &whole[..end]);
        // The first entry is whole once its last bracket is there.
        let has_first = end >= second - 1;
        // Only the bracket of the whole is missing from the last text.
        let has_second = end == whole.len() - 1;
        let left = Shelf {
            upper: has_first.then_some(UPPER),
            lower: has_second.then_some(LOWER),
        };
        assert_eq!(found.memory, left, "{end}");
        let names = [("lower", has_second), ("upper", has_first)];
        let lost = names.iter().filter(|(_, is_there)| !is_there);
        let lost: Vec<_> = lost.map(|(name, _)| *name).collect();
        assert_eq!(found.lost, lost, "{end}");
        assert!(found.damage.is_some(), "{end}");
    }
}

/// An older file may lack an entry. Nothing of that was lost.
#[test]
fn an_entry_that_a_whole_file_does_not_have_is_not_lost() {
    let folder = tempfile::tempdir().unwrap();
    let text = json!({ "upper": UPPER }).to_string();
    let (_, found) = read(folder.path(), &text);
    let upper = Shelf {
        lower: None,
        ..BOTH
    };
    assert_eq!((found.memory, found.lost.len()), (upper, 0));
    assert!(found.damage.is_none());
    let (_, found) = read(folder.path(), &json!({ "upper": 7 }).to_string());
    assert_eq!(found.lost, ["upper"]);
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
struct Lamps {
    brightness: u8,
    is_red: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
struct Plain {
    lamps: Lamps,
    hours: f64,
    #[serde(default)]
    names: BTreeMap<String, u8>,
    shelf: Shelf,
}

/// The entries need no default of their own for serde: the memory has one.
#[test]
fn entries_that_must_be_there_are_lost_alone_too() {
    let folder = tempfile::tempdir().unwrap();
    let kept = Plain {
        lamps: Lamps {
            brightness: 40,
            is_red: true,
        },
        hours: 1_234.5,
        names: BTreeMap::from([("left".to_owned(), 1), ("right".to_owned(), 2)]),
        shelf: BOTH,
    };
    let of = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut text = serde_json::to_value(&kept).unwrap();
        change(&mut text);
        std::fs::write(folder.path().join("plain.json"), text.to_string()).unwrap();
        let found = MemoryFile::<Plain>::in_folder(folder.path(), "plain").read_blocking();
        let found = found.unwrap();
        (found.memory, found.lost)
    };
    let without = |lost: &str, memory| (memory, vec![lost.to_owned()]);

    let hours = of(&|text| text["hours"] = json!("many"));
    let left = Plain {
        hours: 0.0,
        ..kept.clone()
    };
    assert_eq!(hours, without("hours", left));

    // Half of the lamps are no lamps, so nothing is made up beside the brightness that is sound.
    let lamps = of(&|text| text["lamps"]["is_red"] = json!(3));
    let left = Plain {
        lamps: Lamps::default(),
        ..kept.clone()
    };
    assert_eq!(lamps, without("lamps", left));

    let radio = of(&|text| text["shelf"]["lower"] = json!(false));
    let left = Plain {
        shelf: Shelf {
            lower: None,
            ..BOTH
        },
        ..kept.clone()
    };
    assert_eq!(radio, without("shelf.lower", left));

    let name = of(&|text| text["names"]["left"] = json!(300));
    let left = Plain {
        names: BTreeMap::from([("right".to_owned(), 2)]),
        ..kept.clone()
    };
    assert_eq!(name, without("names.left", left));
}

#[test]
fn a_damaged_file_that_cannot_be_put_aside_is_not_written_over() {
    let folder = tempfile::tempdir().unwrap();
    let aside = folder.path().join("shelf.unusable.json");
    // A folder with something in it stands in the way.
    std::fs::create_dir_all(aside.join("something")).unwrap();
    let text = json!({ "upper": 7, "lower": LOWER }).to_string();
    let (mut memory, found) = read(folder.path(), &text);
    assert_eq!(found.lost, ["upper"]);
    let error = memory.keep_blocking(found.memory).unwrap_err();
    assert!(matches!(error, MemoryError::Disk { .. }), "{error}");
    assert!(memory.has_failed());
    let stands_there = std::fs::read_to_string(folder.path().join("shelf.json"));
    assert_eq!(stands_there.unwrap(), text);

    std::fs::remove_dir_all(&aside).unwrap();
    memory.keep_blocking(found.memory).unwrap();
    assert!(!memory.has_failed());
    assert_eq!(std::fs::read_to_string(aside).unwrap(), text);
    assert_eq!(stands(folder.path()), Some(found.memory));
}

#[test]
fn what_is_no_file_is_put_aside_as_well() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join("shelf.json")).unwrap();
    let mut memory = file(folder.path());
    let found = memory.read_blocking().unwrap();
    assert_eq!(found.lost, ["lower", "upper"]);
    assert!(matches!(found.damage, Some(MemoryError::Disk { .. })));
    memory.keep_blocking(BOTH).unwrap();
    assert_eq!(stands(folder.path()), Some(BOTH));
    assert!(folder.path().join("shelf.unusable.json").is_dir());
}

/// The unit has understood a memory, and what it says makes no sense to it.
#[test]
fn a_memory_that_was_read_can_be_put_aside_by_the_caller() {
    let folder = tempfile::tempdir().unwrap();
    let text = serde_json::to_string(&BOTH).unwrap();
    let (mut memory, found) = read(folder.path(), &text);
    memory.put_aside_blocking().unwrap();
    memory.put_aside_blocking().unwrap();
    let aside = folder.path().join("shelf.unusable.json");
    assert_eq!(std::fs::read_to_string(aside).unwrap(), text);
    memory.keep_blocking(found.memory).unwrap();
    assert_eq!(stands(folder.path()), Some(BOTH));
}
