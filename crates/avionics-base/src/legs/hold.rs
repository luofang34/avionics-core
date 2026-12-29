// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Holding patterns: how one is entered, flown round and left.
//!
//! The pattern is fixed to the ground: two straight lines and two half circles, on the hold's
//! side of the line that leads to its fix.

use libm::{atan2, cos};
use serde::{Deserialize, Serialize};

use crate::earth::{LatLon, wrap_360};

use super::corner::Shape;
use super::pen::Pen;
use super::row::Drawn;
use super::{Begin, End, Leg, Length, Pace, Path, Row, Segment, Side};

/// A teardrop entry leaves the outbound course by this at most, degrees.
const TEARDROP_DEG: f64 = 30.0;

/// How a hold is entered at its fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Entry {
    /// Round at once, as every round behind the first one.
    Direct,
    /// Outbound beside the inbound line, on the side away from the hold, and back over it.
    Parallel,
    /// Outbound across the hold, and round onto the inbound line.
    Teardrop,
}

impl Entry {
    /// The entry for an aircraft that crosses the fix on the true track `track_deg`.
    #[must_use]
    pub fn of(track_deg: f64, inbound_deg: f64, turn: Side) -> Self {
        let off_outbound = wrap_360(turn.sign() * (track_deg - inbound_deg) + 180.0);
        if off_outbound > 0.0 && off_outbound <= 110.0 {
            Self::Parallel
        } else if off_outbound > 110.0 && off_outbound <= 290.0 {
            Self::Direct
        } else {
            Self::Teardrop
        }
    }
}

/// Once round a hold, from its fix and back to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    /// How it leaves the fix.
    pub entry: Entry,
    /// The first piece behind the fix. Those before it lead there.
    pub from: usize,
    /// The straight piece outbound, where there is one.
    pub(super) outbound: usize,
}

/// A hold as large as the speed makes it.
#[derive(Debug, Clone, Copy)]
struct Pattern {
    fix: LatLon,
    inbound_deg: f64,
    turn: Side,
    /// Of its straight lines, nautical miles.
    length_nm: f64,
    join_deg: f64,
}

/// The way of `leg`, which is a hold: to its fix, if that is not where it begins, then once
/// round. It enters by `entry`, or as its track at the fix has it.
pub(super) fn row(leg: &Leg, begin: &Begin, pace: &Pace, entry: Option<Entry>) -> Option<Drawn> {
    let pattern = Pattern::of(leg, pace)?;
    let mut pen = Pen::new(begin.at, begin.course_deg, pace.radii_nm(0.0));
    pen.direct(pattern.fix, leg.turn);
    pen.keep_wide();
    let from = pen.segments.len();
    let entry =
        entry.unwrap_or_else(|| Entry::of(pen.course_deg, pattern.inbound_deg, pattern.turn));
    let length_nm = pattern.outward(&mut pen, entry);
    let outbound = pen.segments.len();
    pen.ahead(length_nm);
    pattern.back(&mut pen, entry);
    let round = Round {
        entry,
        from,
        outbound,
    };
    let altitude_ft = match *leg.end() {
        End::Altitude(end_ft) => Some(begin.altitude_ft.map_or(end_ft, |ft| ft.max(end_ft))),
        _ => begin.altitude_ft,
    };
    Some(pattern.finish(pen, round, altitude_ft))
}

/// The same round with the turn inbound begun where the aircraft is: `along_nm` along the
/// piece `piece`. None where that turn has begun, or the hold has not.
pub(super) fn turned_back(
    leg: &Leg,
    row: &Row,
    (piece, along_nm): (usize, f64),
    pace: &Pace,
) -> Option<Drawn> {
    let round = row.round?;
    if piece < round.from || piece > round.outbound {
        return None;
    }
    let pattern = Pattern::of(leg, pace)?;
    let (flown, ahead) = row.segments.split_at_checked(round.outbound)?;
    let next = ahead.first()?;
    let mut pen = Pen::new(next.start(), next.course_at(0.0), pace.radii_nm(0.0));
    if let Err(full) = pen.behind(flown) {
        return Some(Err(full));
    }
    pen.keep_wide();
    if piece == round.outbound {
        if matches!(next, Segment::Arc { .. }) {
            return None;
        }
        pen.ahead(along_nm);
    }
    pattern.back(&mut pen, round.entry);
    Some(pattern.finish(pen, round, row.next.altitude_ft))
}

impl Pattern {
    fn of(leg: &Leg, pace: &Pace) -> Option<Self> {
        let Path::Hold {
            inbound_deg,
            turn,
            length,
        } = *leg.path()
        else {
            return None;
        };
        let length_nm = match length {
            Length::Distance(nm) => nm,
            // The time is that of the way inbound.
            Length::Time(s) => pace.ground_kt(inbound_deg) * s / 3_600.0,
        };
        Some(Self {
            fix: leg.fix()?.at,
            inbound_deg,
            turn,
            length_nm,
            join_deg: pace.turning.join_deg,
        })
    }

    const fn inbound(&self) -> Shape {
        Shape::Line {
            through: self.fix,
            course_deg: self.inbound_deg,
        }
    }

    /// Turns onto the way outbound. How long that is, nautical miles.
    fn outward(&self, pen: &mut Pen, entry: Entry) -> f64 {
        let outbound_deg = wrap_360(self.inbound_deg + 180.0);
        let abeam = self.fix.moved(outbound_deg, self.length_nm);
        let wide_nm = 2.0 * pen.radius_nm;
        let off_deg = match entry {
            Entry::Direct => {
                let aside = self.inbound().course_deg(abeam) + self.turn.sign() * 90.0;
                pen.direct(abeam.moved(wrap_360(aside), wide_nm), Some(self.turn));
                let whole = pen.segments.last().map_or(0.0, Segment::length_nm);
                pen.lift();
                return whole;
            }
            Entry::Parallel => 0.0,
            // No farther across than to where the round turns back.
            Entry::Teardrop => atan2(wide_nm, self.length_nm)
                .to_degrees()
                .min(TEARDROP_DEG),
        };
        pen.turn_to(wrap_360(outbound_deg - self.turn.sign() * off_deg), None);
        let out_nm = -pen.at.about(self.fix, self.inbound_deg).along_nm;
        self.length_nm - out_nm / cos(off_deg.to_radians())
    }

    /// Turns back onto the inbound line and goes to the fix, or straight to the fix where
    /// there is no room to meet the line before it.
    fn back(&self, pen: &mut Pen, entry: Entry) {
        let turn = match entry {
            Entry::Parallel => self.turn.other(),
            Entry::Direct | Entry::Teardrop => self.turn,
        };
        let inbound = self.inbound();
        let room = inbound.between_nm(pen.at, self.fix);
        if pen.join(&inbound, Some(turn), self.join_deg, room) {
            pen.line_to(self.fix);
        } else {
            pen.direct(self.fix, Some(turn));
        }
    }

    fn finish(&self, pen: Pen, round: Round, altitude_ft: Option<f64>) -> Drawn {
        Ok(Row {
            open: false,
            missed: false,
            round: Some(round),
            room_kt: 0.0,
            next: Begin {
                at: pen.at,
                course_deg: pen.course_deg,
                fix: Some(self.fix),
                turning: None,
                altitude_ft,
            },
            segments: pen.pieces()?,
        })
    }
}
