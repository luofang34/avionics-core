// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Follows an aircraft along a leg of a plan.

use serde::{Deserialize, Serialize};

use crate::earth::{LatLon, wrap_180};
use crate::memory::Full;

use super::goal::Goal;
use super::hold::{row as round_again, turned_back};
use super::{Begin, End, Entry, Leg, Located, Pace, Path, Row, Segment, Side};

/// The turn ahead is planned again when the speed it was planned for is off by this, knots.
const REPLAN_KT: f64 = 5.0;
/// And when the bank it may be flown at is another one by this, degrees.
const REPLAN_DEG: f64 = 1.0;
/// A course or heading is held while the aircraft is no farther off it than this, degrees.
const HOLDS_DEG: f64 = 3.0;
/// A heading leg is drawn again when the aircraft is this far off its line, nautical miles.
const REDRAW_NM: f64 = 0.02;

/// A leg, and the one that is flown after it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair<'a> {
    /// The leg.
    pub leg: &'a Leg,
    /// The one after it. Without one no turn is begun before the end of the leg.
    pub next: Option<&'a Leg>,
}

/// Where an aircraft is and how it moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moving {
    /// Where it is.
    pub at: LatLon,
    /// Its true track over the ground, degrees.
    pub track_deg: f64,
    /// Its true heading, degrees.
    pub heading_deg: Option<f64>,
    /// Its altitude above mean sea level, feet. Without one a leg that ends at an altitude
    /// goes on until the crew ends it.
    pub altitude_ft: Option<f64>,
    /// How fast it flies, and how its turns are planned.
    pub pace: Pace,
    /// Farther than this from the end of a piece it has not flown over it, only drawn level
    /// with it, nautical miles.
    pub near_nm: f64,
}

impl Moving {
    /// How a leg is come to that begins where the aircraft is.
    #[must_use]
    pub const fn here(&self) -> Begin {
        let mut begin = Begin::from(self.at, self.track_deg);
        begin.altitude_ft = self.altitude_ft;
        begin
    }

    /// Whether the aircraft holds the course or heading of `leg`, which leads along
    /// `line_deg` over the ground.
    fn holds(&self, leg: &Leg, line_deg: f64) -> bool {
        let off_deg = match (leg.path(), self.heading_deg) {
            (Path::Heading { deg }, Some(heading_deg)) => heading_deg - deg,
            _ => self.track_deg - line_deg,
        };
        wrap_180(off_deg).abs() < HOLDS_DEG
    }
}

/// What an aircraft is to follow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Steer {
    /// A line over the ground, about which it is located so.
    Along(Located),
    /// A heading.
    Heading {
        /// True, degrees.
        deg: f64,
        /// The side to turn to, while the turn onto it is flown.
        turn: Option<Side>,
    },
}

/// What the crew has said of the hold that is flown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Wish {
    /// Nothing: it ends as it is published.
    Published,
    /// To leave it.
    Leave,
    /// To go on round it.
    Stay,
}

/// What the turns of a line were planned for.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Planned {
    /// The greatest speed over the ground on any track, knots.
    kt: f64,
    /// The bank it may be flown at, degrees.
    limit_deg: f64,
}

/// The place of an aircraft on a leg: the line of the leg, and the piece of it that is
/// flown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flown {
    row: Row,
    piece: usize,
    /// It begins with what is left of the turn onto the leg.
    turned_onto: bool,
    /// What its turns were planned for. None where the leg behind it has become another one.
    planned: Option<Planned>,
    /// Whether a hold has begun: its fix has been crossed.
    holding: bool,
    /// Whether the leg was taken up past its end and waits until the aircraft moves ahead of it.
    #[serde(default)]
    started_past: bool,
    wish: Wish,
}

impl Flown {
    /// Takes up a leg by `begin`. None where it cannot be flown, and [`Full`] where its line has
    /// too many pieces.
    pub fn take_up(pair: Pair<'_>, begin: &Begin, pace: &Pace) -> Result<Option<Self>, Full> {
        let row = Row::of(pair.leg, pair.next, begin, pace)?;
        Ok(row.map(|row| Self {
            row,
            piece: 0,
            turned_onto: begin.turning.is_some(),
            planned: Some(Planned::for_pace(pace)),
            holding: false,
            started_past: false,
            wish: Wish::Published,
        }))
    }

    /// Records that this leg was taken up with the aircraft at `at`: if its end already lies
    /// behind, it stays active until the aircraft moves ahead of the end and crosses past it.
    pub fn entered_at(&mut self, at: LatLon) {
        if !self.row.open
            && self.row.round.is_none()
            && !self.row.segments.is_empty()
            && self.to_go_nm(at) <= 0.0
        {
            self.started_past = true;
        }
    }

    /// Takes up a leg from where the aircraft is.
    pub fn from_here(pair: Pair<'_>, moving: &Moving) -> Result<Option<Self>, Full> {
        Self::take_up(pair, &moving.here(), &moving.pace)
    }

    /// The line of the leg.
    #[must_use]
    pub const fn row(&self) -> &Row {
        &self.row
    }

    /// The piece of it that is flown. None on a leg without a length.
    #[must_use]
    pub fn piece(&self) -> Option<&Segment> {
        self.row.segments.get(self.piece)
    }

    /// Whether the aircraft holds: it has crossed the fix of a hold and goes round.
    #[must_use]
    pub const fn is_holding(&self) -> bool {
        self.holding
    }

    /// Whether the line begins with what is left of the turn onto the leg.
    #[must_use]
    pub const fn is_turned_onto(&self) -> bool {
        self.turned_onto
    }

    /// Whether the crew leaves the hold that is flown.
    #[must_use]
    pub const fn is_leaving(&self) -> bool {
        matches!(self.wish, Wish::Leave)
    }

    /// Whether an aircraft that holds has left the way outbound and comes back to the fix.
    #[must_use]
    pub fn is_turning_back(&self) -> bool {
        let is_straight = matches!(self.piece(), Some(Segment::Line { .. }));
        let round = self.row.round.filter(|_| self.holding);
        round.is_some_and(|round| {
            self.piece > round.outbound || (self.piece == round.outbound && !is_straight)
        })
    }

    /// The crew leaves the hold `leg`: the turn inbound begins at once, and the next leg at
    /// the fix. Says no where no hold is flown. Where the turn has no room the line stays as it
    /// was, and the hold is left at the end of the round.
    pub fn leave_hold(&mut self, leg: &Leg, moving: &Moving) -> Result<bool, Full> {
        if self.row.round.is_none() {
            return Ok(false);
        }
        self.wish = Wish::Leave;
        let along_nm = self.located(moving.at).map_or(0.0, |at| at.along_nm);
        let place = (self.piece, along_nm);
        if let Some(row) = turned_back(leg, &self.row, place, &moving.pace) {
            self.row = row?;
        }
        Ok(true)
    }

    /// Whether nothing but the crew ends `leg`, which is flown.
    #[must_use]
    pub fn waits_for_crew(&self, leg: &Leg) -> bool {
        let is_met = !self.row.open || matches!(leg.end(), End::Altitude(_));
        *leg.end() == End::Crew || !is_met
    }

    /// The crew stays in the hold beyond its published end, or not any longer. Says no where
    /// no hold is flown.
    pub fn keep_holding(&mut self, stays: bool) -> bool {
        self.wish = match self.wish {
            Wish::Leave => Wish::Leave,
            _ if stays => Wish::Stay,
            _ => Wish::Published,
        };
        self.row.round.is_some()
    }

    /// Goes on to the piece the aircraft has come to. How the next leg is come to, once this
    /// one is over; it is told again until that leg is taken up. Where a line drawn anew would
    /// have too many pieces, the one there is stays.
    pub fn step(&mut self, pair: Pair<'_>, moving: &Moving) -> Result<Option<Begin>, Full> {
        if let Some(begin) = self.passed(pair, moving)? {
            return Ok(Some(begin));
        }
        self.redraw(pair, moving)?;
        // A hold keeps its size from one crossing of its fix to the next.
        let is_past = self
            .planned
            .is_none_or(|planned| planned.is_past(&moving.pace));
        if self.row.round.is_none() && is_past {
            self.replan(pair, moving)?;
        }
        Ok(None)
    }

    /// Another leg follows from now on: the turn at the end is planned again, unless it has
    /// begun.
    pub const fn plan_again(&mut self) {
        self.planned = None;
    }

    /// What the aircraft is to follow. None on a leg without a length.
    #[must_use]
    pub fn steer(&self, leg: &Leg, at: LatLon) -> Option<Steer> {
        if let Path::Heading { deg } = *leg.path() {
            let turn = match self.piece() {
                Some(Segment::Arc { turn, .. }) => Some(*turn),
                _ => None,
            };
            return Some(Steer::Heading { deg, turn });
        }
        self.located(at).map(Steer::Along)
    }

    /// Where the aircraft is about the line, which goes straight on beyond the end of a
    /// piece. None on a leg without a length.
    #[must_use]
    pub fn located(&self, at: LatLon) -> Option<Located> {
        let piece = self.piece()?;
        let located = piece.locate(at);
        let length_nm = piece.length_nm();
        if located.along_nm <= length_nm {
            return Some(located);
        }
        let beyond = Segment::Line {
            from: piece.end(),
            course_deg: piece.end_course_deg(),
            length_nm: 0.0,
        }
        .locate(at);
        Some(Located {
            along_nm: length_nm + beyond.along_nm.max(0.0),
            ..beyond
        })
    }

    /// The true course to steer where the aircraft is, degrees: in the turn from one leg to
    /// the next that of the leg it leads onto. None on a leg without a length.
    #[must_use]
    pub fn shown_deg(&self, at: LatLon) -> Option<f64> {
        let piece = self.piece()?;
        let is_first = self.piece == 0;
        let is_last = self.piece.wrapping_add(1) == self.row.segments.len();
        let onto = match self.row.next.turning {
            _ if is_first && self.turned_onto => Some(*piece),
            Some(rest) if is_last && matches!(piece, Segment::Arc { .. }) => Some(rest),
            _ => None,
        };
        onto.map_or_else(
            || Some(self.located(at)?.course_deg),
            |turn| Some(turn.end_course_deg()),
        )
    }

    /// The bend of the line `ahead_nm` farther along it than the aircraft is: its radius,
    /// positive to the right. None where it is straight there.
    #[must_use]
    pub fn radius_ahead_nm(&self, at: LatLon, ahead_nm: f64) -> Option<f64> {
        let mut along_nm = self.located(at)?.along_nm + ahead_nm;
        let left = self.row.segments.iter().skip(self.piece);
        let there = left.chain(&self.row.next.turning).find(|piece| {
            let is_there = along_nm < piece.length_nm();
            along_nm -= piece.length_nm();
            is_there
        })?;
        there.radius_nm()
    }

    /// Nautical miles along the line to where it is drawn to.
    #[must_use]
    pub fn to_go_nm(&self, at: LatLon) -> f64 {
        let ahead = self.row.segments.iter().skip(self.piece);
        let flown = self.located(at).map_or(0.0, |located| located.along_nm);
        ahead.map(Segment::length_nm).sum::<f64>() - flown
    }

    /// Goes on along the pieces of the leg. How the next leg is come to, once this one is
    /// over.
    fn passed(&mut self, pair: Pair<'_>, moving: &Moving) -> Result<Option<Begin>, Full> {
        let leg = pair.leg;
        if self.started_past {
            if self.to_go_nm(moving.at) > 0.0 {
                self.started_past = false;
            } else {
                return Ok(None);
            }
        }
        // An end that is no place can come anywhere on the leg.
        if is_ended(leg, moving) || self.has_crossed(pair, moving.at) {
            return Ok(Some(moving.here()));
        }
        // Each time round goes on to the next piece, and behind the last one it is over.
        for _ in 0..=self.row.segments.len() {
            if let Some(begin) = self.crossing(leg, moving) {
                return Ok(Some(begin));
            }
            if !self.is_past_piece(moving) {
                return Ok(None);
            }
            let next = self.piece.wrapping_add(1);
            if next < self.row.segments.len() {
                self.piece = next;
            } else if self.holding && !self.is_over(leg, moving) {
                self.go_round(leg, moving)?;
                return Ok(None);
            } else {
                return Ok((!self.row.open).then_some(self.row.next));
            }
        }
        Ok(None)
    }

    /// Crosses the fix of a hold for the first time. How the next leg is come to, if that
    /// ends the hold.
    fn crossing(&mut self, leg: &Leg, moving: &Moving) -> Option<Begin> {
        let round = self.row.round.filter(|_| !self.holding)?;
        if self.piece < round.from {
            return None;
        }
        // A hold that ends at its fix is flown once first, unless the crew skips it.
        let is_due = self.wish == Wish::Published && *leg.end() == End::Fix;
        if !is_due && self.is_over(leg, moving) {
            let first = self.row.segments.get(round.from)?;
            let mut begin = Begin::from(first.start(), first.course_at(0.0));
            begin.fix = Some(begin.at);
            begin.altitude_ft = moving.altitude_ft;
            return Some(begin);
        }
        self.holding = true;
        None
    }

    /// Whether a hold is over as its fix is crossed.
    fn is_over(&self, leg: &Leg, moving: &Moving) -> bool {
        match (self.wish, leg.end()) {
            (Wish::Leave, _) | (Wish::Published, End::Fix) => true,
            (Wish::Published, End::Altitude(end_ft)) => {
                moving.altitude_ft.is_some_and(|ft| ft >= *end_ft)
            }
            _ => false,
        }
    }

    /// Goes round once more, on a pattern for the present speed.
    fn go_round(&mut self, leg: &Leg, moving: &Moving) -> Result<(), Full> {
        let mut begin = self.row.next;
        begin.altitude_ft = moving.altitude_ft;
        if let Some(row) = round_again(leg, &begin, &moving.pace, Some(Entry::Direct)) {
            self.row = row?;
            self.piece = 0;
            self.wish = Wish::Published;
        }
        Ok(())
    }

    fn is_past_piece(&self, moving: &Moving) -> bool {
        self.piece().is_none_or(|piece| {
            let is_level = piece.locate(moving.at).along_nm >= piece.length_nm();
            is_level && piece.end().distance_nm(moving.at) <= moving.near_nm
        })
    }

    /// Whether the aircraft has come past what was to end the leg: a wind or a turn unlike
    /// the planned one can bring it there early.
    fn has_crossed(&self, pair: Pair<'_>, at: LatLon) -> bool {
        Goal::of(pair.leg, pair.next)
            .zip(self.row.segments.first())
            .is_some_and(|(goal, first)| goal.is_crossed(first.start(), at))
    }

    /// Keeps an open leg drawn ahead of the aircraft, and draws a leg that follows no line
    /// again from where the wind has brought it.
    fn redraw(&mut self, pair: Pair<'_>, moving: &Moving) -> Result<(), Full> {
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
    fn replan(&mut self, pair: Pair<'_>, moving: &Moving) -> Result<(), Full> {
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

impl Planned {
    fn for_pace(pace: &Pace) -> Self {
        Self {
            kt: pace.airspeed_kt + pace.wind.kt,
            limit_deg: pace.limit_deg,
        }
    }

    /// Whether `pace` is another one than was planned for.
    fn is_past(&self, pace: &Pace) -> bool {
        let now = Self::for_pace(pace);
        (now.kt - self.kt).abs() > REPLAN_KT || (now.limit_deg - self.limit_deg).abs() > REPLAN_DEG
    }
}

/// Whether something other than a place has ended `leg`.
fn is_ended(leg: &Leg, moving: &Moving) -> bool {
    match (leg.path(), leg.end()) {
        (Path::Hold { .. }, _) => false,
        (_, End::Altitude(end_ft)) => moving.altitude_ft.is_some_and(|ft| ft >= *end_ft),
        _ => false,
    }
}
