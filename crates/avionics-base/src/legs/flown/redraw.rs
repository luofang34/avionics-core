// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Redrawing and replanning the line of a leg as the aircraft moves.

use serde::{Deserialize, Serialize};

use crate::memory::Full;

use super::super::pace::{ROOM_KT, turn_bank_deg};
use super::{Flown, Leg, Moving, Pace, Pair, Path, Row};

/// A turn that is drawn without room for more speed is planned again when the aircraft is faster by
/// this, knots.
const CLOSE_KT: f64 = 1.0;
/// The turn ahead is planned again when the bank it may be flown at is another one by this,
/// degrees.
const REPLAN_DEG: f64 = 1.0;
/// From so many seconds before it on the turn ahead is not planned again for a slower aircraft.
///
/// Whoever flies the line rolls in shortly before the turn, and displays count the last ten seconds
/// to it. Both would go back if a gust moved it away then, and the count would leave out seconds if
/// it came nearer. A slower aircraft flies the turn as it is drawn with less bank. A faster one
/// would need more, so for that it is planned again up to the turn, unless the new one takes more
/// bank still.
///
/// It is more than the ten seconds that are told. Those are counted with the speed over the ground,
/// and these with the airspeed and the wind that is known, so in a gust a turn may be told that is
/// still more than ten seconds away here. How much more it has to be depends on the gusts, and
/// hardly on how often the turn is planned or how fast the aircraft rolls.
const KEPT_S: f64 = 11.0;
/// A turn that is so close is kept for a faster aircraft that has no room for another one, until it
/// takes this much more bank than it is planned with, degrees.
const KEPT_OVER_DEG: f64 = 1.5;
/// A heading leg is drawn again when the aircraft is this far off its line, nautical miles.
const REDRAW_NM: f64 = 0.02;

/// What the turns of a line were planned for.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Planned {
    /// The greatest speed over the ground on any track, knots.
    kt: f64,
    /// The bank it may be flown at, degrees.
    limit_deg: f64,
}

impl Planned {
    pub(super) fn for_pace(pace: &Pace) -> Self {
        Self {
            kt: pace.airspeed_kt + pace.wind.kt,
            limit_deg: pace.limit_deg,
        }
    }

    /// Whether `pace` is faster than was planned for, with turns that have room for `room_kt` more.
    fn is_too_slow_for(&self, pace: &Pace, room_kt: f64) -> bool {
        Self::for_pace(pace).kt - self.kt > room_kt.max(CLOSE_KT)
    }

    /// Whether `pace` is slower than was planned for.
    fn is_too_fast_for(&self, pace: &Pace) -> bool {
        self.kt - Self::for_pace(pace).kt > ROOM_KT
    }

    /// Whether the bank it may be flown at is another one than was planned for.
    fn is_past_limit(&self, pace: &Pace) -> bool {
        (pace.limit_deg - self.limit_deg).abs() > REPLAN_DEG
    }
}

impl Flown {
    /// Keeps an open leg drawn ahead of the aircraft, and draws a leg that follows no line
    /// again from where the wind has brought it.
    pub(super) fn redraw(&mut self, pair: Pair<'_>, moving: &Moving) -> Result<(), Full> {
        let leg = pair.leg;
        let Some(located) = self.located(moving.at) else {
            return Ok(());
        };
        if self.is_on_last_piece() {
            self.row.stretch(leg.end(), located.along_nm);
        }
        let held_nm = self.held_nm(leg, moving);
        // The turn is over before or behind where it was drawn to end.
        let is_due = self.row.missed && held_nm.is_some() != self.is_on_last_piece();
        let is_free = self.row.missed || matches!(leg.path(), Path::Heading { .. });
        if !is_free || (located.across_nm.abs() < REDRAW_NM && !is_due) {
            return Ok(());
        }
        let Some(mut drawn) = Self::from_here(pair, moving)? else {
            return Ok(());
        };
        let is_met = !drawn.row.open && !drawn.row.missed;
        // Beside the turn at its end there is no room to plan that turn again.
        if is_met && drawn.row.next.turning.is_none() && self.row.next.turning.is_some() {
            return Ok(());
        }
        // How long the course has been held does not begin anew where the line is only drawn
        // where the wind has brought the aircraft.
        if let Some(held_nm) = held_nm.filter(|_| drawn.row.missed) {
            drawn.row.lead_on(moving.here(), held_nm)?;
        }
        *self = drawn;
        Ok(())
    }

    /// Nautical miles still to be flown along the course or heading of a leg that misses the
    /// next one, while the aircraft holds it.
    fn held_nm(&self, leg: &Leg, moving: &Moving) -> Option<f64> {
        let last = self.row.segments.last().filter(|_| self.row.missed)?;
        if !moving.holds(leg, last.end_course_deg()) {
            return None;
        }
        Some(if self.is_on_last_piece() {
            self.to_go_nm(moving.at)
        } else {
            last.length_nm()
        })
    }

    const fn is_on_last_piece(&self) -> bool {
        self.piece.wrapping_add(1) == self.row.segments.len()
    }

    /// Whether the turn at the end of the leg is to be planned again: another leg follows, or the
    /// bank it may be flown at or the speed has changed. One that is close is not planned again for
    /// a slower aircraft.
    pub(super) fn is_planned_for_another(&self, moving: &Moving) -> bool {
        self.planned.is_none_or(|planned| {
            planned.is_past_limit(&moving.pace)
                || planned.is_too_slow_for(&moving.pace, self.row.room_kt)
                || (planned.is_too_fast_for(&moving.pace)
                    && !self.is_close_to_turn(&self.row, moving))
        })
    }

    /// Whether the piece that is flown ends within [`KEPT_S`] where the leg is drawn as in `row`.
    fn is_close_to_turn(&self, row: &Row, moving: &Moving) -> bool {
        let piece = row.segments.get(self.piece);
        let located = piece.zip(self.located(moving.at));
        let ground_kt = moving.pace.ground_kt(moving.track_deg);
        located.is_some_and(|(piece, located)| {
            (piece.length_nm() - located.along_nm) * 3_600.0 < ground_kt * KEPT_S
        })
    }

    /// Plans the turn at the end of the leg for the present speed, while it lies ahead.
    pub(super) fn replan(&mut self, pair: Pair<'_>, moving: &Moving) -> Result<(), Full> {
        let row = self.located(moving.at).and_then(|located| {
            self.row
                .recut(self.piece, located.along_nm, pair, &moving.pace)
        });
        let Some(row) = row.transpose()? else {
            return Ok(());
        };
        if self.is_kept_for_a_slower(&row, moving) || self.is_kept_for_a_faster(&row, moving) {
            return Ok(());
        }
        self.row = row;
        self.planned = Some(Planned::for_pace(&moving.pace));
        Ok(())
    }

    /// Whether the turn stays as it is drawn though the aircraft is slower, because the one in `row`
    /// would be close at once.
    ///
    /// A slower aircraft may have room for the usual turn in the place of the steep one. That begins
    /// seconds earlier, and would come as a surprise. Where no turn is drawn, because the aircraft
    /// was too fast for any, a late one is better than to fly past the corner.
    fn is_kept_for_a_slower(&self, row: &Row, moving: &Moving) -> bool {
        let is_slower = |planned: Planned| {
            planned.is_too_fast_for(&moving.pace) && !planned.is_past_limit(&moving.pace)
        };
        self.row.next.turning.is_some()
            && self.planned.is_some_and(is_slower)
            && self.is_close_to_turn(row, moving)
    }

    /// Whether the turn stays as it is drawn though the aircraft is faster: it is close, and takes
    /// no more bank than the one in `row` would.
    ///
    /// At a short leg there is room for the usual turn up to some speed, and above it only for the
    /// steep one. A turn at the same corner begins later only where it is tighter, so one that
    /// would move away always takes more bank than the one that stays, which needs no other limit.
    /// Where there is no room for the steep one either, the drawn one may take [`KEPT_OVER_DEG`]
    /// more than it is planned with.
    fn is_kept_for_a_faster(&self, row: &Row, moving: &Moving) -> bool {
        let radius_nm = |row: &Row| row.next.turning.as_ref()?.radius_nm().map(f64::abs);
        let Some((planned, drawn_nm)) = self.planned.zip(radius_nm(&self.row)) else {
            return false;
        };
        let is_gentle = radius_nm(row).map_or_else(
            || {
                let bank_deg = |kt| turn_bank_deg(kt, drawn_nm);
                let now = Planned::for_pace(&moving.pace);
                bank_deg(now.kt) - bank_deg(planned.kt + self.row.room_kt) <= KEPT_OVER_DEG
            },
            |other_nm| drawn_nm >= other_nm,
        );
        is_gentle
            && !planned.is_past_limit(&moving.pace)
            && self.is_close_to_turn(&self.row, moving)
    }
}
