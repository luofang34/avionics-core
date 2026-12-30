// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the satellites of the simulator will give at another place and time.

use avionics_base::earth::LatLon;
use avionics_base::memory::{Full, List};
use avionics_base::outlook::{Asked, Foreseen, Off, Outlook};
use avionics_base::readings::Feet;
use sim_geo::{Geodetic, UtcTime, egm96_undulation_m};
use sim_gnss::{Bounds, Solution};

use crate::satellites::{M_PER_FOOT, toward};

/// The last second of the year 9999. Beyond it no page has room for the date.
const LAST_S: f64 = 253_402_300_799.0;

/// Why a question about the satellites has no answer.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum NoOutlook {
    /// There is no such place on the earth.
    #[error("there is no place at latitude {} and longitude {}", .0.lat_deg, .0.lon_deg)]
    Place(LatLon),
    /// It is before 1970, or behind the year 9999, or no time at all.
    #[error("there is no time {0} seconds after the beginning of 1970 to ask about")]
    Time(f64),
    /// More satellites are over the horizon than an [`Outlook`] has room for.
    #[error("there are more satellites over the horizon than an answer has room for")]
    Satellites(#[source] Full),
}

/// Works out what a receiver in a level aircraft near the ground will have at the place and the
/// time that are `asked` about. It takes the ways of the satellites and nobody else on the air, and
/// no hills around. It is work for a question of the crew, and not for every step.
///
/// # Errors
///
/// There is no such place or time, or there is no room for the answer.
pub fn outlook(asked: Asked) -> Result<Outlook, NoOutlook> {
    if !asked.at.is_on_earth() {
        return Err(NoOutlook::Place(asked.at));
    }
    if !(0.0..=LAST_S).contains(&asked.unix_s) {
        return Err(NoOutlook::Time(asked.unix_s));
    }
    let [lat_rad, lon_rad] = [asked.at.lat_deg, asked.at.lon_deg].map(f64::to_radians);
    // At the height of the sea.
    let position = Geodetic {
        lat_rad,
        lon_rad,
        height_m: egm96_undulation_m(lat_rad, lon_rad),
    };
    let (in_view, solution) =
        sim_gnss::outlook(&position, UtcTime::from_unix_seconds(asked.unix_s));
    let mut satellites = List::new();
    for one in &in_view {
        satellites
            .push(toward(one))
            .map_err(NoOutlook::Satellites)?;
    }
    Ok(Outlook {
        asked,
        satellites,
        place: solution.as_ref().map(foreseen),
    })
}

pub(crate) fn foreseen(solution: &Solution) -> Foreseen {
    let off = |bounds: Bounds| Off {
        across: Feet(bounds.horizontal_m / M_PER_FOOT),
        height: (!solution.height_held).then_some(Feet(bounds.vertical_m / M_PER_FOOT)),
    };
    Foreseen {
        accuracy: off(solution.accuracy),
        protection: solution.protection.map(off),
        is_corrected: solution.corrected,
    }
}
