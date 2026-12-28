// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The memory of a shelf with two radios on it, in a folder of its own.

mod damaged;
mod written;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{MemoryFile, Remembered};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Radio {
    khz: u32,
    volume: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
struct Shelf {
    upper: Option<Radio>,
    lower: Option<Radio>,
}

const UPPER: Radio = Radio {
    khz: 118_100,
    volume: 0.35,
};
const LOWER: Radio = Radio {
    khz: 121_500,
    volume: 1.0,
};
const BOTH: Shelf = Shelf {
    upper: Some(UPPER),
    lower: Some(LOWER),
};

fn file(folder: &Path) -> MemoryFile<Shelf> {
    MemoryFile::in_folder(folder, "shelf")
}

/// What stands in the file, if it is a whole memory.
fn stands(folder: &Path) -> Option<Shelf> {
    let text = std::fs::read(folder.join("shelf.json")).ok()?;
    serde_json::from_slice(&text).ok()
}

/// The memory with `text` in its file, as it is read.
fn read(folder: &Path, text: &str) -> (MemoryFile<Shelf>, Remembered<Shelf>) {
    std::fs::write(folder.join("shelf.json"), text).unwrap();
    let mut memory = file(folder);
    let read = memory.read_blocking().unwrap();
    (memory, read)
}
