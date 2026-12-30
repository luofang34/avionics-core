// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Pure-Rust Mapbox Vector Tile 2.1 decoder for the `airspace` layer.

mod wire;

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use core::f64::consts::PI;

use avionics_base::earth::LatLon;
use flightbag_core::{
    AirspaceClassification, AltitudeDatum, ControlledAirspaceClass, ControlledLocalType, SuaKind,
    VerticalLimit,
};
use libm::{atan, sinh};

use wire::{read_fixed, read_len_bytes, read_packed_varints, read_varint, skip_field, unzigzag32};

/// A decoded polygon ring set in geographic coordinates.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RawPolygon {
    pub(crate) exterior: Vec<LatLon>,
    pub(crate) interiors: Vec<Vec<LatLon>>,
}

/// Decoded MVT `airspace` polygon feature with its tags.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DecodedFeature {
    pub(crate) raw_airspace_key: String,
    pub(crate) ident: String,
    pub(crate) name: String,
    pub(crate) classification: AirspaceClassification,
    pub(crate) lower: VerticalLimit,
    pub(crate) upper: VerticalLimit,
    pub(crate) sector_upper_ft: Option<i32>,
    pub(crate) sector_upper_datum: Option<AltitudeDatum>,
    pub(crate) part: String,
    pub(crate) agency: Option<String>,
    pub(crate) hours: Option<String>,
    pub(crate) freqs_raw: String,
    pub(crate) polygons: Vec<RawPolygon>,
}

impl DecodedFeature {
    /// Ceiling used by shelf labels and catalog entries.
    pub(crate) const fn sector_ceiling(&self) -> VerticalLimit {
        let upper = self.upper;
        VerticalLimit {
            value_ft: match self.sector_upper_ft {
                Some(ft) => ft,
                None => upper.value_ft,
            },
            datum: match self.sector_upper_datum {
                Some(datum) => datum,
                None => upper.datum,
            },
            exclusive: upper.exclusive,
        }
    }
}

#[derive(Clone, Debug)]
enum MvtVal {
    Str(String),
    Num(f64),
    Bool(bool),
}

#[derive(Default)]
struct RawLayer<'a> {
    name: &'a str,
    extent: u32,
    keys: Vec<&'a str>,
    values: Vec<MvtVal>,
    features: Vec<&'a [u8]>,
}

#[derive(Default)]
struct LimitTags {
    lower_ft: Option<i32>,
    upper_ft: Option<i32>,
    lower_m: Option<i32>,
    upper_m: Option<i32>,
    lower_datum: Option<AltitudeDatum>,
    upper_datum: Option<AltitudeDatum>,
    source_lower: Option<AltitudeDatum>,
    source_upper: Option<AltitudeDatum>,
    invalid_source: bool,
    lower_exclusive: bool,
    upper_exclusive: bool,
    sector_upper_ft: Option<i32>,
    sector_upper_datum: Option<AltitudeDatum>,
}

impl LimitTags {
    fn read(&mut self, key: &str, val: &MvtVal) {
        match (key, val) {
            ("lower_ft", MvtVal::Num(ft)) => self.lower_ft = feet(*ft),
            ("upper_ft", MvtVal::Num(ft)) => self.upper_ft = feet(*ft),
            ("lower_m", MvtVal::Num(m)) => self.lower_m = feet(*m / 0.3048),
            ("upper_m", MvtVal::Num(m)) => self.upper_m = feet(*m / 0.3048),
            ("sector_upper_ft", MvtVal::Num(ft)) => self.sector_upper_ft = feet(*ft),
            ("lower_exclusive", MvtVal::Bool(b)) => self.lower_exclusive = *b,
            ("upper_exclusive", MvtVal::Bool(b)) => self.upper_exclusive = *b,
            ("lower_datum", MvtVal::Str(s)) => self.lower_datum = datum(s),
            ("upper_datum", MvtVal::Str(s)) => self.upper_datum = datum(s),
            ("source_lower_datum", MvtVal::Str(s)) => {
                self.source_lower = datum(s);
                self.invalid_source |= self.source_lower.is_none();
            }
            ("source_upper_datum", MvtVal::Str(s)) => {
                self.source_upper = datum(s);
                self.invalid_source |= self.source_upper.is_none();
            }
            ("sector_upper_datum", MvtVal::Str(s)) => {
                self.sector_upper_datum = datum(s);
                self.invalid_source |= self.sector_upper_datum.is_none();
            }
            _ => {}
        }
    }

    fn limits(&self) -> Option<(VerticalLimit, VerticalLimit)> {
        if self.invalid_source {
            return None;
        }
        let base = self.source_lower.or(self.lower_datum)?;
        let top = self
            .source_upper
            .or(self.upper_datum)
            .or(self.sector_upper_datum)?;
        if base == AltitudeDatum::Unlimited || top == AltitudeDatum::Surface {
            return None;
        }
        let lower = VerticalLimit {
            value_ft: if base == AltitudeDatum::Surface {
                0
            } else {
                self.lower_ft.or(self.lower_m)?
            },
            datum: base,
            exclusive: self.lower_exclusive,
        };
        let upper = VerticalLimit {
            value_ft: self
                .upper_ft
                .or(self.upper_m)
                .or(self.sector_upper_ft)
                .or_else(|| (top == AltitudeDatum::Unlimited).then_some(0))?,
            datum: top,
            exclusive: self.upper_exclusive,
        };
        Some((lower, upper))
    }
}

struct ParsedTags {
    airspace_key: String,
    ident: String,
    name: String,
    class_code: String,
    local_type: String,
    limits: LimitTags,
    part: String,
    agency: Option<String>,
    hours: Option<String>,
    freqs_raw: String,
}

impl Default for ParsedTags {
    fn default() -> Self {
        Self {
            airspace_key: String::from("MVT-AIRSPACE"),
            ident: String::new(),
            name: String::from("AIRSPACE"),
            class_code: String::from("E"),
            local_type: String::from("CLASS_E5"),
            limits: LimitTags::default(),
            part: String::from("full"),
            agency: None,
            hours: None,
            freqs_raw: String::new(),
        }
    }
}

/// Decodes `airspace` polygon features from an uncompressed MVT 2.1 buffer.
pub(crate) fn decode_airspace_features(
    mvt_bytes: &[u8],
    zoom: u8,
    tile_x: u32,
    tile_y: u32,
) -> Result<Vec<DecodedFeature>, String> {
    let mut cursor = 0_usize;
    let mut out = Vec::new();
    while cursor < mvt_bytes.len() {
        let tag = read_varint(mvt_bytes, &mut cursor)?;
        let field = tag >> 3;
        let wire = tag & 0x07;
        if field == 3 && wire == 2 {
            let slice = read_len_bytes(mvt_bytes, &mut cursor)?;
            let layer = decode_layer(slice)?;
            if layer.name == "airspace" {
                decode_layer_features(&layer, zoom, tile_x, tile_y, &mut out)?;
            }
        } else {
            skip_field(mvt_bytes, &mut cursor, wire)?;
        }
    }
    Ok(out)
}

fn decode_layer(bytes: &[u8]) -> Result<RawLayer<'_>, String> {
    let mut layer = RawLayer {
        extent: 4_096,
        ..RawLayer::default()
    };
    let mut cursor = 0_usize;
    while cursor < bytes.len() {
        let tag = read_varint(bytes, &mut cursor)?;
        match (tag >> 3, tag & 0x07) {
            (1, 2) => {
                let raw = read_len_bytes(bytes, &mut cursor)?;
                layer.name = core::str::from_utf8(raw).unwrap_or("");
            }
            (2, 2) => layer.features.push(read_len_bytes(bytes, &mut cursor)?),
            (3, 2) => {
                let raw = read_len_bytes(bytes, &mut cursor)?;
                layer.keys.push(core::str::from_utf8(raw).unwrap_or(""));
            }
            (4, 2) => layer
                .values
                .push(decode_mvt_value(read_len_bytes(bytes, &mut cursor)?)?),
            (5, 0) => layer.extent = read_varint(bytes, &mut cursor)? as u32,
            (_, wire) => skip_field(bytes, &mut cursor, wire)?,
        }
    }
    Ok(layer)
}

fn decode_mvt_value(bytes: &[u8]) -> Result<MvtVal, String> {
    let mut cursor = 0_usize;
    let mut result = MvtVal::Str(String::new());
    while cursor < bytes.len() {
        let tag = read_varint(bytes, &mut cursor)?;
        match (tag >> 3, tag & 0x07) {
            (1, 2) => {
                let s = read_len_bytes(bytes, &mut cursor)?;
                result = MvtVal::Str(core::str::from_utf8(s).unwrap_or("").to_owned());
            }
            (2, 5) => {
                let b = read_fixed(bytes, &mut cursor, 4)?;
                let arr = <[u8; 4]>::try_from(b).unwrap_or([0; 4]);
                result = MvtVal::Num(f64::from(f32::from_le_bytes(arr)));
            }
            (3, 1) => {
                let b = read_fixed(bytes, &mut cursor, 8)?;
                let arr = <[u8; 8]>::try_from(b).unwrap_or([0; 8]);
                result = MvtVal::Num(f64::from_le_bytes(arr));
            }
            (4 | 5, 0) => result = MvtVal::Num(read_varint(bytes, &mut cursor)? as f64),
            (6, 0) => {
                let raw = read_varint(bytes, &mut cursor)?;
                let signed = ((raw >> 1) as i64) ^ -((raw & 1) as i64);
                result = MvtVal::Num(signed as f64);
            }
            (7, 0) => result = MvtVal::Bool(read_varint(bytes, &mut cursor)? != 0),
            (_, wire) => skip_field(bytes, &mut cursor, wire)?,
        }
    }
    Ok(result)
}

fn decode_layer_features(
    layer: &RawLayer<'_>,
    zoom: u8,
    tile_x: u32,
    tile_y: u32,
    out: &mut Vec<DecodedFeature>,
) -> Result<(), String> {
    for &feat_bytes in &layer.features {
        let mut cursor = 0_usize;
        let mut geom_type = 0_u64;
        let mut tags = Vec::new();
        let mut geom_cmds = Vec::new();
        while cursor < feat_bytes.len() {
            let tag = read_varint(feat_bytes, &mut cursor)?;
            match (tag >> 3, tag & 0x07) {
                (2, 2) => tags = read_packed_varints(read_len_bytes(feat_bytes, &mut cursor)?)?,
                (3, 0) => geom_type = read_varint(feat_bytes, &mut cursor)?,
                (4, 2) => {
                    geom_cmds = read_packed_varints(read_len_bytes(feat_bytes, &mut cursor)?)?;
                }
                (_, wire) => skip_field(feat_bytes, &mut cursor, wire)?,
            }
        }
        if geom_type != 3 {
            continue;
        }
        let polygons = decode_polygons(&geom_cmds, layer.extent.max(1), zoom, tile_x, tile_y);
        if polygons.is_empty() {
            continue;
        }
        if let Some(feature) = build_feature(layer, &tags, polygons) {
            out.push(feature);
        }
    }
    Ok(())
}

fn parse_tag_kv(st: &mut ParsedTags, key: &str, val: &MvtVal) {
    match (key, val) {
        ("airspace_key", MvtVal::Str(s)) if !s.is_empty() => st.airspace_key.clone_from(s),
        ("ident", MvtVal::Str(s)) if !s.is_empty() => st.ident.clone_from(s),
        ("name", MvtVal::Str(s)) if !s.is_empty() => st.name.clone_from(s),
        ("class", MvtVal::Str(s)) => st.class_code.clone_from(s),
        ("local_type", MvtVal::Str(s)) => st.local_type.clone_from(s),
        ("part", MvtVal::Str(s)) if !s.is_empty() => st.part.clone_from(s),
        ("agency", MvtVal::Str(s)) if !s.is_empty() => st.agency = Some(s.clone()),
        ("hours", MvtVal::Str(s)) if !s.is_empty() => st.hours = Some(s.clone()),
        ("freqs", MvtVal::Str(s)) if !s.is_empty() => st.freqs_raw.clone_from(s),
        _ => st.limits.read(key, val),
    }
}

fn build_feature(
    layer: &RawLayer<'_>,
    tags: &[u64],
    polygons: Vec<RawPolygon>,
) -> Option<DecodedFeature> {
    let mut st = ParsedTags::default();
    let mut idx = 0_usize;
    while let (Some(&k_idx), Some(&v_idx)) = (tags.get(idx), tags.get(idx.saturating_add(1))) {
        idx = idx.saturating_add(2);
        if let (Some(&key), Some(val)) = (
            layer.keys.get(k_idx as usize),
            layer.values.get(v_idx as usize),
        ) {
            parse_tag_kv(&mut st, key, val);
        }
    }
    let (lower, upper) = st.limits.limits()?;
    Some(DecodedFeature {
        raw_airspace_key: st.airspace_key,
        ident: st.ident,
        name: st.name,
        classification: parse_classification(&st.class_code, &st.local_type),
        lower,
        upper,
        sector_upper_ft: st.limits.sector_upper_ft,
        sector_upper_datum: st.limits.sector_upper_datum,
        part: st.part,
        agency: st.agency,
        hours: st.hours,
        freqs_raw: st.freqs_raw,
        polygons,
    })
}

fn decode_polygons(
    cmds: &[u64],
    extent: u32,
    zoom: u8,
    tile_x: u32,
    tile_y: u32,
) -> Vec<RawPolygon> {
    let (mut cx, mut cy, mut idx) = (0_i32, 0_i32, 0_usize);
    let mut current: Vec<(i32, i32)> = Vec::new();
    let mut polys: Vec<RawPolygon> = Vec::new();
    while let Some(&cmd_int) = cmds.get(idx) {
        idx = idx.saturating_add(1);
        let cmd_id = cmd_int & 0x07;
        let count = (cmd_int >> 3) as usize;
        match cmd_id {
            1 | 2 => {
                if cmd_id == 1 && current.len() >= 3 {
                    push_ring(&mut polys, &current, extent, zoom, tile_x, tile_y);
                    current.clear();
                }
                for _ in 0..count {
                    let (Some(&dx), Some(&dy)) = (cmds.get(idx), cmds.get(idx.saturating_add(1)))
                    else {
                        break;
                    };
                    idx = idx.saturating_add(2);
                    cx = cx.saturating_add(unzigzag32(dx));
                    cy = cy.saturating_add(unzigzag32(dy));
                    current.push((cx, cy));
                }
            }
            7 => {
                if current.len() >= 3 {
                    push_ring(&mut polys, &current, extent, zoom, tile_x, tile_y);
                }
                current.clear();
            }
            _ => break,
        }
    }
    polys
}

fn push_ring(
    polys: &mut Vec<RawPolygon>,
    ring: &[(i32, i32)],
    extent: u32,
    zoom: u8,
    tile_x: u32,
    tile_y: u32,
) {
    let mut area2 = 0_i64;
    for (i, &(x0, y0)) in ring.iter().enumerate() {
        let next = if i.wrapping_add(1) == ring.len() {
            0
        } else {
            i.wrapping_add(1)
        };
        if let Some(&(x1, y1)) = ring.get(next) {
            area2 =
                area2.saturating_add(i64::from(x0) * i64::from(y1) - i64::from(x1) * i64::from(y0));
        }
    }
    let geo: Vec<LatLon> = ring
        .iter()
        .map(|&(px, py)| tile_px_to_lat_lon(zoom, tile_x, tile_y, px, py, extent))
        .collect();
    if geo.len() < 3 {
        return;
    }
    if area2 >= 0 || polys.is_empty() {
        polys.push(RawPolygon {
            exterior: geo,
            interiors: Vec::new(),
        });
    } else if let Some(last) = polys.last_mut() {
        last.interiors.push(geo);
    }
}

fn tile_px_to_lat_lon(zoom: u8, tile_x: u32, tile_y: u32, px: i32, py: i32, extent: u32) -> LatLon {
    let n = f64::from(1_u32 << zoom.min(24));
    let u = (f64::from(tile_x) + f64::from(px) / f64::from(extent)) / n;
    let v = (f64::from(tile_y) + f64::from(py) / f64::from(extent)) / n;
    let lon_deg = (u * 360.0 - 180.0).clamp(-180.0, 180.0);
    let lat_deg = atan(sinh(PI * (1.0 - 2.0 * v)))
        .to_degrees()
        .clamp(-85.051_129, 85.051_129);
    LatLon::new(lat_deg, lon_deg)
}

fn parse_classification(class_code: &str, local_type: &str) -> AirspaceClassification {
    let controlled = |class, lt| AirspaceClassification::Controlled {
        class,
        local_type: lt,
    };
    match class_code {
        "B" => controlled(ControlledAirspaceClass::ClassB, ControlledLocalType::ClassB),
        "C" => controlled(ControlledAirspaceClass::ClassC, ControlledLocalType::ClassC),
        "D" => controlled(ControlledAirspaceClass::ClassD, ControlledLocalType::ClassD),
        "P" => AirspaceClassification::SpecialUse(SuaKind::Prohibited),
        "R" => AirspaceClassification::SpecialUse(SuaKind::Restricted),
        "W" => AirspaceClassification::SpecialUse(SuaKind::Warning),
        "MOA" => AirspaceClassification::SpecialUse(SuaKind::Moa),
        "A" => AirspaceClassification::SpecialUse(SuaKind::Alert),
        "NSA" => AirspaceClassification::SpecialUse(SuaKind::NationalSecurityArea),
        _ => {
            let lt = match local_type {
                "CLASS_E2" => ControlledLocalType::ClassE2Surface,
                "CLASS_E3" => ControlledLocalType::ClassE3Extension,
                "CLASS_E4" => ControlledLocalType::ClassE4Extension,
                "CLASS_E5" => ControlledLocalType::ClassE5Transition,
                "CLASS_E6" => ControlledLocalType::ClassE6Enroute,
                _ => ControlledLocalType::ClassEOther,
            };
            controlled(ControlledAirspaceClass::ClassE, lt)
        }
    }
}

fn feet(ft: f64) -> Option<i32> {
    (f64::from(i32::MIN)..=f64::from(i32::MAX))
        .contains(&ft)
        .then(|| {
            let rounded = if ft < 0.0 { ft - 0.5 } else { ft + 0.5 };
            rounded as i32
        })
}

fn datum(s: &str) -> Option<AltitudeDatum> {
    match s.trim().to_ascii_lowercase().as_str() {
        "sfc" | "gnd" => Some(AltitudeDatum::Surface),
        "agl" => Some(AltitudeDatum::Agl),
        "msl" => Some(AltitudeDatum::Msl),
        "fl" | "std" => Some(AltitudeDatum::FlightLevel),
        "unl" | "unltd" | "unlimited" => Some(AltitudeDatum::Unlimited),
        _ => None,
    }
}
