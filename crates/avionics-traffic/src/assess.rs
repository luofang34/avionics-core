// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Track evaluation, filtering, sorting, and alert-call tracking without allocation.

use core::cmp::Ordering;

use avionics_base::memory::List;
use libm::{cos, fabs, sin};

use crate::protection::Protection;
use crate::types::{Ownship, Threat, Traffic, TrafficService, TrafficSetup, TrafficTrack};

/// Proximity vertical threshold, feet.
pub const NEAR_FT: f64 = 1_200.0;
/// Proximity horizontal threshold, nautical miles.
pub const NEAR_NM: f64 = 6.0;
/// Targets not heard for this many seconds are dropped.
pub const LOST_S: f64 = 12.0;

/// An aural traffic call produced by a step of [`TrafficState::follow`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    /// New traffic advisory or full traffic service became available.
    Traffic,
    /// Traffic service degraded below its previous level.
    TrafficLost,
}

/// Summary of one [`TrafficState::follow`] step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrafficOutcome {
    /// Current service level after this step.
    pub service: TrafficService,
    /// Whether a previously unheard target entered [`Threat::Alert`].
    pub new_alert: bool,
    /// How many eligible targets could not fit into the fixed-capacity track list.
    pub dropped: usize,
    /// Aural calls triggered during this step.
    pub calls: List<Call, 2>,
}

/// Fixed-capacity traffic tracker that holds assessed tracks, service level, and silence state.
#[derive(Debug, Clone, PartialEq)]
pub struct TrafficState<const N: usize> {
    service: TrafficService,
    tracks: List<TrafficTrack, N>,
    silenced: bool,
}

impl<const N: usize> Default for TrafficState<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> TrafficState<N> {
    /// Creates an empty tracker with no service.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            service: TrafficService::None,
            tracks: List::new(),
            silenced: false,
        }
    }

    /// Current traffic service level.
    #[must_use]
    pub const fn service(&self) -> TrafficService {
        self.service
    }

    /// Assessed tracks, highest threat first then nearest first.
    #[must_use]
    pub fn tracks(&self) -> &[TrafficTrack] {
        self.tracks.items()
    }

    /// Highest-priority active traffic advisory, if any.
    #[must_use]
    pub fn alert(&self) -> Option<&TrafficTrack> {
        self.tracks
            .items()
            .first()
            .filter(|track| track.threat == Threat::Alert)
    }

    /// Whether the current advisory has been silenced by the crew.
    #[must_use]
    pub const fn is_silenced(&self) -> bool {
        self.silenced
    }

    /// Silences the current traffic advisory until a new target becomes an alert.
    pub const fn silence(&mut self) {
        self.silenced = true;
    }

    /// Whether there is an active traffic advisory that has not been silenced.
    #[must_use]
    pub fn is_telling_alert(&self) -> bool {
        self.alert().is_some() && !self.silenced
    }

    /// Whether full traffic service (including ground rebroadcast) is not available.
    #[must_use]
    pub fn lacks_full_service(&self) -> bool {
        self.service < TrafficService::Full
    }

    /// Updates service status, evaluates `received` against `ownship`, keeps up to `N` tracks
    /// ordered by threat descending then distance ascending, and reports any aural calls.
    pub fn follow(
        &mut self,
        service: TrafficService,
        ownship: Option<&Ownship>,
        received: Option<&[Traffic]>,
        setup: TrafficSetup,
        lost_is_called: bool,
    ) -> TrafficOutcome {
        let setup = setup.in_force();
        let was = core::mem::replace(&mut self.service, service);
        let mut calls: List<Call, 2> = List::new();
        if service < was && lost_is_called {
            push_call(&mut calls, Call::TrafficLost);
        }
        let service_restored = service == TrafficService::Full && was != TrafficService::Full;
        if service_restored {
            push_call(&mut calls, Call::Traffic);
        }
        let (Some(received), Some(ownship)) = (received, ownship) else {
            self.tracks.clear();
            self.silenced = false;
            return TrafficOutcome {
                service,
                new_alert: false,
                dropped: 0,
                calls,
            };
        };
        let mut next: List<TrafficTrack, N> = List::new();
        let mut dropped = 0_usize;
        for report in received {
            let Some(mut track) = judge_one(ownship, report) else {
                continue;
            };
            if !setup.alerts || ownship.on_ground {
                track.threat = track.threat.min(Threat::Near);
            }
            let shown = matches!(track.threat, Threat::Alert | Threat::Ground)
                || setup.altitude.shows(track.above_ft);
            if !shown {
                continue;
            }
            let was_full = next.len() == N;
            if !insert_sorted(&mut next, track) || was_full {
                dropped = dropped.saturating_add(1);
            }
        }
        let new_alert = next
            .items()
            .iter()
            .any(|now| now.threat == Threat::Alert && !self.was_alert(&now.traffic.ident));
        if new_alert && !service_restored {
            push_call(&mut calls, Call::Traffic);
        }
        self.tracks = next;
        self.silenced = self.silenced && !new_alert && self.alert().is_some();
        TrafficOutcome {
            service,
            new_alert,
            dropped,
            calls,
        }
    }

    fn was_alert(&self, ident: &avionics_base::memory::Ident) -> bool {
        self.tracks
            .items()
            .iter()
            .any(|was| was.threat == Threat::Alert && was.traffic.ident == *ident)
    }
}

/// Evaluates one traffic report relative to `ownship`. Returns `None` for stale targets
/// (`age_s >= LOST_S` or non-finite age).
#[must_use]
pub fn judge_one(ownship: &Ownship, traffic: &Traffic) -> Option<TrafficTrack> {
    if !traffic.age_s.is_finite() || traffic.age_s >= LOST_S {
        return None;
    }
    let own_ft = ownship.gps_altitude_ft.or(ownship.pressure_altitude_ft);
    let climb_fpm = ownship.gps_vertical_fpm.unwrap_or(ownship.vs_fpm);
    let above_ft = traffic
        .altitude_ft
        .zip(ownship.pressure_altitude_ft)
        .map(|(its, own)| its - own);
    let own_vel = velocity(ownship.ground_speed_kt, ownship.track_deg);
    let its_vel = traffic
        .track_deg
        .map(|track| velocity(traffic.ground_speed_kt, track));
    let mut track = TrafficTrack {
        traffic: *traffic,
        threat: Threat::Ground,
        distance_nm: ownship.at.distance_nm(traffic.at),
        bearing_deg: ownship.at.course_deg(traffic.at),
        above_ft,
        relative_kt: its_vel.map(|its| [its[0] - own_vel[0], its[1] - own_vel[1]]),
    };
    if !traffic.on_ground && !traffic.vehicle {
        track.threat = threat(&track, own_ft, climb_fpm);
    }
    Some(track)
}

fn velocity(speed_kt: f64, track_deg: f64) -> [f64; 2] {
    let track = track_deg.to_radians();
    [speed_kt * cos(track), speed_kt * sin(track)]
}

fn threat(track: &TrafficTrack, own_ft: Option<f64>, climb_fpm: f64) -> Threat {
    if let Some((above, own_ft)) = track.above_ft.zip(own_ft) {
        let [north, east] = track.place_nm();
        let [to_north, to_east] = track.relative_kt.unwrap_or_default();
        let climb = track.traffic.vs_fpm - climb_fpm;
        let protection = Protection::around(own_ft);
        if protection.is_entered([north, east, above], [to_north, to_east, climb]) {
            return Threat::Alert;
        }
    }
    let height = track.above_ft.map_or(0.0, fabs);
    if height <= NEAR_FT && track.distance_nm <= NEAR_NM {
        Threat::Near
    } else {
        Threat::Other
    }
}

fn order(a: &TrafficTrack, b: &TrafficTrack) -> Ordering {
    b.threat
        .cmp(&a.threat)
        .then_with(|| a.distance_nm.total_cmp(&b.distance_nm))
}

/// Inserts `track` in sorted order; when full, replaces the lowest-priority entry only if `track`
/// outranks it. Returns `true` if `track` was kept.
fn insert_sorted<const N: usize>(list: &mut List<TrafficTrack, N>, track: TrafficTrack) -> bool {
    if N == 0 {
        return false;
    }
    let pos = list
        .items()
        .iter()
        .position(|existing| order(&track, existing).is_lt())
        .unwrap_or_else(|| list.len());
    if list.len() < N {
        return list.insert(pos, track).is_ok();
    }
    if pos >= N {
        return false;
    }
    let last = N.saturating_sub(1);
    let _ = list.remove(last);
    list.insert(pos, track).is_ok()
}

fn push_call(calls: &mut List<Call, 2>, call: Call) {
    if calls.push(call).is_err() {
        // Unreachable in practice: at most TrafficLost and Traffic are emitted per step.
    }
}
