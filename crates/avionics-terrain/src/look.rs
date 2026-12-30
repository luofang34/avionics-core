// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Forward-looking terrain and obstacle scan.

use core::ops::ControlFlow;

use avionics_base::earth::{AlongAcross, LatLon};
use avionics_base::navdata::NavDb;
use libm::ceil;

use crate::runways::{Descent, Runways};
use crate::sink;
use crate::types::{
    AlertLevel, HazardAlert, HazardKind, LookOutcome, Ownship, Sensitivity, TerrainSetup,
};

/// Maximum spacing along and across track between terrain samples, nautical miles (~3 arcsec).
const STEP_NM: f64 = 0.05;
/// Clearance below which ownship is treated as impacting the surface or obstacle, feet.
const MEETS_FT: f64 = 100.0;
/// Warnings apply within the nearer half of the look-ahead distance.
const WARNING_PART: f64 = 0.5;
/// Below this height AGL near a runway, forward-looking alerts are suppressed, feet.
const LANDING_FT: f64 = 1_500.0;
/// Radius around a runway threshold for landing suppression, nautical miles.
const LANDING_NM: f64 = 2.0;
/// Required clearance per nautical mile from the nearest runway, feet.
const APPROACH_FT_PER_NM: f64 = 160.0;
/// Distance before threshold where required clearance tapers to zero, nautical miles.
const SHORT_FINAL_NM: f64 = 0.5;
/// Ground speed below which forward-looking checks are suppressed, knots.
const SLOW_KT: f64 = 40.0;
/// Corridor half-width: base offset beside ownship plus widening per NM ahead.
const WAY_NM: [f64; 2] = [0.15, 0.05];

fn half_width_nm(along_nm: f64) -> f64 {
    let [beside, widening] = WAY_NM;
    beside + along_nm * widening
}

/// Whether `setup` enables `alert`.
#[must_use]
pub const fn is_wanted(setup: &TerrainSetup, alert: &HazardAlert) -> bool {
    let sensitivity = match alert.kind {
        HazardKind::Terrain => setup.ground,
        HazardKind::Obstacle => setup.obstacles,
        HazardKind::DescentRate => setup.descent_rate,
    };
    sensitivity.gives(alert.level, alert.pressing)
}

struct Found(Option<HazardAlert>);

impl Found {
    fn add(&mut self, alert: Option<HazardAlert>, wanted: Sensitivity) {
        let Some(alert) = alert.filter(|alert| wanted.gives(alert.level, alert.pressing)) else {
            return;
        };
        if self.0.is_none_or(|was| alert.urgency() > was.urgency()) {
            self.0 = Some(alert);
        }
    }
}

struct Way<'a> {
    ownship: &'a Ownship,
    altitude_ft: f64,
    runways: Runways,
    descent: Option<Descent>,
    caution_ft: f64,
    seconds: f64,
}

impl Way<'_> {
    fn reach_nm(&self) -> f64 {
        let reach_nm = self.ownship.ground_speed_kt * self.seconds / 3_600.0;
        self.descent
            .map_or(reach_nm, |descent| descent.along_nm.min(reach_nm))
    }

    fn clearance_part(&self, along_nm: f64) -> f64 {
        self.descent.map_or(1.0, |descent| {
            ((descent.along_nm - along_nm) / SHORT_FINAL_NM).clamp(0.0, 1.0)
        })
    }

    fn wanted_ft(&self, place: AlongAcross, part: f64) -> f64 {
        let least_nm = if part < 1.0 { SHORT_FINAL_NM } else { 0.0 };
        let nm = self.runways.distance_nm(place);
        let usual = nm.map(|nm| MEETS_FT + nm.max(least_nm) * APPROACH_FT_PER_NM);
        usual.map_or(self.caution_ft, |ft| ft.min(self.caution_ft)) * part
    }

    fn seconds_to(&self, along_nm: f64) -> f64 {
        along_nm / self.ownship.ground_speed_kt * 3_600.0
    }

    fn place(&self, ahead_s: f64) -> (LatLon, f64) {
        let nm = self.ownship.ground_speed_kt * ahead_s / 3_600.0;
        let goes_on_s = ahead_s.min(self.seconds * WARNING_PART);
        let height = self.altitude_ft + self.ownship.vertical_fpm.unwrap_or(0.0) / 60.0 * goes_on_s;
        let height = self
            .descent
            .map_or(height, |descent| descent.height_ft(nm).max(height));
        (self.ownship.at.moved(self.ownship.track_deg, nm), height)
    }

    fn judge(
        &self,
        kind: HazardKind,
        (at, top_ft): (LatLon, f64),
        place: AlongAcross,
    ) -> Option<HazardAlert> {
        let ahead_s = self.seconds_to(place.along_nm);
        let (_, height) = self.place(ahead_s);
        let clearance = height - top_ft;
        if clearance >= self.caution_ft {
            return None;
        }
        let part = self.clearance_part(place.along_nm);
        if clearance >= self.wanted_ft(place, part) {
            return None;
        }
        let meets = clearance < MEETS_FT * part;
        let warning_s = self.seconds * WARNING_PART;
        let warning = meets && ahead_s <= warning_s;
        Some(HazardAlert {
            kind,
            level: if warning {
                AlertLevel::Warning
            } else {
                AlertLevel::Caution
            },
            pressing: if warning {
                ahead_s <= warning_s / 2.0
            } else {
                meets
            },
            at: Some(at),
        })
    }
}

/// Scans terrain, obstacles, and sink rate ahead of `ownship`.
#[must_use]
pub fn look(
    ownship: &Ownship,
    user_airports: &[LatLon],
    setup: &TerrainSetup,
    db: &dyn NavDb,
) -> LookOutcome {
    if !setup.alerts || ownship.terrain_failed || ownship.on_ground {
        return LookOutcome::default();
    }
    if !ownship.ground_speed_kt.is_finite() || ownship.ground_speed_kt < SLOW_KT {
        return LookOutcome::default();
    }
    let Some(altitude_ft) = ownship.altitude_ft.filter(|ft| ft.is_finite()) else {
        return LookOutcome::default();
    };
    let mut found = Found(None);
    found.add(sink::alert(ownship), setup.descent_rate);
    let runways = Runways::around(ownship, user_airports, db);
    let landing = runways
        .distance_nm(AlongAcross::default())
        .is_some_and(|nm| nm < LANDING_NM)
        && ownship.above_ground_ft.is_none_or(|ft| ft < LANDING_FT);
    if landing {
        return LookOutcome {
            alert: found.0,
            ..LookOutcome::default()
        };
    }
    let way = Way {
        ownship,
        altitude_ft,
        descent: runways.descent(ownship, half_width_nm),
        runways,
        caution_ft: setup.caution.ft(),
        seconds: setup.look_ahead.seconds(),
    };
    let mut uncharted = false;
    if setup.ground != Sensitivity::Off {
        let looked = ground(&way, setup.ground, db);
        found.add(looked.alert, setup.ground);
        uncharted = looked.uncharted;
    }
    if setup.obstacles != Sensitivity::Off {
        scan_obstacles(&way, setup.obstacles, db, &mut found);
    }
    LookOutcome {
        to_runway: way.descent.is_some(),
        alert: found.0,
        uncharted,
    }
}

fn scan_obstacles(way: &Way<'_>, wanted: Sensitivity, db: &dyn NavDb, found: &mut Found) {
    let reach_nm = way.reach_nm();
    let _scanned = db.obstacles(
        way.ownship.at,
        reach_nm.max(0.5),
        usize::MAX,
        &mut |obstacle| {
            let place = obstacle.at.about(way.ownship.at, way.ownship.track_deg);
            if (0.0..=reach_nm).contains(&place.along_nm)
                && place.across_nm.abs() <= half_width_nm(place.along_nm)
            {
                let top = (obstacle.at, obstacle.top_msl_ft);
                found.add(way.judge(HazardKind::Obstacle, top, place), wanted);
            }
            ControlFlow::Continue(())
        },
    );
}

struct Met {
    found: Found,
    closest: Option<(f64, LatLon)>,
}

impl Met {
    const NOTHING: Self = Self {
        found: Found(None),
        closest: None,
    };

    fn add(
        &mut self,
        (at, top_ft): (LatLon, f64),
        height: f64,
        alert: Option<HazardAlert>,
        wanted: Sensitivity,
    ) {
        let clearance = height - top_ft;
        if self
            .closest
            .is_none_or(|(least, _)| least > 0.0 && clearance < least)
        {
            self.closest = Some((clearance, at));
        }
        self.found.add(alert, wanted);
    }

    fn alert(self) -> Option<HazardAlert> {
        let at = self.closest.map(|(_, at)| at);
        self.found.0.map(|alert| HazardAlert { at, ..alert })
    }
}

fn ground(way: &Way<'_>, wanted: Sensitivity, db: &dyn NavDb) -> LookOutcome {
    let mut uncharted = false;
    let [mut on_track, mut beside] = [Met::NOTHING; 2];
    let right_deg = way.ownship.track_deg + 90.0;
    for along_nm in places(way.reach_nm()) {
        let (middle, height) = way.place(way.seconds_to(along_nm));
        let judge = |top, across_nm| {
            way.judge(
                HazardKind::Terrain,
                top,
                AlongAcross {
                    along_nm,
                    across_nm,
                },
            )
        };
        if let Some(top_ft) = db.terrain_ft(middle).ok().flatten() {
            on_track.add(
                (middle, top_ft),
                height,
                judge((middle, top_ft), 0.0),
                wanted,
            );
        } else {
            uncharted = true;
        }
        for nm in places(half_width_nm(along_nm)).skip(1) {
            for across_nm in [nm, -nm] {
                let at = middle.moved(right_deg, across_nm);
                if let Some(top_ft) = db.terrain_ft(at).ok().flatten() {
                    beside.add((at, top_ft), height, judge((at, top_ft), across_nm), wanted);
                }
            }
        }
    }
    let mut found = Found(None);
    for met in [on_track, beside] {
        found.add(met.alert(), wanted);
    }
    LookOutcome {
        alert: found.0,
        uncharted,
        to_runway: false,
    }
}

fn places(far_nm: f64) -> impl Iterator<Item = f64> {
    let steps = ceil(far_nm.max(0.0) / STEP_NM).max(1.0);
    (0..=steps as u32).map(move |step| far_nm.max(0.0) * f64::from(step) / steps)
}
