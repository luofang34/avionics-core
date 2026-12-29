// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The path down at each leg of a plan, wherever the aircraft is.

use avionics_base::memory::List;

use super::super::figures::LegFigures;
use super::super::leg::{Part, PlanLeg};
use super::super::navigation::Navigation;
use super::super::numbers::LegId;
use super::chosen::Chosen;
use super::{DescentPath, angle_deg, feet_per_nm, has_way};

/// An altitude at which the end of a leg is to be crossed, and the path that leads down to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    /// The leg.
    pub leg: LegId,
    /// Feet, as the altimeter shows them.
    pub ft: f64,
    /// The angle of the path, degrees below the horizon.
    pub angle_deg: f64,
}

impl Crossing {
    /// A place without an altitude yet.
    pub(super) const fn none(leg: LegId) -> Self {
        Self {
            leg,
            ft: 0.0,
            angle_deg: 0.0,
        }
    }
}

/// Why an altitude is left out of the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unfit {
    /// It is above the one before it. A departure climbs, so that its altitudes count only among
    /// themselves.
    Climbs,
    /// The path to it from the one before would be steeper than any may be.
    TooSteep,
    /// The crew goes down to a later one at once.
    PassedOver,
}

/// What the path has at the end of a leg.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AtEnd {
    /// No path: nothing is wanted there or behind it, or the way from there has no known length.
    Nothing,
    /// The path leads to this altitude.
    Crossing(Crossing),
    /// This altitude is wanted and cannot be used.
    Unfit {
        /// Feet.
        ft: f64,
        /// Why.
        why: Unfit,
    },
    /// The path to a later crossing is at this altitude there, feet. It is never higher than the
    /// crossing before. An aircraft that flies lower than this comes to the path later.
    Between(f64),
}

#[derive(Debug, Clone, Copy)]
struct Row {
    leg: LegId,
    end: AtEnd,
    /// The length of the leg, nautical miles.
    nm: f64,
    /// Its length is not known.
    is_gap: bool,
    /// No path lies higher here, feet: the crossing before.
    most_ft: f64,
}

/// The path down at the end of each leg of a plan.
#[derive(Debug, Clone)]
pub struct Profile<const LEGS: usize> {
    rows: List<Row, LEGS>,
    /// The crossing at the end of the leg that is flown, in the plan or outside it.
    active: Option<Crossing>,
}

/// One leg further on.
#[derive(Debug, Clone, Copy)]
pub(super) struct Step {
    pub(super) crossing: Option<Crossing>,
    /// Its length, nautical miles.
    pub(super) nm: f64,
    /// Its own number, if its length is not known.
    pub(super) gap: Option<LegId>,
}

/// What lies before a leg.
#[derive(Debug, Clone, Copy)]
struct Before {
    /// The last crossing, and the part of the plan it is in.
    last: Option<(f64, Part)>,
    /// The way since, nautical miles.
    nm: f64,
    /// Its length is known.
    is_whole: bool,
}

impl Before {
    fn gone(mut self, figures: &LegFigures, is_gap: bool) -> Self {
        self.nm += figures.nm.unwrap_or(0.0);
        self.is_whole &= !is_gap;
        self
    }

    /// The altitude from which a leg in `part` goes down.
    fn before_ft(&self, part: Part) -> Option<f64> {
        let climbs = |of: Part| of == Part::Departure && part != Part::Departure;
        let last = self.last.filter(|(_, of)| !climbs(*of));
        last.map(|(ft, _)| ft)
    }
}

impl DescentPath {
    /// The path at the end of each leg of the plan, by what the crew has chosen. `wanted` says at
    /// which altitude the end of a leg is to be crossed, feet.
    #[must_use]
    pub fn profile<const LEGS: usize>(
        &self,
        flown: &Navigation<LEGS>,
        wanted: impl Fn(&PlanLeg) -> Option<f64>,
    ) -> Profile<LEGS> {
        let plan = flown.plan();
        let now = flown.active_place();
        let direct = self.chosen.filter(|chosen| chosen.is_direct);
        let direct = direct.and_then(|chosen| plan.place_of(chosen.leg));
        let mut rows = List::new();
        let mut before = Before {
            last: None,
            nm: 0.0,
            is_whole: true,
        };
        for (place, (leg, figures)) in plan.legs().iter().zip(plan.figures()).enumerate() {
            // It may have an altitude of its own, flown direct to.
            let active = flown.active().filter(|_| now == Some(place));
            let leg = active.map_or(leg, |active| active.leg());
            let is_gap = figures.is_gap || !has_way(leg);
            before = before.gone(&figures, is_gap);
            let is_passed = direct.is_some_and(|direct| place < direct);
            let end = match of(leg, &wanted) {
                None => AtEnd::Nothing,
                Some(ft) if is_passed => AtEnd::Unfit {
                    ft,
                    why: Unfit::PassedOver,
                },
                Some(ft) => match self.angle(leg, ft, &before) {
                    Err(why) => AtEnd::Unfit { ft, why },
                    Ok(angle_deg) => AtEnd::Crossing(Crossing {
                        leg: leg.id(),
                        ft,
                        angle_deg,
                    }),
                },
            };
            let most_ft = before.before_ft(leg.part()).unwrap_or(f64::INFINITY);
            if let AtEnd::Crossing(Crossing { ft, .. }) = end {
                before = Before {
                    last: Some((ft, leg.part())),
                    nm: 0.0,
                    is_whole: true,
                };
            }
            let row = Row {
                leg: leg.id(),
                end,
                nm: figures.nm.unwrap_or(0.0),
                is_gap,
                most_ft,
            };
            // It has as many places as the plan.
            if rows.push(row).is_err() {
                break;
            }
        }
        fill_between(&mut rows);
        Profile {
            active: self.active(flown, &rows, wanted),
            rows,
        }
    }

    /// The crossing at the end of the leg that is flown.
    fn active<const LEGS: usize>(
        &self,
        flown: &Navigation<LEGS>,
        rows: &[Row],
        wanted: impl Fn(&PlanLeg) -> Option<f64>,
    ) -> Option<Crossing> {
        let leg = flown.active()?.leg();
        match flown.active_place() {
            Some(place) => rows.get(place)?.end.crossing(),
            // Outside the plan nothing stands before it.
            None => of(leg, wanted).map(|ft| Crossing {
                leg: leg.id(),
                ft,
                angle_deg: self.own(leg.id()),
            }),
        }
    }

    /// The angle for the path to this crossing, whatever stands before it.
    fn own(&self, leg: LegId) -> f64 {
        let chosen = self.chosen.filter(|chosen: &Chosen| chosen.leg == leg);
        chosen.map_or(self.rules.usual_deg, |chosen| chosen.angle_deg)
    }

    /// The angle of the path that leads to `ft` at the end of `leg`.
    fn angle(&self, leg: &PlanLeg, ft: f64, before: &Before) -> Result<f64, Unfit> {
        let own = self.own(leg.id());
        let Some(from_ft) = before.before_ft(leg.part()) else {
            return Ok(own);
        };
        if ft > from_ft {
            return Err(Unfit::Climbs);
        }
        if !before.is_whole {
            return Ok(own);
        }
        let straight = angle_deg(from_ft - ft, before.nm);
        if from_ft > ft && straight > self.rules.steepest_deg {
            return Err(Unfit::TooSteep);
        }
        Ok(if from_ft > ft { own.max(straight) } else { own })
    }
}

/// The altitude that is wanted at the end of `leg`. The plan begins with its origin, a hold goes
/// round, and a missed approach climbs: there is none.
fn of(leg: &PlanLeg, wanted: impl Fn(&PlanLeg) -> Option<f64>) -> Option<f64> {
    if leg.part() == Part::Origin || leg.is_missed() || leg.is_hold() {
        return None;
    }
    wanted(leg).filter(|ft| ft.is_finite())
}

/// Gives the ends without an altitude that of the path which goes on from there.
fn fill_between(rows: &mut [Row]) {
    // The altitude at the end of the leg before, and how steeply it goes down.
    let mut behind: Option<(f64, f64)> = None;
    for row in rows.iter_mut().rev() {
        match (row.end, behind) {
            (AtEnd::Crossing(it), _) => behind = Some((it.ft, feet_per_nm(it.angle_deg))),
            (AtEnd::Nothing, Some((ft, _))) => row.end = AtEnd::Between(ft.min(row.most_ft)),
            _ => {}
        }
        behind = behind.filter(|_| !row.is_gap);
        behind = behind.map(|(ft, slope)| (ft + row.nm * slope, slope));
    }
}

impl AtEnd {
    /// The crossing there.
    #[must_use]
    pub const fn crossing(self) -> Option<Crossing> {
        match self {
            Self::Crossing(crossing) => Some(crossing),
            Self::Nothing | Self::Unfit { .. } | Self::Between(_) => None,
        }
    }
}

impl<const LEGS: usize> Profile<LEGS> {
    /// What the path has at the end of each leg, in their order.
    pub fn ends(&self) -> impl Iterator<Item = AtEnd> + '_ {
        self.rows.iter().map(|row| row.end)
    }

    /// The crossing at the end of the leg that is flown, also where that is not in the plan.
    #[must_use]
    pub const fn active(&self) -> Option<Crossing> {
        self.active
    }

    /// The legs from `place` on.
    pub(super) fn from(&self, place: usize) -> impl Iterator<Item = Step> + '_ {
        let rows = self.rows.iter().skip(place);
        rows.map(|row| Step {
            crossing: row.end.crossing(),
            nm: row.nm,
            gap: row.is_gap.then_some(row.leg),
        })
    }
}
