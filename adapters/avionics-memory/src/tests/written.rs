// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When a memory is written, and what stands there when it cannot be.

use std::time::{Duration, Instant};

use super::*;
use crate::{MemoryError, WRITTEN_EVERY};

#[test]
fn it_is_written_now_and_then_and_only_when_it_has_changed() {
    let moment = Duration::from_millis(1);
    for every in [None, Some(Duration::from_secs(5))] {
        let folder = tempfile::tempdir().unwrap();
        let mut memory = file(folder.path());
        if let Some(every) = every {
            memory = memory.written_every(every);
        }
        let every = every.unwrap_or(WRITTEN_EVERY);
        let began = Instant::now();
        memory.step_blocking(began, || BOTH).unwrap();
        assert_eq!(stands(folder.path()), Some(BOTH), "at once");
        let next = Shelf::default();
        let early = began + every - moment;
        let unasked = || panic!("it is too early");
        memory.step_blocking(early, unasked).unwrap();
        assert_eq!(stands(folder.path()), Some(BOTH));
        memory.step_blocking(began + every, || next).unwrap();
        assert_eq!(stands(folder.path()), Some(next));

        std::fs::remove_file(folder.path().join("shelf.json")).unwrap();
        memory.keep_blocking(next).unwrap();
        assert_eq!(stands(folder.path()), None, "it was written before");
        memory.keep_blocking(BOTH).unwrap();
        assert_eq!(stands(folder.path()), Some(BOTH), "without waiting");
    }
}

#[test]
fn a_memory_that_cannot_be_written_leaves_the_one_before_and_is_tried_again() {
    let folder = tempfile::tempdir().unwrap();
    let mut memory = file(folder.path());
    memory.keep_blocking(BOTH).unwrap();
    let way = folder.path().join("shelf.new");
    std::fs::create_dir(&way).unwrap();
    let next = Shelf::default();
    for _ in 0..2 {
        let error = memory.keep_blocking(next).unwrap_err();
        assert!(matches!(&error, MemoryError::Disk { path, .. } if *path == way));
        assert!(memory.has_failed());
        assert_eq!(stands(folder.path()), Some(BOTH));
    }
    std::fs::remove_dir(&way).unwrap();
    memory.keep_blocking(next).unwrap();
    assert!(!memory.has_failed());
    assert_eq!(stands(folder.path()), Some(next));
}

/// The program was stopped while it wrote.
#[test]
fn a_file_that_was_left_half_written_is_no_memory() {
    let folder = tempfile::tempdir().unwrap();
    file(folder.path()).keep_blocking(BOTH).unwrap();
    std::fs::write(folder.path().join("shelf.new"), "{\"upper\": {\"kh").unwrap();
    let mut memory = file(folder.path());
    let found = memory.read_blocking().unwrap();
    assert_eq!((found.memory, found.lost.len()), (BOTH, 0));
    memory.keep_blocking(Shelf::default()).unwrap();
    assert_eq!(stands(folder.path()), Some(Shelf::default()));
}

#[test]
fn what_a_unit_begins_with_is_no_reason_to_write() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("shelf.json");
    // Laid out as this crate does not write it, to see whether it is written.
    let text = serde_json::to_string_pretty(&BOTH).unwrap();
    let (mut memory, _) = read(folder.path(), &text);
    let begun = Shelf {
        lower: None,
        ..BOTH
    };
    memory.begins_with(begun);
    memory.keep_blocking(begun).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    memory.keep_blocking(BOTH).unwrap();
    assert_ne!(std::fs::read_to_string(&path).unwrap(), text);

    // With no file there is something to write, whatever the unit begins with.
    let folder = tempfile::tempdir().unwrap();
    let mut memory = file(folder.path());
    memory.begins_with(BOTH);
    memory.keep_blocking(BOTH).unwrap();
    assert_eq!(stands(folder.path()), Some(BOTH));
}

#[test]
fn two_units_of_one_kind_have_a_file_each() {
    let folder = tempfile::tempdir().unwrap();
    let [mut one, mut two] =
        ["radio.1", "radio.2"].map(|name| MemoryFile::in_folder(folder.path(), name));
    one.keep_blocking(BOTH).unwrap();
    two.keep_blocking(Shelf::default()).unwrap();
    let read = |name: &str| {
        let mut file = MemoryFile::<Shelf>::in_folder(folder.path(), name);
        file.read_blocking().unwrap().memory
    };
    assert_eq!(read("radio.1"), BOTH);
    assert_eq!(read("radio.2"), Shelf::default());
}
