// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Lines whose turns have a little room, as long as they lose nothing by it.

use super::pace::ROOM_KT;
use super::row::Drawn;
use super::{Begin, Leg, Pace, Pair, Path, Row, Segment};
use crate::earth::wrap_180;

/// A way that turns by this much more than another one goes round where that does not, degrees.
const ROUND_DEG: f64 = 90.0;
/// Two ways end along the same line where their courses differ by less than this, degrees. On an
/// arc the course changes a little with the place where the next turn begins.
const ALIKE_DEG: f64 = 5.0;

impl Row {
    /// What `draw` draws with radii for a little more speed than there is. Where that would give
    /// up something for the sake of the room, what it draws with those for the speed there is.
    pub(super) fn with_room(
        pair: Pair<'_>,
        begin: &Begin,
        pace: &Pace,
        draw: impl Fn([f64; 2]) -> Option<Drawn>,
    ) -> Option<Drawn> {
        let exact = draw(pace.radii_nm(0.0));
        let mut roomy = draw(pace.radii_nm(ROOM_KT));
        if let Some(Ok(roomy)) = &mut roomy {
            roomy.room_kt = ROOM_KT;
        }
        let is_whole = match (&roomy, &exact) {
            (Some(Ok(roomy)), Some(Ok(exact))) => {
                roomy.keeps(exact, pair.leg, begin) && roomy.leaves_room(pair, pace)
            }
            (Some(Ok(_)), _) => true,
            _ => false,
        };
        if is_whole { roomy } else { exact }
    }

    /// Whether it has all that `exact` has, which begins as it does: it comes to the end along the
    /// line of the leg, meets that of the next one, cuts the corner to it, turns nowhere more
    /// tightly and does not go round.
    fn keeps(&self, exact: &Self, leg: &Leg, begin: &Begin) -> bool {
        // Straight to a place there is no line to come along.
        let off_deg = wrap_180(self.next.course_deg - exact.next.course_deg).abs();
        let is_along = matches!(leg.path(), Path::Direct) || off_deg < ALIKE_DEG;
        let turned_deg = |row: &Self| {
            let turns = row.segments.iter().map(Segment::turned_deg);
            turns.map(f64::abs).sum::<f64>()
        };
        is_along
            && (exact.missed || !self.missed)
            && (exact.next.turning.is_none() || self.next.turning.is_some())
            && self.tightest_nm(begin) >= exact.tightest_nm(begin)
            && turned_deg(self) < turned_deg(exact) + ROUND_DEG
    }

    /// The least radius of its turns, nautical miles, but for the one that `begin` was planned
    /// with.
    fn tightest_nm(&self, begin: &Begin) -> f64 {
        let turns = self.segments.iter().chain(&self.next.turning);
        turns
            .filter(|turn| begin.turning.as_ref() != Some(turn))
            .filter_map(Segment::radius_nm)
            .fold(f64::INFINITY, |least, radius_nm| least.min(radius_nm.abs()))
    }

    /// Whether it leaves as much of the next leg as the turn at the end of that one can take. The
    /// way along that leg is drawn later, and behind a wider turn it could not cut a corner any
    /// more that it can cut now, or would begin past its end and go round to it.
    fn leaves_room(&self, pair: Pair<'_>, pace: &Pace) -> bool {
        let end = pair.next.and_then(Leg::place);
        let turned = self.next.turning.as_ref().map(Segment::end);
        // Without a place of its own the leg ends farther on behind a wider turn.
        let ended = pair.leg.place().is_none().then_some(self.next.at);
        turned
            .or(ended)
            .zip(end)
            .is_none_or(|(at, end)| at.distance_nm(end) >= pace.longest_lead_nm())
    }
}
