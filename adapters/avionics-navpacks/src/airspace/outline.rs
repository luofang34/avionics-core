// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Flat-plane geometry, ring orientation, and outline simplification for airspaces.

use alloc::vec;
use alloc::vec::Vec;

use avionics_base::earth::{LatLon, wrap_180};
use libm::{cos, hypot};

/// `at` on a flat map around `centre`, nautical miles east and north.
pub(super) fn flat(at: LatLon, centre: LatLon) -> [f64; 2] {
    let east = wrap_180(at.lon_deg - centre.lon_deg);
    [
        east * cos(centre.lat_deg.to_radians()) * 60.0,
        (at.lat_deg - centre.lat_deg) * 60.0,
    ]
}

fn signed_area2_nm2(outline: &[LatLon]) -> f64 {
    let Some(first) = outline.first() else {
        return 0.0;
    };
    let ring: Vec<[f64; 2]> = outline.iter().map(|at| flat(*at, *first)).collect();
    let len = ring.len();
    let mut twice = 0.0;
    for (idx, a) in ring.iter().enumerate() {
        let next = if idx.wrapping_add(1) == len {
            0
        } else {
            idx.wrapping_add(1)
        };
        if let Some(b) = ring.get(next) {
            twice += a[0] * b[1] - b[0] * a[1];
        }
    }
    twice
}

pub(super) fn area_nm2(outline: &[LatLon]) -> f64 {
    signed_area2_nm2(outline).abs() / 2.0
}

/// Ensures the airspace interior is on the left when walking a ring:
/// outer rings counter-clockwise (positive area), holes clockwise (negative area).
pub(super) fn orient_ring(ring: &mut [LatLon], is_hole: bool) {
    let twice = signed_area2_nm2(ring);
    if (is_hole && twice > 0.0) || (!is_hole && twice < 0.0) {
        ring.reverse();
    }
}

/// The mean corner of `outline`, to look up the ground under it.
pub(super) fn middle(outline: &[LatLon]) -> LatLon {
    let count = outline.len().max(1) as f64;
    let sum = outline.iter().fold([0.0, 0.0], |[lat, lon], at| {
        [lat + at.lat_deg, lon + at.lon_deg]
    });
    LatLon::new(sum[0] / count, sum[1] / count)
}

/// Simplifies a closed ring so that every dropped vertex lies within `coarse_nm` of the kept
/// segments (iterative Ramer-Douglas-Peucker). Keeps at least 3 points.
pub(super) fn simplify_ring(ring: &[LatLon], coarse_nm: f64) -> Vec<LatLon> {
    if !coarse_nm.is_finite() || coarse_nm <= 0.0 || ring.len() <= 3 {
        return ring.to_vec();
    }
    let Some(centre) = ring.first().copied() else {
        return Vec::new();
    };
    let pts: Vec<[f64; 2]> = ring.iter().map(|at| flat(*at, centre)).collect();
    let len = pts.len();
    let mut keep = vec![false; len];
    let Some((far_a, far_b)) = farthest_pair(&pts) else {
        return ring.to_vec();
    };
    if let Some(slot) = keep.get_mut(far_a) {
        *slot = true;
    }
    if let Some(slot) = keep.get_mut(far_b) {
        *slot = true;
    }
    // Split the closed loop into two open chains: far_a..=far_b and far_b..=far_a.
    let chain = |start: usize, end: usize| -> Vec<usize> {
        let mut out = Vec::new();
        let mut cur = start;
        for _ in 0..=len {
            out.push(cur);
            if cur == end {
                break;
            }
            cur = cur.wrapping_add(1) % len;
        }
        out
    };
    mark_rdp(&pts, &chain(far_a, far_b), coarse_nm, &mut keep);
    mark_rdp(&pts, &chain(far_b, far_a), coarse_nm, &mut keep);
    let kept: Vec<LatLon> = ring
        .iter()
        .zip(keep.iter())
        .filter_map(|(at, &k)| k.then_some(*at))
        .collect();
    if kept.len() >= 3 { kept } else { ring.to_vec() }
}

fn farthest_pair(pts: &[[f64; 2]]) -> Option<(usize, usize)> {
    let first = *pts.first()?;
    let mut a = 0_usize;
    let mut best = -1.0_f64;
    for (idx, p) in pts.iter().enumerate() {
        let d = hypot(p[0] - first[0], p[1] - first[1]);
        if d > best {
            best = d;
            a = idx;
        }
    }
    let anchor = *pts.get(a)?;
    let mut b = a;
    let mut best = -1.0_f64;
    for (idx, p) in pts.iter().enumerate() {
        let d = hypot(p[0] - anchor[0], p[1] - anchor[1]);
        if d > best {
            best = d;
            b = idx;
        }
    }
    Some((a, b))
}

fn mark_rdp(pts: &[[f64; 2]], chain: &[usize], coarse_nm: f64, keep: &mut [bool]) {
    let mut stack = vec![(0_usize, chain.len().saturating_sub(1))];
    while let Some((lo, hi)) = stack.pop() {
        if hi <= lo.saturating_add(1) {
            continue;
        }
        let (Some(&i_lo), Some(&i_hi)) = (chain.get(lo), chain.get(hi)) else {
            continue;
        };
        let (Some(&a), Some(&b)) = (pts.get(i_lo), pts.get(i_hi)) else {
            continue;
        };
        let mut max_d = -1.0_f64;
        let mut max_pos = lo;
        for pos in lo.saturating_add(1)..hi {
            if let Some(&p) = chain.get(pos).and_then(|idx| pts.get(*idx)) {
                let d = point_seg_dist(p, a, b);
                if d > max_d {
                    max_d = d;
                    max_pos = pos;
                }
            }
        }
        if max_d > coarse_nm
            && let Some(&i_mid) = chain.get(max_pos)
            && let Some(slot) = keep.get_mut(i_mid)
        {
            *slot = true;
            stack.push((lo, max_pos));
            stack.push((max_pos, hi));
        }
    }
}

fn point_seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    hypot(p[0] - (a[0] + t * dx), p[1] - (a[1] + t * dy))
}
