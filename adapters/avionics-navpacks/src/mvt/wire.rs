// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Protobuf wire-reading primitives for Mapbox Vector Tiles.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub(super) fn unzigzag32(v: u64) -> i32 {
    let v32 = v as u32;
    ((v32 >> 1) as i32) ^ -((v32 & 1) as i32)
}

pub(super) fn read_varint(bytes: &[u8], cursor: &mut usize) -> Result<u64, String> {
    let mut val = 0_u64;
    let mut shift = 0_u32;
    loop {
        let b = *bytes
            .get(*cursor)
            .ok_or_else(|| "unexpected EOF in varint".to_owned())?;
        *cursor = cursor.saturating_add(1);
        val |= u64::from(b & 0x7f) << shift;
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        shift = shift.saturating_add(7);
        if shift >= 64 {
            return Err("varint overflow".to_owned());
        }
    }
}

pub(super) fn read_len_bytes<'a>(bytes: &'a [u8], cursor: &mut usize) -> Result<&'a [u8], String> {
    let len = read_varint(bytes, cursor)? as usize;
    read_fixed(bytes, cursor, len)
}

pub(super) fn read_fixed<'a>(
    bytes: &'a [u8],
    cursor: &mut usize,
    len: usize,
) -> Result<&'a [u8], String> {
    let end = cursor.saturating_add(len);
    let slice = bytes
        .get(*cursor..end)
        .ok_or_else(|| "field exceeds buffer".to_owned())?;
    *cursor = end;
    Ok(slice)
}

pub(super) fn read_packed_varints(bytes: &[u8]) -> Result<Vec<u64>, String> {
    let mut cursor = 0_usize;
    let mut out = Vec::new();
    while cursor < bytes.len() {
        out.push(read_varint(bytes, &mut cursor)?);
    }
    Ok(out)
}

pub(super) fn skip_field(bytes: &[u8], cursor: &mut usize, wire: u64) -> Result<(), String> {
    match wire {
        0 => read_varint(bytes, cursor).map(|_| ()),
        1 => read_fixed(bytes, cursor, 8).map(|_| ()),
        2 => read_len_bytes(bytes, cursor).map(|_| ()),
        5 => read_fixed(bytes, cursor, 4).map(|_| ()),
        other => Err(format!("unsupported wire type {other}")),
    }
}
