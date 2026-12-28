// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A pack of navaids and fixes that do not exist, in the middle of an ocean, written byte by byte.

use alloc::vec::Vec;

use flightbag_core::waypoints::{
    AUX_NONE, KIND_AIRPORT, KIND_DME, KIND_FIX, KIND_NDB, KIND_TACAN, KIND_VFR, KIND_VOR,
    KIND_VORDME, KIND_VORTAC, SIMWPT01_MAGIC, SIMWPT02_MAGIC,
};

/// An entry: its identifier, kind, text, latitude and longitude.
pub(crate) type Entry = (&'static str, u8, &'static str, f64, f64);

/// Sorted by identifier, as in a real one.
pub(crate) const ENTRIES: [Entry; 11] = [
    ("QAA", KIND_VORTAC, "North Meadow (112.35 MHz)", 10.0, -30.0),
    ("QAB", KIND_VOR, "South Meadow (108.2 MHz)", 9.5, -30.0),
    ("QAC", KIND_TACAN, "East Meadow (CH 57)", 10.0, -29.9),
    ("QAD", KIND_DME, "113.00 MHz", 10.0, -29.8),
    ("QAE", KIND_NDB, "West Meadow (356 kHz)", 10.0, -30.5),
    ("QAF", KIND_VORDME, "", 40.0, -40.0),
    ("QQAA", KIND_AIRPORT, "Meadow Field", 10.0, -30.0),
    ("QQAAA", KIND_FIX, "ZQQ Center", 10.1, -30.0),
    ("QQAAB", KIND_FIX, "Published Fix", -10.0, 179.5),
    ("QQAAB", KIND_FIX, "Published Fix", -10.0, -179.5),
    ("VPQQA", KIND_VFR, "ZQQ Center", 10.2, -30.0),
];

/// `entries` in the newer format, or the `older` one.
pub(crate) fn packed(entries: &[Entry], older: bool) -> Vec<u8> {
    let (magic, version) = if older {
        (SIMWPT01_MAGIC, 1_u32)
    } else {
        (SIMWPT02_MAGIC, 2)
    };
    let mut pack = magic.to_vec();
    pack.extend(version.to_le_bytes());
    pack.extend(u32::try_from(entries.len()).unwrap().to_le_bytes());
    let mut texts: Vec<u8> = Vec::new();
    for (ident, kind, text, lat_deg, lon_deg) in entries {
        let mut padded = [0; 8];
        padded[..ident.len()].copy_from_slice(ident.as_bytes());
        pack.extend(padded);
        pack.extend([*kind, u8::try_from(text.len()).unwrap()]);
        pack.extend(b"QQ");
        pack.extend(((lat_deg * 1e6) as i32).to_le_bytes());
        pack.extend(((lon_deg * 1e6) as i32).to_le_bytes());
        pack.extend(u32::try_from(texts.len()).unwrap().to_le_bytes());
        if !older {
            pack.extend(0_u32.to_le_bytes());
            pack.extend(AUX_NONE.to_le_bytes());
            pack.extend(0_u16.to_le_bytes());
        }
        texts.extend(text.as_bytes());
    }
    pack.extend(texts);
    pack
}
