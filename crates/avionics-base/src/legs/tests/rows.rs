// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The lines of legs that end at a fix.

use crate::earth::{LatLon, wrap_180, wrap_360};
use crate::legs::pace::ROOM_KT;
use crate::legs::{Begin, Code, Given, Leg, Path, Segment, Side};

use super::{PLACES, Trial, WINDS, breaks, drawn, fix, fly, pace, rows};

/// No course changes by more than this from one piece to the next, degrees.
const KINK_DEG: f64 = 1.1;

#[test]
fn a_corner_is_cut_and_shared_by_both_legs() {
    for at in PLACES {
        for bend in [-100.0, -30.0, 30.0, 100.0] {
            let (b, c) = (at.moved(80.0, 10.0), at.moved(80.0, 10.0));
            let c = c.moved(at.course_deg(b) + bend, 12.0);
            let legs = [Leg::track(fix("B", b)), Leg::track(fix("C", c))];
            let begin = Begin::from(at, at.course_deg(b));
            let rows = rows(&legs, begin, &pace(120.0));
            for (begin, row) in &rows {
                let (gap, kink) = breaks(begin, &row.segments);
                assert!(gap < 1e-6 && kink < 0.1, "{gap} {kink}");
            }
            let (_, first) = &rows[0];
            let halves = wrap_180(first.next.course_deg - first.segments[0].course_at(0.0));
            assert!((halves - bend / 2.0).abs() < 0.5, "{halves} of {bend}");
            // It passes inside the fix, never over or outside it.
            let miss = first.next.at.distance_nm(b);
            assert!(miss > 0.01 && miss < 1.0, "{miss}");
            assert!(rows[1].1.next.at.distance_nm(c) < 1e-6);
        }
    }
}

#[test]
fn a_fix_to_fly_over_is_flown_over() {
    let a = PLACES[0];
    let (b, c) = (a.moved(90.0, 10.0), a.moved(90.0, 10.0).moved(180.0, 12.0));
    let mut first = Leg::track(fix("B", b));
    first.overfly = true;
    let legs = [first, Leg::track(fix("C", c))];
    let rows = rows(&legs, Begin::from(a, a.course_deg(b)), &pace(120.0));
    assert!(rows[0].1.next.at.distance_nm(b) < 1e-9);
    let (gap, kink) = breaks(&rows[1].0, &rows[1].1.segments);
    assert!(gap < 1e-6 && kink < KINK_DEG, "{gap} {kink}");
    // Behind it the line of the next leg is met again, not only its fix.
    let last = rows[1].1.segments.last().expect("a piece");
    assert!(c.about(last.start(), last.course_at(0.0)).across_nm.abs() < 1e-6);
    let off = last.start().about(b, b.course_deg(c)).across_nm;
    assert!(off.abs() < 0.02, "{off}");
}

#[test]
fn a_turn_too_sharp_or_too_long_is_not_cut() {
    let a = PLACES[0];
    let b = a.moved(90.0, 10.0);
    for (bend, long_nm) in [(140.0, 12.0), (90.0, 0.3)] {
        let c = b.moved(90.0 + bend, long_nm);
        let legs = [Leg::track(fix("B", b)), Leg::track(fix("C", c))];
        let rows = rows(&legs, Begin::from(a, a.course_deg(b)), &pace(120.0));
        assert!(rows[0].1.next.at.distance_nm(b) < 1e-9, "{bend}");
        assert!(rows[1].1.next.at.distance_nm(c) < 1e-6, "{bend}");
    }
}

#[test]
fn a_published_side_is_kept() {
    let a = PLACES[0];
    let b = a.moved(90.0, 10.0);
    let c = b.moved(180.0, 15.0);
    for side in [Side::Left, Side::Right] {
        for next in [Leg::direct(fix("C", c)), Leg::course(fix("C", c), 180.0)] {
            let legs = [
                Leg::track(fix("B", b)),
                Leg {
                    turn: Some(side),
                    ..next
                },
            ];
            let rows = rows(&legs, Begin::from(a, a.course_deg(b)), &pace(120.0));
            let first = rows[1].1.segments[0];
            let Segment::Arc { turn, .. } = first else {
                panic!("no turn: {first:?}");
            };
            assert_eq!(turn, side);
        }
    }
}

#[test]
fn a_line_is_met_from_every_direction() {
    let (mut gap, mut kink) = (0.0_f64, 0.0_f64);
    for at in PLACES {
        let to = at.moved(30.0, 25.0);
        let course_deg = to.course_deg(at) + 180.0;
        let leg = Leg::course(fix("TO", to), course_deg);
        for off_nm in [-8.0, -1.0, -0.2, 0.0, 0.2, 1.0, 8.0] {
            for heading in 0..24 {
                let from = at.moved(120.0, off_nm);
                let begin = Begin::from(from, f64::from(heading) * 15.0);
                let row = drawn(&leg, None, &begin, &pace(140.0)).expect("a line");
                let (g, k) = breaks(&begin, &row.segments);
                (gap, kink) = (gap.max(g), kink.max(k));
                assert!(row.next.at.distance_nm(to) < 1e-6);
                // Met on its line, well before the fix.
                let last = row.segments.last().expect("a piece");
                assert!(matches!(last, Segment::Line { .. }));
                let off = last.start().about(to, course_deg);
                assert!(off.across_nm.abs() < 0.06, "{off_nm} {heading}: {off:?}");
                assert!(off.along_nm < -5.0, "{off_nm} {heading}: {off:?}");
            }
        }
    }
    assert!(gap < 1e-6, "{gap}");
    assert!(kink < KINK_DEG, "{kink}");
}

#[test]
fn a_fix_is_reached_directly_from_every_side() {
    for at in PLACES {
        let leg = Leg::direct(fix("TO", at));
        for bearing in 0..12 {
            for heading in 0..12 {
                for far_nm in [0.3, 1.5, 30.0] {
                    let from = at.moved(f64::from(bearing) * 30.0, far_nm);
                    let begin = Begin::from(from, f64::from(heading) * 30.0);
                    let row = drawn(&leg, None, &begin, &pace(140.0)).expect("a line");
                    let (gap, kink) = breaks(&begin, &row.segments);
                    assert!(gap < 1e-6 && kink < KINK_DEG, "{gap} {kink}");
                    assert!(row.next.at.distance_nm(at) < 1e-6);
                    let round = 2.0 * core::f64::consts::PI * pace(140.0).radius_nm();
                    assert!(row.length_nm() < far_nm + 1.6 * round);
                }
            }
        }
    }
}

#[test]
fn a_leg_that_begins_at_its_fix_has_no_length() {
    let at = LatLon::new(39.0, -76.0);
    let given = crate::legs::Given {
        fix: Some(fix("AT", at)),
        ..Default::default()
    };
    let start = Leg::coded(crate::legs::Code::If, &given).expect("a leg");
    let rows = rows(
        &[start, Leg::track(fix("ON", at.moved(10.0, 5.0)))],
        Begin::from(at, 10.0),
        &pace(120.0),
    );
    assert!(rows[0].1.segments.is_empty());
    assert_eq!(rows[1].1.segments.len(), 1);
}

#[test]
fn nothing_is_flown_to_a_fix_that_is_reached() {
    // A hold ends at a fix the next leg ends at as well, on a course a little different.
    let at = PLACES[0];
    for off_deg in [0.3, 1.0035, 4.0, 90.0, 180.0] {
        for leg in [
            Leg::course(fix("AT", at), 60.0),
            Leg::direct(fix("AT", at)),
            Leg::track(fix("AT", at)),
        ] {
            let mut begin = Begin::from(at.moved(200.0, 1e-9), 60.0 - off_deg);
            begin.fix = Some(at);
            let row = drawn(&leg, None, &begin, &pace(140.0)).expect("a line");
            assert!(row.length_nm() < 1e-6, "{off_deg}: {row:?}");
            assert!(row.next.at.distance_nm(at) < 1e-6);
        }
    }
}

#[test]
fn a_line_close_beside_is_met_without_a_turn_away() {
    let at = PLACES[0];
    for off_nm in [0.1, 0.3, 0.6, 1.2] {
        for (side_deg, turn) in [(-90.0, None), (90.0, None), (-90.0, Some(Side::Right))] {
            let mut leg = Leg::course(fix("TO", at.moved(60.0, 12.0)), 60.0);
            leg.turn = turn;
            let begin = Begin::from(at.moved(60.0 + side_deg, off_nm), 60.0);
            let row = drawn(&leg, None, &begin, &pace(90.0)).expect("a line");
            let turned: f64 = row
                .segments
                .iter()
                .map(|segment| segment.turned_deg().abs())
                .sum();
            // Towards it and back, neither by more than the angle a line is met at.
            assert!(turned < 91.0, "{off_nm} {side_deg}: {turned}");
            assert!(
                row.length_nm() < 12.6,
                "{off_nm} {side_deg}: {}",
                row.length_nm()
            );
        }
    }
}

#[test]
fn a_published_side_does_not_lead_round_in_a_circle() {
    let at = PLACES[0];
    for (side, sign) in [(Side::Left, 1.0), (Side::Right, -1.0)] {
        // Ten degrees to the other side, straight to a fix, on a heading and to a line.
        let ahead = at.moved(wrap_360(sign * 10.0), 8.0);
        let mut direct = Leg::direct(fix("TO", ahead));
        let mut course = Leg::course(fix("TO", ahead), wrap_360(sign * 10.0));
        (direct.turn, course.turn) = (Some(side), Some(side));
        let given = Given {
            course_deg: Some(wrap_360(sign * 10.0)),
            turn: Some(side),
            ..Given::default()
        };
        let heading = Leg::coded(Code::Vm, &given).expect("a leg");
        for leg in [direct, course, heading] {
            let row = drawn(&leg, None, &Begin::from(at, 0.0), &pace(90.0)).expect("a line");
            let turned: f64 = row
                .segments
                .iter()
                .map(|piece| piece.turned_deg().abs())
                .sum();
            assert!((9.0..60.0).contains(&turned), "{leg:?}: {turned}");
        }
    }
}

#[test]
fn a_line_come_to_from_its_side_is_met_by_the_published_turn() {
    // From the north-east and nearly along it: straight on, then right onto the line.
    let at = PLACES[0];
    let to = at.moved(280.0, 16.0);
    for off_deg in [8.0, 28.0, 44.0] {
        let mut leg = Leg::course(fix("TO", to), 280.0);
        leg.turn = Some(Side::Right);
        let begin = Begin::from(at.moved(10.0, 0.5), 280.0 - off_deg);
        let row = drawn(&leg, None, &begin, &pace(90.0)).expect("a line");
        let turned: f64 = row
            .segments
            .iter()
            .map(|piece| piece.turned_deg().abs())
            .sum();
        assert!(turned < off_deg + 1.0, "{off_deg}: {turned}");
    }
}

#[test]
fn a_line_is_met_before_its_fix_whatever_side_is_published() {
    // A right turn alone would meet it far behind the fix.
    let at = PLACES[0];
    let mut leg = Leg::course(fix("TO", at.moved(280.0, 8.0)), 280.0);
    leg.turn = Some(Side::Right);
    let begin = Begin::from(at.moved(10.0, 1.2), 276.0);
    let row = drawn(&leg, None, &begin, &pace(90.0)).expect("a line");
    let last = row.segments.last().expect("a piece");
    assert!(last.length_nm() > 5.0, "{row:?}");
    assert!(wrap_180(last.end_course_deg() - 280.0).abs() < 0.2);
}

#[test]
fn a_fix_too_close_for_the_planned_bank_is_reached_by_a_steeper_turn() {
    let at = PLACES[0];
    let pace = pace(140.0);
    for off_deg in [48.0, 60.0, 80.0] {
        for sign in [-1.0, 1.0] {
            let to = at.moved(wrap_360(sign * off_deg), 1.45);
            for leg in [
                Leg::direct(fix("TO", to)),
                Leg::course(fix("TO", to), wrap_360(sign * off_deg)),
            ] {
                let mut begin = Begin::from(at, 0.0);
                begin.fix = Some(at);
                let row = drawn(&leg, None, &begin, &pace).expect("a line");
                let (gap, kink) = breaks(&begin, &row.segments);
                assert!(gap < 1e-6 && kink < KINK_DEG, "{gap} {kink}");
                assert!(row.next.at.distance_nm(to) < 1e-6);
                let turned: f64 = row
                    .segments
                    .iter()
                    .map(|piece| piece.turned_deg().abs())
                    .sum();
                assert!(turned < 180.0, "{off_deg}: {turned}");
                let Some(Segment::Arc { radius_nm, .. }) = row.segments.first() else {
                    panic!("no turn: {row:?}");
                };
                let [_, roomy_nm] = pace.radii_nm(ROOM_KT);
                // Straight to the place it has room where the place leaves some.
                let is_wide = 2.0 * roomy_nm * libm::sin(off_deg.to_radians()) < 1.45;
                let direct_nm = if is_wide { roomy_nm } else { pace.tight_nm() };
                let is = |nm: f64| (radius_nm - nm).abs() < 1e-9;
                match leg.path() {
                    Path::Direct => assert!(is(direct_nm), "{off_deg}: {radius_nm}"),
                    _ => assert!(
                        is(roomy_nm) || is(pace.tight_nm()),
                        "{off_deg}: {radius_nm}"
                    ),
                }
            }
        }
    }
}

/// Legs to a fix `nm` away and `off_deg` to one side of the course, which neither the
/// planned turn nor the steeper one towards it can reach.
fn too_close(at: LatLon, off_deg: f64, nm: f64, side: Option<Side>) -> (LatLon, [Leg; 3]) {
    let to = at.moved(wrap_360(off_deg), nm);
    let mut legs = [
        Leg::direct(fix("TO", to)),
        Leg::track(fix("TO", to)),
        Leg::course(fix("TO", to), wrap_360(off_deg)),
    ];
    for leg in &mut legs {
        leg.turn = side;
    }
    (to, legs)
}

#[test]
fn a_fix_too_close_for_any_turn_is_reached_the_other_way_round() {
    let at = PLACES[0];
    let pace = pace(140.0);
    for (off_deg, nm) in [(80.0, 1.3), (-80.0, 1.3), (48.0, 0.8), (-110.0, 1.0)] {
        let (to, legs) = too_close(at, off_deg, nm, None);
        for leg in legs {
            let mut begin = Begin::from(at, 0.0);
            begin.fix = Some(at);
            let row = drawn(&leg, None, &begin, &pace).expect("a line");
            let (gap, kink) = breaks(&begin, &row.segments);
            assert!(gap < 1e-6 && kink < 0.1, "{gap} {kink}");
            // Away from it by one turn as wide as any, and straight over it.
            assert_eq!(row.segments.len(), 2, "{row:?}");
            let turned = row.segments[0].turned_deg() * -off_deg.signum();
            assert!((270.0..345.0).contains(&turned), "{off_deg}: {turned}");
            let Segment::Arc { radius_nm, .. } = row.segments[0] else {
                panic!("no turn: {row:?}");
            };
            assert!((radius_nm - pace.planned_nm()).abs() < 1e-9);
            assert!(!row.open && row.next.at.distance_nm(to) < 1e-6);
        }
    }
}

#[test]
fn a_fix_too_close_for_its_published_turn_is_left_behind_before_it() {
    // The side is kept, so there is no other way round.
    let at = PLACES[0];
    let pace = pace(140.0);
    for (off_deg, side) in [(80.0, Side::Right), (-80.0, Side::Left)] {
        let (to, legs) = too_close(at, off_deg, 1.3, Some(side));
        for leg in legs {
            let begin = Begin::from(at, 0.0);
            let row = drawn(&leg, None, &begin, &pace).expect("a line");
            let (gap, kink) = breaks(&begin, &row.segments);
            assert!(gap < 1e-6 && kink < 0.1, "{gap} {kink}");
            // On past it, and then back over it by that one turn.
            let [Segment::Line { .. }, back @ Segment::Arc { .. }, ..] = &row.segments[..] else {
                panic!("not a line and a turn: {row:?}");
            };
            assert_eq!(row.segments.len(), 3, "{row:?}");
            let turned = back.turned_deg() * side.sign();
            assert!((180.0..270.0).contains(&turned), "{off_deg}: {turned}");
            assert!(!row.open && row.next.at.distance_nm(to) < 1e-6);
        }
    }
}

#[test]
fn a_fix_too_close_for_any_turn_is_flown_over_in_wind() {
    let at = PLACES[0];
    for wind in WINDS {
        let (to, [direct, ..]) = too_close(at, 80.0, 1.3, None);
        let flight = fly(&[direct], Trial::new(at, 0.0, 140.0, wind), to);
        assert!(flight.closest_nm < 0.05, "{wind:?}: {}", flight.closest_nm);
        assert!(flight.off_nm < 0.12, "{wind:?}: {}", flight.off_nm);
    }
}

#[test]
fn a_corner_with_little_room_is_cut_more_steeply() {
    // A right angle with room for the steeper turn alone, before the fix or behind it.
    let at = PLACES[0];
    let pace = pace(140.0);
    assert!(pace.tight_nm() < 0.8 && pace.radius_nm() > 1.0);
    for (before_nm, behind_nm) in [(0.8, 6.0), (6.0, 0.8)] {
        let corner = at.moved(0.0, before_nm);
        let legs = [
            Leg::track(fix("CORNER", corner)),
            Leg::track(fix("END", corner.moved(90.0, behind_nm))),
        ];
        let mut begin = Begin::from(at, 0.0);
        begin.fix = Some(at);
        let rows = rows(&legs, begin, &pace);
        let turning = rows[0].1.next.turning.expect("the corner is cut");
        let Segment::Arc { radius_nm, .. } = turning else {
            panic!("not an arc: {turning:?}");
        };
        // Before the fix there is some room to spare. Behind it the turn at the end of the leg
        // needs what there is.
        let wanted_nm = if before_nm < behind_nm {
            pace.radii_nm(ROOM_KT)[1]
        } else {
            pace.tight_nm()
        };
        assert!((radius_nm - wanted_nm).abs() < 1e-9);
    }
}

#[test]
fn a_line_with_little_room_is_met_by_steeper_turns() {
    // On the final course a little beside the line, with a mile left of it.
    let at = PLACES[0];
    let pace = pace(140.0);
    for (across_nm, before_nm) in [(0.35, 1.0), (-0.35, 1.0)] {
        let from = at.moved(180.0, before_nm).moved(90.0, across_nm);
        let leg = Leg::course(fix("TO", at), 0.0);
        let row = drawn(&leg, None, &Begin::from(from, 0.0), &pace).expect("a line");
        let last = row.segments.last().expect("a piece");
        assert!(wrap_180(last.end_course_deg()).abs() < 0.1, "{row:?}");
        assert!(last.start().about(at, 0.0).across_nm.abs() < 1e-3);
    }
}
