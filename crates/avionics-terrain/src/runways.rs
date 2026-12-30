// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Nearby runways and glide-slope approach detection without allocation.

use core::ops::ControlFlow;

use avionics_base::earth::{AlongAcross, FEET_PER_NM, LatLon, wrap_180};
use avionics_base::memory::List;
use avionics_base::navdata::{NavDb, PointKind};
use libm::{fabs, sqrt, tan};

use crate::types::Ownship;

/// Maximum nearest airports queried for runways.
const AIRPORTS: usize = 4;
/// Maximum runway ends stored across the queried airports.
const MAX_ENDS: usize = 32;
/// Maximum fallback airport/user-airport points stored.
const MAX_POINTS: usize = 16;
/// Assumed touchdown point behind the runway threshold, nautical miles (~1,000 ft).
const TOUCHES_NM: f64 = 0.165;
/// Steepest descent angle treated as a normal approach, degrees.
const STEEP_DEG: f64 = 5.5;
/// Acceptable sink fraction relative to the geometric slope to the runway.
const SINKS_PART: [f64; 2] = [2.0 / 3.0, 1.5];
/// Maximum track offset from the runway direction, degrees.
const OFFSET_DEG: f64 = 30.0;

/// Geometric glide path toward an approached runway.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Descent {
    /// Distance along the track to the runway threshold, nautical miles.
    pub(crate) along_nm: f64,
    slope: f64,
    elevation_ft: f64,
}

impl Descent {
    /// Height of the glide path `along_nm` ahead of ownship, feet MSL.
    pub(crate) fn height_ft(&self, along_nm: f64) -> f64 {
        self.elevation_ft + (self.along_nm - along_nm + TOUCHES_NM) * self.slope
    }
}

#[derive(Debug, Clone, Copy)]
struct End {
    place: AlongAcross,
    turned_deg: f64,
    elevation_ft: f64,
}

/// Nearby runway ends and unrunwayed airport points expressed in ownship's track frame.
#[derive(Debug, Clone)]
pub(crate) struct Runways {
    ends: List<End, MAX_ENDS>,
    points: List<AlongAcross, MAX_POINTS>,
}

impl Runways {
    /// Collects runways of the nearest airports plus any user-stored airport positions.
    pub(crate) fn around(ownship: &Ownship, user_airports: &[LatLon], db: &dyn NavDb) -> Self {
        let place = |at: LatLon| at.about(ownship.at, ownship.track_deg);
        let mut found = Self {
            ends: List::new(),
            points: List::new(),
        };
        for &at in user_airports {
            push_point(&mut found.points, place(at));
        }
        let mut idents: List<avionics_base::memory::Ident, AIRPORTS> = List::new();
        let mut fallback: List<LatLon, AIRPORTS> = List::new();
        let _found = db.nearest(PointKind::Airport, ownship.at, AIRPORTS, &mut |point| {
            if idents.push(point.ident).is_err() || fallback.push(point.at).is_err() {
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        });
        for (idx, ident) in idents.items().iter().enumerate() {
            let before = found.ends.len();
            let _ok = db.airport(ident.as_str(), &mut |airport| {
                for runway in airport.runways {
                    for end in &runway.ends {
                        let entry = End {
                            place: place(end.threshold),
                            turned_deg: fabs(wrap_180(end.course_deg - ownship.track_deg)),
                            elevation_ft: end.elevation_ft,
                        };
                        push_end(&mut found.ends, entry);
                    }
                }
            });
            if found.ends.len() == before
                && let Some(&at) = fallback.items().get(idx)
            {
                push_point(&mut found.points, place(at));
            }
        }
        found
    }

    /// Distance from `from` to the nearest runway threshold or airport point, nautical miles.
    pub(crate) fn distance_nm(&self, from: AlongAcross) -> Option<f64> {
        let places = self
            .ends
            .items()
            .iter()
            .map(|end| end.place)
            .chain(self.points.items().iter().copied());
        places
            .map(|place| {
                let along = place.along_nm - from.along_nm;
                let across = place.across_nm - from.across_nm;
                along * along + across * across
            })
            .min_by(f64::total_cmp)
            .map(sqrt)
    }

    /// Returns the glide path to the runway ownship appears to be descending toward, if any.
    pub(crate) fn descent(
        &self,
        ownship: &Ownship,
        half_width_nm: impl Fn(f64) -> f64,
    ) -> Option<Descent> {
        let (altitude_ft, vertical_fpm) = ownship.altitude_ft.zip(ownship.vertical_fpm)?;
        if ownship.ground_speed_kt <= 0.0 {
            return None;
        }
        let sinks = -vertical_fpm * 60.0 / ownship.ground_speed_kt;
        let steepest = tan(STEEP_DEG.to_radians()) * FEET_PER_NM;
        let [least, most] = SINKS_PART;
        self.ends
            .items()
            .iter()
            .filter_map(|end| {
                let along_nm = end.place.along_nm;
                let in_the_way = along_nm > 0.0
                    && fabs(end.place.across_nm) <= half_width_nm(along_nm)
                    && end.turned_deg <= OFFSET_DEG;
                let slope = (altitude_ft - end.elevation_ft) / (along_nm + TOUCHES_NM);
                let comes_down = slope > 0.0
                    && slope <= steepest
                    && (slope * least..=slope * most).contains(&sinks);
                (in_the_way && comes_down).then_some(Descent {
                    along_nm,
                    slope,
                    elevation_ft: end.elevation_ft,
                })
            })
            .min_by(|a, b| fabs(a.slope - sinks).total_cmp(&fabs(b.slope - sinks)))
    }
}

fn push_end(list: &mut List<End, MAX_ENDS>, end: End) {
    if list.push(end).is_err() {
        // Bounded to MAX_ENDS nearest runway ends.
    }
}

fn push_point(list: &mut List<AlongAcross, MAX_POINTS>, point: AlongAcross) {
    if list.push(point).is_err() {
        // Bounded to MAX_POINTS fallback airport points.
    }
}
