// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Redrawing and replanning the line of a leg as the aircraft moves.

use serde::{Deserialize, Serialize};

use crate::memory::Full;

use super::super::pace::ROOM_KT;
use super::{Flown, Leg, Moving, Pace, Pair, Path};

/// A turn that is drawn without room for more speed is planned again when the aircraft is faster by
/// this, knots.
const CLOSE_KT: f64 = 1.0;
/// The turn ahead is planned again when the bank it may be flown at is another one by this,
/// degrees.
const REPLAN_DEG: f64 = 1.0;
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

    /// Whether `pace` is another one than was planned for, with turns that have room for
    /// `room_kt` more.
    pub(super) fn is_past(&self, pace: &Pace, room_kt: f64) -> bool {
        let now = Self::for_pace(pace);
        let faster_kt = now.kt - self.kt;
        faster_kt > room_kt.max(CLOSE_KT)
            || faster_kt < -ROOM_KT
            || (now.limit_deg - self.limit_deg).abs() > REPLAN_DEG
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

    /// Plans the turn at the end of the leg for the present speed, while it lies ahead.
    pub(super) fn replan(&mut self, pair: Pair<'_>, moving: &Moving) -> Result<(), Full> {
        let row = self.located(moving.at).and_then(|located| {
            self.row
                .recut(self.piece, located.along_nm, pair, &moving.pace)
        });
        if let Some(row) = row {
            self.row = row?;
            self.planned = Some(Planned::for_pace(&moving.pace));
        }
        Ok(())
    }
}
