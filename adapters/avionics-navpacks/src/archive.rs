// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Reads one level of a PMTiles v3 archive from memory.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use miniz_oxide::inflate::decompress_to_vec_with_limit;

const PMTILES_V3_MAGIC: &[u8; 8] = b"PMTiles\x03";
const HEADER_BYTES: usize = 127;
const GZIP: u8 = 2;
/// Leaf directories are one level deep in practice. A damaged archive could point back at itself.
const DEEPEST_DIRECTORY: u8 = 4;
/// No directory or tile of an archive read here is near this large, bytes.
const MOST_UNPACKED: usize = 64 << 20;

/// What is wrong with an archive, and where.
pub(crate) type Damage = String;

/// Parsed 127-byte PMTiles v3 archive header.
#[derive(Clone, Copy, Debug)]
struct Header {
    root_dir_offset: u64,
    root_dir_bytes: u64,
    metadata_offset: u64,
    metadata_bytes: u64,
    leaf_dirs_offset: u64,
    tile_data_offset: u64,
    internal_compression: u8,
    tile_compression: u8,
    min_zoom: u8,
    max_zoom: u8,
}

/// A tile, unpacked.
pub(crate) struct Tile {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) payload: Vec<u8>,
}

/// Where in the archive the payload of a tile is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Payload {
    offset: u64,
    length: u64,
}

/// An entry of a directory: a run of tiles that share a payload, or another directory.
#[derive(Clone, Copy)]
struct Entry {
    first_tile: u64,
    run: u64,
    offset: u64,
    length: u64,
}

/// An archive whose header has been read from a byte slice.
pub(crate) struct Archive<'a> {
    bytes: &'a [u8],
    header: Header,
}

impl<'a> Archive<'a> {
    /// Opens a PMTiles v3 archive from `bytes`.
    pub(crate) fn open(bytes: &'a [u8]) -> Result<Self, Damage> {
        let header = parse_header(range(bytes, 0, HEADER_BYTES as u64)?)?;
        Ok(Self { bytes, header })
    }

    /// Every tile of the level `zoom`.
    pub(crate) fn tiles(&self, zoom: u8) -> Result<Vec<Tile>, Damage> {
        let mut tiles = Vec::new();
        let mut last: Option<(Payload, Vec<u8>)> = None;
        for ([x, y], payload) in self.places(zoom)? {
            let known = last.take().filter(|(of, _)| *of == payload);
            let unpacked = match known {
                Some((_, unpacked)) => unpacked,
                None => self.unpacked(payload)?,
            };
            tiles.push(Tile {
                x,
                y,
                payload: unpacked.clone(),
            });
            last = Some((payload, unpacked));
        }
        Ok(tiles)
    }

    /// The cycle the archive's description names, e.g. `2611` from `AIRAC 2611`, or empty.
    pub(crate) fn cycle(&self) -> Result<String, Damage> {
        let header = &self.header;
        let packed = range(self.bytes, header.metadata_offset, header.metadata_bytes)?;
        if packed.is_empty() {
            return Ok(String::new());
        }
        let metadata = unpack(packed, header.internal_compression)?;
        let value: serde_json::Value =
            serde_json::from_slice(&metadata).map_err(|error| format!("metadata: {error}"))?;
        let name = value.get("name").and_then(serde_json::Value::as_str);
        let code = name
            .and_then(|name| name.split_once("AIRAC "))
            .and_then(|(_, code)| code.get(..4));
        Ok(code.unwrap_or_default().to_owned())
    }

    fn unpacked(&self, payload: Payload) -> Result<Vec<u8>, Damage> {
        let offset = self.header.tile_data_offset.saturating_add(payload.offset);
        let packed = range(self.bytes, offset, payload.length)?;
        unpack(packed, self.header.tile_compression)
    }

    fn places(&self, zoom: u8) -> Result<Vec<([u32; 2], Payload)>, Damage> {
        if !(self.header.min_zoom..=self.header.max_zoom).contains(&zoom) {
            return Err(format!(
                "no level {zoom}, only {} to {}",
                self.header.min_zoom, self.header.max_zoom
            ));
        }
        let first = ((1_u64 << (2 * u32::from(zoom))) - 1) / 3;
        let end = ((1_u64 << (2 * (u32::from(zoom) + 1))) - 1) / 3;
        let mut entries = Vec::new();
        let (offset, length) = (self.header.root_dir_offset, self.header.root_dir_bytes);
        self.walk(offset, length, first..end, 0, &mut entries)?;
        let mut places = Vec::new();
        for entry in entries {
            let payload = Payload {
                offset: entry.offset,
                length: entry.length,
            };
            let last = entry.first_tile.saturating_add(entry.run).min(end);
            let numbers = entry.first_tile.max(first)..last;
            places.extend(numbers.map(|number| (place(zoom, number - first), payload)));
        }
        Ok(places)
    }

    fn walk(
        &self,
        offset: u64,
        length: u64,
        wanted: Range<u64>,
        depth: u8,
        found: &mut Vec<Entry>,
    ) -> Result<(), Damage> {
        if depth > DEEPEST_DIRECTORY {
            return Err("directories nested too deep".to_owned());
        }
        let packed = range(self.bytes, offset, length)?;
        let directory = unpack(packed, self.header.internal_compression)?;
        let entries = parse_entries(&directory)
            .ok_or_else(|| format!("the directory at byte {offset} is cut short"))?;
        for (at, entry) in entries.iter().enumerate() {
            let next = entries.get(at.wrapping_add(1));
            let end = match entry.run {
                0 => next.map_or(u64::MAX, |next| next.first_tile),
                run => entry.first_tile.saturating_add(run),
            };
            if entry.first_tile >= wanted.end || end <= wanted.start {
                continue;
            }
            if entry.run > 0 {
                found.push(*entry);
            } else {
                let leaf = self.header.leaf_dirs_offset.saturating_add(entry.offset);
                self.walk(
                    leaf,
                    entry.length,
                    wanted.clone(),
                    depth.wrapping_add(1),
                    found,
                )?;
            }
        }
        Ok(())
    }
}

fn parse_header(bytes: &[u8]) -> Result<Header, Damage> {
    if bytes.get(0..8) != Some(PMTILES_V3_MAGIC) {
        return Err("header: invalid PMTiles v3 magic".to_owned());
    }
    Ok(Header {
        root_dir_offset: u64_le(bytes, 8)?,
        root_dir_bytes: u64_le(bytes, 16)?,
        metadata_offset: u64_le(bytes, 24)?,
        metadata_bytes: u64_le(bytes, 32)?,
        leaf_dirs_offset: u64_le(bytes, 40)?,
        tile_data_offset: u64_le(bytes, 56)?,
        internal_compression: *bytes.get(97).unwrap_or(&0),
        tile_compression: *bytes.get(98).unwrap_or(&0),
        min_zoom: *bytes.get(100).unwrap_or(&0),
        max_zoom: *bytes.get(101).unwrap_or(&0),
    })
}

fn u64_le(bytes: &[u8], offset: usize) -> Result<u64, Damage> {
    let slice = bytes
        .get(offset..offset.saturating_add(8))
        .ok_or_else(|| "header: truncated u64".to_owned())?;
    let arr = <[u8; 8]>::try_from(slice).map_err(|_| "header: bad u64".to_owned())?;
    Ok(u64::from_le_bytes(arr))
}

fn range(bytes: &[u8], offset: u64, length: u64) -> Result<&[u8], Damage> {
    let slice = || {
        let start = usize::try_from(offset).ok()?;
        let end = start.checked_add(usize::try_from(length).ok()?)?;
        bytes.get(start..end)
    };
    slice().ok_or_else(|| {
        format!(
            "{length} bytes at {offset} run past its {} bytes",
            bytes.len()
        )
    })
}

fn unpack(packed: &[u8], compression: u8) -> Result<Vec<u8>, Damage> {
    if compression != GZIP {
        return Ok(packed.to_vec());
    }
    let (deflate, isize) = strip_gzip(packed)?;
    let out = decompress_to_vec_with_limit(deflate, MOST_UNPACKED)
        .map_err(|error| format!("unpacking {} bytes: {error:?}", packed.len()))?;
    if out.len() as u32 != isize {
        return Err(format!(
            "gzip length mismatch: unpacked {}, expected {isize}",
            out.len()
        ));
    }
    Ok(out)
}

/// Strips a single-member RFC 1952 gzip header and 8-byte trailer, returning `(deflate, isize)`.
fn strip_gzip(bytes: &[u8]) -> Result<(&[u8], u32), Damage> {
    let bad = || "invalid gzip stream".to_owned();
    if bytes.len() < 18 || bytes.get(0..3) != Some(&[0x1f, 0x8b, 0x08]) {
        return Err(bad());
    }
    let flags = *bytes.get(3).ok_or_else(bad)?;
    let mut at = 10_usize;
    if flags & 0x04 != 0 {
        let xlen_bytes = bytes.get(at..at.saturating_add(2)).ok_or_else(bad)?;
        let xlen = u16::from_le_bytes(<[u8; 2]>::try_from(xlen_bytes).map_err(|_| bad())?);
        at = at.saturating_add(2).saturating_add(usize::from(xlen));
    }
    for flag in [0x08_u8, 0x10] {
        if flags & flag != 0 {
            let tail = bytes.get(at..).ok_or_else(bad)?;
            let nul = tail.iter().position(|byte| *byte == 0).ok_or_else(bad)?;
            at = at.saturating_add(nul).saturating_add(1);
        }
    }
    if flags & 0x02 != 0 {
        at = at.saturating_add(2);
    }
    let trailer_start = bytes.len().checked_sub(8).ok_or_else(bad)?;
    let deflate = bytes.get(at..trailer_start).ok_or_else(bad)?;
    let isize_bytes = bytes
        .get(trailer_start.saturating_add(4)..)
        .ok_or_else(bad)?;
    let isize = u32::from_le_bytes(<[u8; 4]>::try_from(isize_bytes).map_err(|_| bad())?);
    Ok((deflate, isize))
}

fn parse_entries(directory: &[u8]) -> Option<Vec<Entry>> {
    let mut rest = directory;
    let count = usize::try_from(read_varint(&mut rest)?).ok()?;
    if count > directory.len() / 4 {
        return None;
    }
    let mut column = || {
        (0..count)
            .map(|_| read_varint(&mut rest))
            .collect::<Option<Vec<u64>>>()
    };
    let (steps, runs, lengths, offsets) = (column()?, column()?, column()?, column()?);
    let mut entries = Vec::with_capacity(count);
    let (mut tile, mut follows) = (0_u64, 0_u64);
    for (((step, run), length), offset) in steps.iter().zip(runs).zip(lengths).zip(offsets) {
        tile = tile.checked_add(*step)?;
        let offset = offset.checked_sub(1).unwrap_or(follows);
        follows = offset.checked_add(length)?;
        entries.push(Entry {
            first_tile: tile,
            run,
            offset,
            length,
        });
    }
    Some(entries)
}

fn read_varint(rest: &mut &[u8]) -> Option<u64> {
    let mut value = 0_u64;
    for shift in (0..64).step_by(7) {
        let (byte, after) = rest.split_first()?;
        *rest = after;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn place(zoom: u8, step: u64) -> [u32; 2] {
    let (mut x, mut y, mut rest) = (0_u32, 0_u32, step);
    for level in 0..u32::from(zoom) {
        let side = 1_u32 << level;
        let across = u32::from(rest & 2 != 0);
        let down = u32::from(rest & 1 != 0) ^ across;
        if down == 0 {
            if across == 1 {
                x = side.wrapping_sub(1).wrapping_sub(x);
                y = side.wrapping_sub(1).wrapping_sub(y);
            }
            core::mem::swap(&mut x, &mut y);
        }
        x = x.wrapping_add(side.wrapping_mul(across));
        y = y.wrapping_add(side.wrapping_mul(down));
        rest >>= 2;
    }
    [x, y]
}
