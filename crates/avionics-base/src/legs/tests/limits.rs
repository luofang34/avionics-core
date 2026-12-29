// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What has no more room, and what would go on for ever.

use crate::legs::ends::crossing_nm;
use crate::legs::pen::Pen;
use crate::legs::{Leg, MOST_PIECES, Segment, Side};
use crate::memory::Full;

use super::{Begin, PLACES, drawn, fix, pace};

/// A circle to the right that begins north of its centre.
fn circle(radius_nm: f64, sweep_deg: f64) -> Segment {
    Segment::Arc {
        centre: PLACES[0],
        radius_nm,
        turn: Side::Right,
        from_deg: 0.0,
        sweep_deg,
    }
}

#[test]
fn a_line_of_too_many_pieces_is_refused_and_not_cut() {
    let mut pen = Pen::new(PLACES[0], 90.0, pace(90.0).radii_nm(0.0));
    for _ in 0..MOST_PIECES {
        pen.ahead(1.0);
    }
    let pieces = pen.clone().pieces().expect("room for all");
    assert_eq!(pieces.len(), MOST_PIECES);
    pen.ahead(1.0);
    assert_eq!(pen.pieces(), Err(Full));

    let leg = Leg::track(fix("TO", PLACES[0].moved(90.0, 20.0)));
    let row = drawn(&leg, None, &Begin::from(PLACES[0], 90.0), &pace(90.0)).expect("a line");
    assert!(!row.segments.is_empty());
    assert_eq!(row.behind(&pieces), Err(Full));
}

#[test]
fn a_crossing_is_found_as_far_as_all_round() {
    let arc = circle(5.0, 359.5);
    let is_beyond = |at| PLACES[0].course_deg(at) > 358.0;
    let along_nm = crossing_nm(&arc, is_beyond).expect("crossed");
    let whole_nm = arc.length_nm();
    assert!(
        (along_nm / whole_nm - 358.0 / 359.5).abs() < 1e-4,
        "{along_nm} of {whole_nm}"
    );
    assert_eq!(crossing_nm(&arc, |_| false), None);
}

#[test]
fn an_arc_without_a_length_is_not_searched_for_ever() {
    assert_eq!(crossing_nm(&circle(f64::NAN, 90.0), |_| false), None);
    assert_eq!(crossing_nm(&circle(5.0, f64::NAN), |_| false), None);
}
