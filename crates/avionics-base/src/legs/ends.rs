// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Where a leg ends that no fix ends.

use crate::earth::LatLon;
use crate::memory::Full;

use super::corner::Shape;
use super::goal::Goal;
use super::pen::Pen;
use super::row::{Drawn, Way};
use super::{Begin, End, Pieces, Row, Segment};

/// A leg that ends at an altitude is drawn at least this far ahead, nautical miles.
const DRAWN_NM: f64 = 0.5;
/// A leg that only the crew ends is drawn this far ahead, nautical miles.
const OPEN_NM: f64 = 5.0;
/// A leg to a line that it does not meet goes on for this long once its course is flown,
/// seconds. The next leg then leads to its line from there. Assumed: the guides only say that
/// a heading is flown until the first course leg.
const MISSED_S: f64 = 10.0;
/// The climb is taken as no flatter than this, feet in a nautical mile: a level aircraft
/// would draw it without an end.
const LEAST_CLIMB_FT_NM: f64 = 100.0;
/// A turn is looked at in steps of this for where it crosses the next line, degrees.
const STEP_DEG: f64 = 5.0;
/// Such steps in a full circle, and one for what rounding leaves of it.
const MOST_STEPS: usize = 73;
/// Halvings of such a step: to less than a foot.
const HALVINGS: usize = 20;

impl Way<'_> {
    /// Straight on from where `pen` is on the line or the heading of the leg, to its end.
    pub(super) fn until_ended(&self, mut pen: Pen) -> Option<Drawn> {
        match *self.leg.end() {
            End::Altitude(end_ft) => {
                let climb_ft = end_ft - self.begin.altitude_ft.unwrap_or(end_ft);
                let flown_nm = pen.segments.iter().map(Segment::length_nm).sum::<f64>();
                let whole_nm = climb_ft / self.pace.climb_ft_nm.max(LEAST_CLIMB_FT_NM);
                pen.ahead((whole_nm - flown_nm).max(DRAWN_NM));
                Some(opened(Row::ended(pen, None, Some(end_ft))))
            }
            End::Crew => Some(self.open(pen)),
            End::NextLeg | End::Distance { .. } | End::Radial { .. } => Some(self.until_met(pen)),
            End::Fix | End::Length(_) => None,
        }
    }

    /// On without an end.
    fn open(&self, mut pen: Pen) -> Drawn {
        pen.ahead(OPEN_NM);
        opened(Row::ended(pen, None, self.begin.altitude_ft))
    }

    /// On along a course that does not meet the line of the next leg.
    fn miss(&self, mut pen: Pen) -> Drawn {
        pen.ahead(self.pace.ground_kt(pen.course_deg) * MISSED_S / 3_600.0);
        let row = Row::ended(pen, None, self.begin.altitude_ft)?;
        Ok(Row {
            missed: true,
            ..row
        })
    }

    /// On to what ends the leg. Where that is a line that is not met, the leg gives way to
    /// the next one; anything else is left to the crew.
    pub(super) fn until_met(&self, pen: Pen) -> Drawn {
        let Some(goal) = Goal::of(self.leg, self.next) else {
            return self.open(pen);
        };
        if let Some(row) = self.met(&goal, pen.clone()) {
            return row;
        }
        let begin = self.begin;
        if begin.turning.is_none() && goal.is_behind(begin.at, begin.course_deg) {
            let pen = Pen::new(begin.at, begin.course_deg, self.pace.radii_nm(0.0));
            return Row::ended(pen, None, begin.altitude_ft);
        }
        match goal {
            // A turn wider than the aircraft's would have met it: it is as good as met there.
            Goal::Line { .. } if goal.is_behind(pen.at, pen.course_deg) => {
                Row::ended(pen, None, begin.altitude_ft)
            }
            Goal::Line { .. } => self.miss(pen),
            _ => self.open(pen),
        }
    }

    /// On to `goal`, or to the turn onto it if it is a line, where it is met.
    pub(super) fn met(&self, goal: &Goal<'_>, mut pen: Pen) -> Option<Drawn> {
        let altitude_ft = self.begin.altitude_ft;
        if pen.stop_across(goal) {
            return Some(Row::ended(pen, None, altitude_ft));
        }
        let way_nm = goal.ahead_nm(pen.at, pen.course_deg)?;
        let Goal::Line { line, .. } = goal else {
            pen.ahead(way_nm);
            return Some(Row::ended(pen, None, altitude_ft));
        };
        let straight = Shape::Line {
            through: pen.at,
            course_deg: pen.course_deg,
        };
        let place = straight.ahead(pen.at, way_nm);
        let room_nm = goal.room_nm(place);
        let turn = pen.corner(place, &straight, line, |turn| {
            turn.lead_nm <= way_nm && turn.follow_nm <= room_nm
        });
        pen.ahead(way_nm - turn.map_or(0.0, |turn| turn.lead_nm));
        let turning = turn.map(|turn| {
            pen.radius_nm = turn.radius_nm;
            pen.turned(turn.turn, turn.sweep_deg)
        });
        Some(Row::ended(pen, turning, altitude_ft))
    }
}

/// The same line, which goes on beyond where it is drawn to.
fn opened(row: Drawn) -> Drawn {
    row.map(|row| Row { open: true, ..row })
}

impl Row {
    /// A leg that ends where `pen` is, with `turning` left to the next.
    pub(super) fn ended(pen: Pen, turning: Option<Segment>, altitude_ft: Option<f64>) -> Drawn {
        Ok(Self {
            next: Begin {
                turning,
                altitude_ft,
                ..Begin::from(pen.at, pen.course_deg)
            },
            segments: pen.pieces()?,
            open: false,
            missed: false,
            round: None,
            room_kt: 0.0,
        })
    }

    /// Leads straight on from `here` for `left_nm`, and to the next leg from there.
    pub(super) fn lead_on(&mut self, here: Begin, left_nm: f64) -> Result<(), Full> {
        let ahead = Segment::Line {
            from: here.at,
            course_deg: here.course_deg,
            length_nm: left_nm.max(0.0),
        };
        self.segments = Pieces::try_from(core::slice::from_ref(&ahead))?;
        self.next = Begin {
            altitude_ft: here.altitude_ft,
            ..Begin::from(ahead.end(), ahead.end_course_deg())
        };
        Ok(())
    }

    /// Keeps an open leg drawn ahead of an aircraft that is `along_nm` along its last piece.
    pub(super) fn stretch(&mut self, end: &End, along_nm: f64) {
        let ahead_nm = match end {
            End::Altitude(_) => DRAWN_NM,
            _ => OPEN_NM,
        };
        let Some(last) = self.segments.last_mut().filter(|_| self.open) else {
            return;
        };
        if let Segment::Line { length_nm, .. } = last {
            *length_nm = length_nm.max(along_nm + ahead_nm);
            (self.next.at, self.next.course_deg) = (last.end(), last.end_course_deg());
        }
    }
}

impl Pen {
    /// Takes back what has been drawn beyond `goal`. Says no where that was not crossed.
    fn stop_across(&mut self, goal: &Goal<'_>) -> bool {
        let Some(first) = self.segments.first().map(Segment::start) else {
            return false;
        };
        let found = self
            .segments
            .iter()
            .enumerate()
            .find_map(|(index, segment)| {
                let along_nm = crossing_nm(segment, |at| goal.is_crossed(first, at))?;
                Some((index, segment.shortened(along_nm)))
            });
        let Some((index, last)) = found else {
            return false;
        };
        self.segments.truncate(index);
        (self.at, self.course_deg) = (last.start(), last.course_at(0.0));
        self.draw(last);
        true
    }
}

/// How far along a segment `is_beyond` begins to hold, nautical miles.
pub(super) fn crossing_nm(segment: &Segment, is_beyond: impl Fn(LatLon) -> bool) -> Option<f64> {
    let length_nm = segment.length_nm();
    let step_nm = match segment {
        Segment::Line { .. } => length_nm,
        Segment::Arc { radius_nm, .. } => radius_nm * STEP_DEG.to_radians(),
    };
    let (mut short, mut far) = (0.0, step_nm);
    let mut is_met = false;
    for _ in 0..MOST_STEPS {
        is_met = is_beyond(segment.place(far.min(length_nm)));
        if is_met || far >= length_nm {
            break;
        }
        (short, far) = (far, far + step_nm);
    }
    if !is_met {
        return None;
    }
    far = far.min(length_nm);
    for _ in 0..HALVINGS {
        let middle = f64::midpoint(short, far);
        if is_beyond(segment.place(middle)) {
            far = middle;
        } else {
            short = middle;
        }
    }
    Some(far)
}
