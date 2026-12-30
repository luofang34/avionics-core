// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Excessive descent rate envelope relative to height above ground.

use libm::fabs;

use crate::types::{AlertLevel, HazardAlert, HazardKind, Ownship};

/// Piecewise-linear curve of `[sink_rate_fpm, height_agl_ft]` corners.
type Line = [[f64; 2]; 4];

const CAUTION: Line = [
    [1_220.0, 0.0],
    [2_285.0, 1_455.0],
    [4_930.0, 3_065.0],
    [12_000.0, 5_555.0],
];
const WARNING: Line = [
    [1_220.0, 0.0],
    [2_325.0, 1_090.0],
    [4_985.0, 2_440.0],
    [12_000.0, 4_430.0],
];
/// Time-to-impact below which a sink-rate warning becomes pressing, seconds.
const PRESSING_S: f64 = 10.0;

fn height_ft(line: &Line, fpm: f64) -> Option<f64> {
    let mut height = None;
    for pair in line.windows(2) {
        let [from_pt, to_pt] = pair else {
            continue;
        };
        let [from, low_ft] = *from_pt;
        let [to, high_ft] = *to_pt;
        if fpm > from {
            let part = ((fpm - from) / (to - from)).min(1.0);
            height = Some(low_ft + part * (high_ft - low_ft));
        }
    }
    height
}

/// Evaluates the excessive descent rate envelope for `ownship`.
pub(crate) fn alert(ownship: &Ownship) -> Option<HazardAlert> {
    let above = ownship.above_ground_ft?;
    let sink = -ownship.air_vs_fpm;
    if !above.is_finite() || !sink.is_finite() {
        return None;
    }
    let [caution, warning] = [height_ft(&CAUTION, sink)?, height_ft(&WARNING, sink)?];
    let (level, pressing) = if above < warning {
        let left_s = if fabs(sink) > 0.0 {
            above / sink * 60.0
        } else {
            f64::INFINITY
        };
        (AlertLevel::Warning, left_s < PRESSING_S)
    } else if above < caution {
        (AlertLevel::Caution, above < (caution + warning) / 2.0)
    } else {
        return None;
    };
    Some(HazardAlert {
        kind: HazardKind::DescentRate,
        level,
        pressing,
        at: None,
    })
}
