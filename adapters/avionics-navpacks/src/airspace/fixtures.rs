// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Builds synthetic PMTiles v3 + MVT airspace archives for unit tests.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use std::io::Write;

use flate2::{Compression, write::GzEncoder};

const ZOOM: u32 = 7;
const EXTENT: f64 = 4_096.0;
const BUFFER: f64 = 64.0;

/// A rectangular airspace shelf with optional inner hole rectangle.
pub(super) struct Shelf {
    pub(super) corners: [f64; 4],
    pub(super) hole: Option<[f64; 4]>,
    pub(super) words: Vec<(&'static str, &'static str)>,
    pub(super) numbers: Vec<(&'static str, i32)>,
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn message(out: &mut Vec<u8>, field: u64, body: &[u8]) {
    varint(out, field << 3 | 2);
    varint(out, body.len() as u64);
    out.extend(body);
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut packer = GzEncoder::new(Vec::new(), Compression::fast());
    packer.write_all(bytes).expect("gzip write");
    packer.finish().expect("gzip finish")
}

fn tiles_from_corner(zoom: u32, lat: f64, lon: f64) -> [f64; 2] {
    let side = f64::from(1_u32 << zoom);
    let y = (1.0 - lat.to_radians().tan().asinh() / core::f64::consts::PI) / 2.0;
    [(lon + 180.0) / 360.0 * side, y * side]
}

fn tile_number(zoom: u32, mut x: u32, mut y: u32) -> u64 {
    let mut number = ((1_u64 << (2 * zoom)) - 1) / 3;
    let mut side = 1_u32 << (zoom - 1);
    while side > 0 {
        let (across, down) = (u32::from(x & side != 0), u32::from(y & side != 0));
        number += u64::from(side) * u64::from(side) * u64::from((3 * across) ^ down);
        if down == 0 {
            if across == 1 {
                x = (side - 1).wrapping_sub(x) & (side - 1);
                y = (side - 1).wrapping_sub(y) & (side - 1);
            }
            core::mem::swap(&mut x, &mut y);
        }
        x &= side - 1;
        y &= side - 1;
        side >>= 1;
    }
    number
}

fn encode_ring(
    geometry: &mut Vec<u8>,
    pen: &mut [i64; 2],
    rect: [f64; 4],
    x: u32,
    y: u32,
    is_hole: bool,
) {
    let [south, west, north, east] = rect;
    let on_tile = |[u, v]: [f64; 2]| {
        [(u, x), (v, y)].map(|(tiles, tile)| {
            let units = (tiles - f64::from(tile)) * EXTENT;
            units.round().clamp(-BUFFER, EXTENT + BUFFER) as i64
        })
    };
    let [left, top] = on_tile(tiles_from_corner(ZOOM, north, west));
    let [right, bottom] = on_tile(tiles_from_corner(ZOOM, south, east));
    // In screen/tile coords (y down): CW outer = positive signed area; CCW hole = negative.
    let ring = if is_hole {
        [[left, top], [left, bottom], [right, bottom], [right, top]]
    } else {
        [[left, top], [right, top], [right, bottom], [left, bottom]]
    };
    for (at, corner) in ring.into_iter().enumerate() {
        match at {
            0 => varint(geometry, 1 << 3 | 1),
            1 => varint(geometry, 3 << 3 | 2),
            _ => {}
        }
        for axis in 0..2 {
            let step = corner[axis] - pen[axis];
            varint(geometry, ((step << 1) ^ (step >> 63)) as u64);
        }
        *pen = corner;
    }
    varint(geometry, 1 << 3 | 7);
}

fn feature(
    shelf: &Shelf,
    x: u32,
    y: u32,
    keys: &mut Vec<String>,
    values: &mut Vec<Vec<u8>>,
) -> Vec<u8> {
    let mut geometry = Vec::new();
    let mut pen = [0_i64, 0_i64];
    encode_ring(&mut geometry, &mut pen, shelf.corners, x, y, false);
    if let Some(hole) = shelf.hole {
        encode_ring(&mut geometry, &mut pen, hole, x, y, true);
    }

    let mut tags = Vec::new();
    let words = shelf.words.iter().map(|(key, word)| {
        let mut value = Vec::new();
        message(&mut value, 1, word.as_bytes());
        (*key, value)
    });
    let numbers = shelf.numbers.iter().map(|(key, number)| {
        let mut value = vec![4 << 3];
        varint(&mut value, *number as u64);
        (*key, value)
    });
    for (key, value) in words.chain(numbers) {
        varint(&mut tags, keys.len() as u64);
        varint(&mut tags, values.len() as u64);
        keys.push((*key).into());
        values.push(value);
    }
    let mut feat = Vec::new();
    message(&mut feat, 2, &tags);
    feat.extend([3 << 3, 3]);
    message(&mut feat, 4, &geometry);
    feat
}

fn tile(shelves: &[&Shelf], x: u32, y: u32) -> Vec<u8> {
    let (mut keys, mut values) = (Vec::new(), Vec::new());
    let features: Vec<Vec<u8>> = shelves
        .iter()
        .map(|shelf| feature(shelf, x, y, &mut keys, &mut values))
        .collect();
    let mut layer = Vec::new();
    message(&mut layer, 1, b"airspace");
    features
        .iter()
        .for_each(|body| message(&mut layer, 2, body));
    keys.iter()
        .for_each(|key| message(&mut layer, 3, key.as_bytes()));
    values
        .iter()
        .for_each(|value| message(&mut layer, 4, value));
    layer.push(5 << 3);
    varint(&mut layer, EXTENT as u64);
    layer.extend([15 << 3, 2]);
    let mut out = Vec::new();
    message(&mut out, 3, &layer);
    out
}

fn directory(entries: &[(u64, u64, usize, usize)]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(&mut out, entries.len() as u64);
    let mut last = 0;
    for (tile, ..) in entries {
        varint(&mut out, tile - last);
        last = *tile;
    }
    entries.iter().for_each(|entry| varint(&mut out, entry.1));
    entries
        .iter()
        .for_each(|entry| varint(&mut out, entry.2 as u64));
    entries
        .iter()
        .for_each(|entry| varint(&mut out, entry.3 as u64 + 1));
    out
}

/// Builds a gzip-compressed PMTiles v3 archive containing `shelves`.
pub(super) fn airspace_archive(shelves: &[Shelf]) -> Vec<u8> {
    let mut touched: BTreeMap<u64, (u32, u32, Vec<&Shelf>)> = BTreeMap::new();
    for shelf in shelves {
        let [south, west, north, east] = shelf.corners;
        let [left, top] = tiles_from_corner(ZOOM, north, west);
        let [right, bottom] = tiles_from_corner(ZOOM, south, east);
        for x in left as u32..=right as u32 {
            for y in top as u32..=bottom as u32 {
                let entry = touched
                    .entry(tile_number(ZOOM, x, y))
                    .or_insert((x, y, Vec::new()));
                entry.2.push(shelf);
            }
        }
    }
    let tiles: BTreeMap<u64, Vec<u8>> = touched
        .into_iter()
        .map(|(number, (x, y, shelves))| (number, tile(&shelves, x, y)))
        .collect();
    let metadata_json = r#"{"name":"Test airspace (2026-10-29 / AIRAC 2611)"}"#;
    let (mut data, mut entries) = (Vec::new(), Vec::new());
    for (number, t) in &tiles {
        let packed = gzip(t);
        entries.push((*number, 1, packed.len(), data.len()));
        data.extend(packed);
    }
    let leaf = gzip(&directory(&entries));
    let root = gzip(&directory(&[(entries[0].0, 0, leaf.len(), 0)]));
    let metadata = gzip(metadata_json.as_bytes());
    let mut archive = b"PMTiles\x03".to_vec();
    let mut offset = 127;
    for part in [&root, &metadata, &leaf, &data] {
        archive.extend((offset as u64).to_le_bytes());
        archive.extend((part.len() as u64).to_le_bytes());
        offset += part.len();
    }
    archive.extend([entries.len() as u64; 3].map(u64::to_le_bytes).concat());
    archive.extend([1, 2, 2, 1, ZOOM as u8, ZOOM as u8]);
    archive.resize(127, 0);
    archive.extend([root, metadata, leaf, data].concat());
    archive
}
