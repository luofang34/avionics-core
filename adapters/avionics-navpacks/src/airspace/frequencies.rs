// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The frequencies of whoever controls an airspace, as the archive writes them.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::navdata::FrequencyUse;
use flightbag_core::CommFrequencyRole;

/// An owned airspace controller frequency parsed from the archive tag string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OfferedFrequency {
    pub(super) service: String,
    pub(super) khz: u32,
    pub(super) usable: FrequencyUse,
    pub(super) part_time: bool,
    pub(super) notes: Vec<String>,
}

/// Reads `126.00|TWR|WILMINGTON|;118.35|APCH|PHILADELPHIA|LOW`: megahertz, service, call sign
/// and sector of each. What cannot be read is left out.
pub(super) fn read(published: &str) -> Vec<OfferedFrequency> {
    published.split(';').filter_map(record).collect()
}

fn record(written: &str) -> Option<OfferedFrequency> {
    let mut fields = written.split('|');
    let megahertz: f64 = fields.next()?.trim().parse().ok()?;
    let code = fields.next()?;
    let call_sign = fields.next().unwrap_or_default().trim();
    let sector = fields.next().unwrap_or_default().trim();
    let scaled = megahertz * 1_000.0;
    let khz_f = if scaled < 0.0 {
        scaled - 0.5
    } else {
        scaled + 0.5
    };
    let khz = (khz_f > 0.0 && khz_f < 1e6).then_some(khz_f as u32)?;
    if !(108_000..=137_000).contains(&khz) {
        return None;
    }
    let role = (0..=u8::MAX)
        .map_while(CommFrequencyRole::from_u8)
        .find(|role| role.code() == code)
        .unwrap_or(CommFrequencyRole::Other);
    let label = service(role);
    let full_service = format!("{call_sign} {label}").trim_start().to_owned();
    let notes = if sector.is_empty() {
        Vec::new()
    } else {
        alloc::vec![format!("Sector: {sector}")]
    };
    Some(OfferedFrequency {
        service: full_service,
        khz,
        usable: usable(role),
        part_time: false,
        notes,
    })
}

const fn usable(role: CommFrequencyRole) -> FrequencyUse {
    match role {
        CommFrequencyRole::Atis | CommFrequencyRole::Awos => FrequencyUse::ReceiveOnly,
        _ => FrequencyUse::TalkAndListen,
    }
}

const fn service(role: CommFrequencyRole) -> &'static str {
    match role {
        CommFrequencyRole::Atis => "ATIS",
        CommFrequencyRole::Awos => "AWOS",
        CommFrequencyRole::Clearance => "Clearance",
        CommFrequencyRole::Ground => "Ground",
        CommFrequencyRole::Tower => "Tower",
        CommFrequencyRole::Ctaf => "CTAF",
        CommFrequencyRole::Unicom => "Unicom",
        CommFrequencyRole::Multicom => "Multicom",
        CommFrequencyRole::Approach => "Approach",
        CommFrequencyRole::Departure => "Departure",
        CommFrequencyRole::Center => "Center",
        CommFrequencyRole::Fss | CommFrequencyRole::Emergency | CommFrequencyRole::Other => "Other",
    }
}
