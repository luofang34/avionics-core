// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Draws a line over the ground, each piece beginning where the one before it ends.

use libm::{atan2, sqrt};

use crate::earth::{LatLon, wrap_180, wrap_360};
use crate::memory::Full;

use super::corner::{Corner, Shape, bend_deg, corner};
use super::plane::Plane;
use super::{Pieces, Segment, Side};

/// Pieces shorter than this are not drawn, nautical miles.
const SHORTEST_NM: f64 = 1e-6;
/// Off a line by no more than this counts as on it, nautical miles. The fixes and arcs of a
/// database are given to about 0.02.
const NEAR_NM: f64 = 0.05;
/// A turn that ends this close to a line ends on it, nautical miles.
const TANGENT_NM: f64 = 1e-3;
/// Two courses no farther apart than this count as one, degrees.
const ALIKE_DEG: f64 = 1.0;
/// A turn this close to a full circle is none, degrees: rounding turned it round.
const FULL_DEG: f64 = 359.99;

/// A turn to a published side is no longer than this, degrees: the little that is then left
/// of a circle is turned the other way.
const LOOP_DEG: f64 = 315.0;

/// Places tried for meeting a line, each a little farther on than the last: enough for
/// hundreds of nautical miles.
const MOST_TRIES: usize = 80;

/// What a way onto a line keeps to.
struct Limits {
    /// The side of its first turn.
    side: Option<Side>,
    /// The greatest angle the line is met at, degrees.
    join_deg: f64,
    /// The farthest along the line that it is met, nautical miles.
    most_nm: f64,
}

/// Where a line has come to, and the pieces drawn so far.
#[derive(Debug, Clone)]
pub(super) struct Pen {
    pub(super) at: LatLon,
    pub(super) course_deg: f64,
    /// Radius of the turns it draws, nautical miles.
    pub(super) radius_nm: f64,
    /// Radius of a turn where one of the other has no room.
    tight_nm: f64,
    pub(super) segments: Pieces,
    /// A piece had no room, so what has been drawn is no line.
    is_full: bool,
}

impl Pen {
    /// Turns are drawn with the first of `radii_nm`, and with the second one where that has no
    /// room.
    pub(super) const fn new(at: LatLon, course_deg: f64, radii_nm: [f64; 2]) -> Self {
        let [radius_nm, tight_nm] = radii_nm;
        Self {
            at,
            course_deg,
            radius_nm,
            tight_nm,
            segments: Pieces::new(),
            is_full: false,
        }
    }

    /// What has been drawn, if it all had room.
    pub(super) fn pieces(self) -> Result<Pieces, Full> {
        if self.is_full {
            return Err(Full);
        }
        Ok(self.segments)
    }

    /// Another one that goes on from here, with nothing drawn.
    pub(super) const fn onward(&self) -> Self {
        self.turning(self.radius_nm)
    }

    /// Goes on from where it is behind other pieces than those drawn so far.
    pub(super) fn behind(&mut self, flown: &[Segment]) -> Result<(), Full> {
        self.segments = Pieces::try_from(flown)?;
        Ok(())
    }

    /// Turns no tighter than planned from here on.
    pub(super) const fn keep_wide(&mut self) {
        self.tight_nm = self.radius_nm;
    }

    /// Every turn as tight as may be from here on.
    pub(super) const fn go_tight(&mut self) {
        self.radius_nm = self.tight_nm;
    }

    /// Another one from here, with turns of `radius_nm`.
    const fn turning(&self, radius_nm: f64) -> Self {
        Self {
            at: self.at,
            course_deg: self.course_deg,
            radius_nm,
            tight_nm: self.tight_nm,
            segments: Pieces::new(),
            is_full: false,
        }
    }

    /// The turn from `into` onto `out`, which meet near `place`: the planned one, or one with
    /// less room. None where neither `fits`.
    pub(super) fn corner(
        &self,
        place: LatLon,
        into: &Shape,
        out: &Shape,
        fits: impl Fn(&Corner) -> bool,
    ) -> Option<Corner> {
        [self.radius_nm, self.tight_nm]
            .into_iter()
            .find_map(|radius_nm| corner(place, into, out, radius_nm).filter(&fits))
    }

    pub(super) fn draw(&mut self, segment: Segment) {
        if segment.length_nm() > SHORTEST_NM {
            self.at = segment.end();
            self.course_deg = segment.end_course_deg();
            self.is_full |= self.segments.push(segment).is_err();
        }
    }

    /// What another one has drawn from here.
    fn draw_all(&mut self, path: Self) {
        self.is_full |= path.is_full;
        for segment in path.segments {
            self.draw(segment);
        }
    }

    /// Straight on.
    pub(super) fn ahead(&mut self, length_nm: f64) {
        self.draw(Segment::Line {
            from: self.at,
            course_deg: self.course_deg,
            length_nm,
        });
    }

    /// Straight to a place.
    pub(super) fn line_to(&mut self, to: LatLon) {
        self.draw(Segment::Line {
            from: self.at,
            course_deg: self.at.course_deg(to),
            length_nm: self.at.distance_nm(to),
        });
    }

    /// Along `shape`, which it is on, to abeam of a place.
    pub(super) fn follow(&mut self, shape: &Shape, to: LatLon) {
        match *shape {
            Shape::Line { .. } => self.line_to(to),
            Shape::Arc {
                centre,
                radius_nm,
                turn,
            } => {
                let from_deg = centre.course_deg(self.at);
                let sweep_deg = wrap_360(turn.sign() * (centre.course_deg(to) - from_deg));
                if sweep_deg < FULL_DEG {
                    self.draw(Segment::Arc {
                        centre,
                        radius_nm,
                        turn,
                        from_deg,
                        sweep_deg,
                    });
                }
            }
        }
    }

    /// Takes the last straight piece back, to end it elsewhere on the same course.
    pub(super) fn lift(&mut self) {
        if let Some(Segment::Line {
            from, course_deg, ..
        }) = self.segments.last().copied()
        {
            self.segments.pop();
            (self.at, self.course_deg) = (from, course_deg);
        }
    }

    /// The turn from the present course by `sweep_deg`.
    pub(super) fn turned(&self, turn: Side, sweep_deg: f64) -> Segment {
        let inward = wrap_360(self.course_deg + turn.sign() * 90.0);
        let centre = self.at.moved(inward, self.radius_nm);
        Segment::Arc {
            centre,
            radius_nm: self.radius_nm,
            turn,
            from_deg: centre.course_deg(self.at),
            sweep_deg,
        }
    }

    pub(super) fn turn(&mut self, turn: Side, sweep_deg: f64) {
        self.draw(self.turned(turn, sweep_deg));
    }

    /// Turns to a true course, to `side` or the shorter way.
    pub(super) fn turn_to(&mut self, course_deg: f64, side: Option<Side>) {
        let off = wrap_180(course_deg - self.course_deg);
        let long = side.map(|side| (side, wrap_360(side.sign() * off)));
        let (turn, sweep) = long
            .filter(|(_, sweep)| *sweep <= LOOP_DEG)
            .unwrap_or((Side::of(off), off.abs()));
        self.turn(turn, sweep);
    }

    /// Whether it has come to a place, as exactly as places are published.
    pub(super) fn is_at(&self, place: LatLon) -> bool {
        self.at.distance_nm(place) < NEAR_NM
    }

    /// Turns to `side`, or the shorter way, until `to` is straight ahead, and goes there.
    pub(super) fn direct(&mut self, to: LatLon, side: Option<Side>) {
        if self.is_at(to) {
            return;
        }
        let is_short = |side: &Side| self.toward(to, *side).is_none_or(|deg| deg <= LOOP_DEG);
        let side = side.filter(is_short);
        let near = side.unwrap_or_else(|| self.side_of(to));
        // A place inside the turn towards it is reached by a tighter one, or else the long
        // way round.
        let is_ahead = self.turn_toward(to, near)
            || self.turn_tightly_toward(to, near)
            || (side.is_none() && self.turn_toward(to, near.other()));
        if !is_ahead {
            self.clear_of(to, near);
        }
        self.line_to(to);
    }

    fn turn_tightly_toward(&mut self, to: LatLon, turn: Side) -> bool {
        let mut tight = self.turning(self.tight_nm);
        let is_ahead = tight.turn_toward(to, turn);
        self.draw_all(tight);
        is_ahead
    }

    /// The side a place lies on.
    fn side_of(&self, to: LatLon) -> Side {
        Side::of(wrap_180(self.at.course_deg(to) - self.course_deg))
    }

    /// Turns until `to` is straight ahead. Draws nothing and says no where `to` lies inside
    /// that turn.
    fn turn_toward(&mut self, to: LatLon, turn: Side) -> bool {
        let sweep = self.toward(to, turn);
        if let Some(sweep) = sweep {
            self.turn(turn, sweep);
        }
        sweep.is_some()
    }

    /// Degrees to turn until `to` is ahead; none while it lies inside the turn.
    fn toward(&self, to: LatLon, turn: Side) -> Option<f64> {
        let plane = Plane::at(self.at, self.course_deg);
        let to = plane.point(to);
        let (x, y) = (to.x, to.y - turn.sign() * self.radius_nm);
        let square = x * x + y * y - self.radius_nm * self.radius_nm;
        if square < 0.0 {
            return None;
        }
        let ahead = atan2(y, x) + turn.sign() * atan2(self.radius_nm, sqrt(square));
        let sweep = wrap_360(turn.sign() * ahead.to_degrees());
        Some(if sweep > FULL_DEG { 0.0 } else { sweep })
    }

    /// Goes straight on until a turn to `turn` can reach `to`, and turns.
    fn clear_of(&mut self, to: LatLon, turn: Side) {
        let plane = Plane::at(self.at, self.course_deg);
        let to_point = plane.point(to);
        let aside = to_point.y - turn.sign() * self.radius_nm;
        let reach = sqrt((self.radius_nm * self.radius_nm - aside * aside).max(0.0));
        self.ahead(to_point.x + reach + 1e-3);
        if let Some(sweep) = self.toward(to, turn) {
            self.turn(turn, sweep);
        }
    }

    /// Whether it is on `shape` and goes along it.
    pub(super) fn is_on(&self, shape: &Shape) -> bool {
        let off = wrap_180(shape.course_deg(self.at) - self.course_deg);
        shape.across_nm(self.at).abs() < NEAR_NM && off.abs() < ALIKE_DEG
    }

    /// Goes onto `shape`, which it meets at `join_deg` or less within `most_nm` along it.
    /// The first turn goes to `side`, where one is given. Draws nothing and says no where
    /// that does not fit.
    pub(super) fn join(
        &mut self,
        shape: &Shape,
        side: Option<Side>,
        join_deg: f64,
        most_nm: f64,
    ) -> bool {
        // A little beside the line is no bend, unless the end of the line is close.
        let bend = atan2(shape.across_nm(self.at).abs(), most_nm).to_degrees();
        if self.is_on(shape) && bend < ALIKE_DEG {
            return true;
        }
        if let Some(turn) = self.turn_onto(shape, side, most_nm) {
            self.draw(turn);
            return true;
        }
        // Too close to the fix for that, it is met by a tighter turn or from the other side.
        let ways = [
            (self.radius_nm, side),
            (self.tight_nm, side),
            (self.radius_nm, None),
        ];
        let found = ways.into_iter().find_map(|(radius_nm, side)| {
            let limits = Limits {
                side,
                join_deg,
                most_nm,
            };
            self.turning(radius_nm).soonest(shape, &limits)
        });
        let Some(found) = found else {
            return false;
        };
        self.draw_all(found);
        true
    }

    /// The way that meets `shape` first.
    fn soonest(&self, shape: &Shape, limits: &Limits) -> Option<Self> {
        let mut short = 0.0;
        let mut way = 0.0;
        let mut found = None;
        for _ in 0..MOST_TRIES {
            found = self.meeting(shape, way, limits);
            if found.is_some() || way > limits.most_nm {
                break;
            }
            short = way;
            way = way * 1.15 + self.radius_nm / 8.0;
        }
        let mut found = found?;
        // The place found is the first of some tried: the earliest lies a little before it.
        for _ in 0..12 {
            let middle = f64::midpoint(short, way);
            match self.meeting(shape, middle, limits) {
                Some(path) => {
                    way = middle;
                    found = path;
                }
                None => short = middle,
            }
        }
        Some(found)
    }

    /// The one turn that ends on `shape`, where there is such a turn: a half circle from the
    /// line beside it.
    fn turn_onto(&self, shape: &Shape, side: Option<Side>, most_nm: f64) -> Option<Segment> {
        let mut path = self.turning(self.radius_nm);
        path.turn_to(shape.course_deg(self.at), side);
        let fits = shape.across_nm(path.at).abs() < TANGENT_NM
            && shape.between_nm(self.at, path.at) <= most_nm;
        path.segments.pop().filter(|_| fits)
    }

    /// The way onto `shape` over the place `way_nm` farther along it than abeam.
    fn meeting(&self, shape: &Shape, way_nm: f64, limits: &Limits) -> Option<Self> {
        let to = shape.ahead(self.at, way_nm);
        let mut path = self.turning(self.radius_nm);
        // A place inside the turn towards it is passed by: one farther on is met sooner.
        let turn = limits.side.unwrap_or_else(|| self.side_of(to));
        let sweep = self.toward(to, turn).filter(|deg| *deg <= LOOP_DEG)?;
        path.turn(turn, sweep);
        path.line_to(to);
        let into = Shape::Line {
            through: to,
            course_deg: path.course_deg,
        };
        let bend = bend_deg(to, &into, shape);
        if bend.abs() < ALIKE_DEG {
            return (way_nm <= limits.most_nm).then_some(path);
        }
        if bend.abs() > limits.join_deg + 1e-6 {
            return None;
        }
        let turn = corner(to, &into, shape, self.radius_nm)?;
        let Some(Segment::Line {
            from,
            course_deg,
            length_nm,
        }) = path.segments.pop()
        else {
            return None;
        };
        if turn.lead_nm > length_nm || way_nm + turn.follow_nm > limits.most_nm {
            return None;
        }
        (path.at, path.course_deg) = (from, course_deg);
        path.ahead(length_nm - turn.lead_nm);
        path.turn(turn.turn, turn.sweep_deg);
        Some(path)
    }
}
