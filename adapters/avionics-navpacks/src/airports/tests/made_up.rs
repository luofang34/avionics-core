// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Five airports that do not exist, in the middle of oceans.

use alloc::boxed::Box;
use alloc::vec::Vec;

use flightbag_core::AuthoritySource;
use flightbag_core::airport::{
    AerodromeTier, AirportFrequency, AirportIds, AirportLightingPolicy, AirportRecord,
    ApproachLightSystem, CompactCode, DEFAULT_VGSI_AZIMUTH_DEG, FrequencyRole, LightGroupMask,
    LightingSchedule, RunwayEdgeLightIntensity, RunwayEndRecord, RunwayRecord, RunwaySurfaceKind,
    VgsiSystem, facility_code_of, offset_deg,
};

/// Where the largest of them is.
pub(crate) const NORTH_MEADOW: (f64, f64) = (10.0, -30.0);
/// The day from which the American ones are good.
const NOVEMBER: [u16; 3] = [2026, 11, 26];
/// How far the first threshold of its longest runway is displaced, metres.
pub(super) const DISPLACED_M: f32 = 300.0;

fn code(text: &str) -> CompactCode {
    CompactCode::parse(text).unwrap()
}

/// A runway of `length_m` from `from` towards `course_deg`.
fn runway(
    idents: [&str; 2],
    from: (f64, f64),
    course_deg: f32,
    length_m: f32,
    surface: RunwaySurfaceKind,
) -> RunwayRecord {
    let course = f64::from(course_deg).to_radians();
    let ends = [from, offset_deg(from, course, f64::from(length_m))];
    let end = |at: usize, true_heading_deg: f32| RunwayEndRecord {
        designator: code(idents[at]),
        lat_deg: ends[at].0,
        lon_deg: ends[at].1,
        elevation_msl_m: 100.0,
        displaced_threshold_m: 0.0,
        true_heading_deg,
        magnetic_heading_deg: true_heading_deg,
        glidepath_deg: 3.0,
        has_ils: false,
        vgsi: VgsiSystem::None,
        vgsi_azimuth_deg: DEFAULT_VGSI_AZIMUTH_DEG,
        approach_lights: ApproachLightSystem::None,
        has_reil: false,
        has_centerline_lights: false,
        has_tdz_lights: false,
    };
    RunwayRecord {
        id: CompactCode::joined(code(idents[0]), code(idents[1])).unwrap(),
        length_m,
        width_m: 30.0,
        surface,
        edge_lights: RunwayEdgeLightIntensity::Medium,
        ends: [end(0, course_deg), end(1, course_deg + 180.0)],
    }
}

/// An airport of another country with one runway, which nobody controls.
fn abroad(ident: &str, at: (f64, f64), surface: RunwaySurfaceKind) -> AirportRecord {
    let primary = code(ident);
    let mut record = AirportRecord {
        ids: AirportIds {
            primary,
            icao: None,
            faa_lid: Some(primary),
            iata: None,
        },
        facility: facility_code_of(primary).unwrap(),
        name: "Farther Reef".into(),
        municipality: "Elsewhere".into(),
        country_iso2: *b"ZZ",
        region_code: code("ZZ-1"),
        lat_deg: at.0,
        lon_deg: at.1,
        elevation_msl_m: 100.0,
        mag_var_deg: 0.0,
        towered: false,
        tier: AerodromeTier::Tier4Minor,
        longest_runway_m: 0.0,
        hard_surface: false,
        authority: AuthoritySource::RegionalAip,
        effective_ymd: [2020, 1, 1],
        lighting: AirportLightingPolicy {
            schedule: LightingSchedule::Continuous,
            ..AirportLightingPolicy::default()
        },
        runways: Box::from([runway(["18", "36"], at, 180.0, 900.0, surface)]),
        frequencies: Box::default(),
    };
    record.classify();
    record
}

/// The same in the United States.
fn american(ident: &str, name: &str, at: (f64, f64)) -> AirportRecord {
    AirportRecord {
        name: name.into(),
        municipality: "Sampleton".into(),
        country_iso2: *b"US",
        region_code: code("US-QQ"),
        authority: AuthoritySource::FaaNasr,
        effective_ymd: NOVEMBER,
        ..abroad(ident, at, RunwaySurfaceKind::Asphalt)
    }
}

fn frequencies(all: &[(FrequencyRole, u32)]) -> Box<[AirportFrequency]> {
    let each = all
        .iter()
        .map(|&(role, khz)| AirportFrequency { role, khz });
    each.collect()
}

/// The least of the American ones, where a pilot switches the lights on.
fn south_meadow() -> AirportRecord {
    AirportRecord {
        lighting: AirportLightingPolicy {
            pcl_freq_khz: Some(122_800),
            pcl_groups: LightGroupMask::EDGE,
            ..AirportLightingPolicy::default()
        },
        frequencies: frequencies(&[(FrequencyRole::Ctaf, 122_800)]),
        ..american("QQAB", "South Meadow", (9.5, -30.0))
    }
}

/// The largest, with a tower and two runways, the shorter one first.
fn north_meadow() -> AirportRecord {
    let turf = runway(
        ["18", "36"],
        NORTH_MEADOW,
        180.0,
        1_200.0,
        RunwaySurfaceKind::Turf,
    );
    let mut long = runway(
        ["09", "27"],
        NORTH_MEADOW,
        90.0,
        3_000.0,
        RunwaySurfaceKind::Concrete,
    );
    long.ends[0].displaced_threshold_m = DISPLACED_M;
    let mut record = AirportRecord {
        towered: true,
        lighting: AirportLightingPolicy {
            schedule: LightingSchedule::DuskToDawn,
            ..AirportLightingPolicy::default()
        },
        runways: Box::from([turf, long]),
        frequencies: frequencies(&[
            (FrequencyRole::Ctaf, 118_100),
            (FrequencyRole::Tower, 118_100),
            (FrequencyRole::Atis, 127_000),
        ]),
        ..american("QQAA", "North Meadow", NORTH_MEADOW)
    };
    record.classify();
    record
}

/// All five: the American ones, two on either side of the date line, and one far south of them.
pub(crate) fn records() -> Vec<AirportRecord> {
    Vec::from([
        south_meadow(),
        north_meadow(),
        abroad("QQBA", (-10.0, 175.0), RunwaySurfaceKind::Gravel),
        abroad("QQCA", (-10.5, -170.0), RunwaySurfaceKind::Water),
        abroad("QQCB", (-50.0, -170.0), RunwaySurfaceKind::Unknown),
    ])
}
