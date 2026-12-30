// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Protected airspace volume around ownship for traffic advisory prediction.

use libm::{fabs, sqrt};

/// Protected cylinder and look-ahead time used to raise a traffic advisory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Protection {
    /// Look-ahead time window, seconds.
    pub seconds: f64,
    /// Half-height of the protected cylinder, feet.
    pub height_ft: f64,
    /// Radius of the protected cylinder, nautical miles.
    pub within_nm: f64,
}

impl Protection {
    /// Protected volume parameters as a function of ownship altitude in feet.
    ///
    /// Low-altitude envelopes are tighter to reduce nuisance advisories in terminal and pattern
    /// traffic; higher altitudes expand both look-ahead time and radius.
    #[must_use]
    pub const fn around(altitude_ft: f64) -> Self {
        let [seconds, height_ft, within_nm] = if altitude_ft < 5_000.0 {
            [30.0, 850.0, 0.35]
        } else if altitude_ft < 10_000.0 {
            [40.0, 850.0, 0.55]
        } else if altitude_ft < 20_000.0 {
            [45.0, 850.0, 0.80]
        } else if altitude_ft <= 42_000.0 {
            [48.0, 850.0, 1.10]
        } else {
            [48.0, 1_200.0, 1.10]
        };
        Self {
            seconds,
            height_ft,
            within_nm,
        }
    }

    /// Whether a target starting at relative `place = [north_nm, east_nm, above_ft]` moving at
    /// `moves = [north_kt, east_kt, climb_fpm]` enters this protected volume within
    /// [`Self::seconds`].
    #[must_use]
    pub fn is_entered(&self, place: [f64; 3], moves: [f64; 3]) -> bool {
        let [north, east, above] = place;
        let [to_north, to_east] = [moves[0], moves[1]].map(|kt| kt / 3_600.0);
        let climb = moves[2] / 60.0;
        let level = while_within(climb, above, self.height_ft);
        let near = {
            let a = to_north * to_north + to_east * to_east;
            let b = north * to_north + east * to_east;
            let c = north * north + east * east - self.within_nm * self.within_nm;
            if a < 1.0e-12 {
                (c <= 0.0).then_some([0.0, f64::INFINITY])
            } else {
                let root = b * b - a * c;
                (root >= 0.0).then(|| [(-b - sqrt(root)) / a, (-b + sqrt(root)) / a])
            }
        };
        let (Some(level), Some(near)) = (level, near) else {
            return false;
        };
        let from = level[0].max(near[0]).max(0.0);
        let to = level[1].min(near[1]).min(self.seconds);
        from <= to
    }
}

/// Time interval during which `start + rate * t` stays within `[-limit, limit]`.
fn while_within(rate: f64, start: f64, limit: f64) -> Option<[f64; 2]> {
    if fabs(rate) < 1.0e-9 {
        return (fabs(start) <= limit).then_some([f64::NEG_INFINITY, f64::INFINITY]);
    }
    let [a, b] = [(-limit - start) / rate, (limit - start) / rate];
    Some([a.min(b), a.max(b)])
}
