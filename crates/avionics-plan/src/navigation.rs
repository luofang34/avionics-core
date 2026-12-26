// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A plan that is flown: which of its legs is the active one, and what is still ahead.

mod command;
mod follow;
#[cfg(test)]
mod tests;

use avionics_base::earth::LatLon;
use avionics_base::legs::Path;
use avionics_base::navdata::AltitudeLimit;

use super::figures::{Before, Distance, LegFigures, along_row};
use super::leg::PlanLeg;
use super::numbers::{Numbers, UnitNumber};
use super::plan::{Plan, PlanRules};
use super::refusal::PlanRefusal;

pub use command::{PlanChange, PlanCommand, PlanOutcome};

/// How a point is flown direct to.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Direct {
    /// The true course to it that the crew has chosen, degrees. None: straight from where the
    /// aircraft was.
    pub course_deg: Option<f64>,
    /// The altitude there that the crew has chosen. None: that of the plan, if it has one.
    pub altitude: Option<AltitudeLimit>,
}

/// The leg that is flown.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveLeg {
    leg: PlanLeg,
    from: Option<LatLon>,
    direct: Option<Direct>,
}

impl ActiveLeg {
    /// The leg as it is flown. It has the number of the one in the plan, if it is one.
    #[must_use]
    pub const fn leg(&self) -> &PlanLeg {
        &self.leg
    }

    /// Where it begins. None where that follows from the leg alone, or was not known when it
    /// became active.
    #[must_use]
    pub const fn from(&self) -> Option<LatLon> {
        self.from
    }

    /// Its course where it begins and its length, as it is flown. They differ from those in the
    /// plan when it began at the aircraft, or when the leg before it has changed since. Without a
    /// known beginning only a course is told that the leg has by itself.
    #[must_use]
    pub fn figures(&self) -> LegFigures {
        let before = self.from.map_or(Before::Unknown, Before::Place);
        self.leg.figures(before)
    }

    /// How its point is flown direct to. None: it is flown as the plan has it.
    #[must_use]
    pub const fn direct(&self) -> Option<Direct> {
        self.direct
    }
}

/// Where a leg stands to the active one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Progress {
    /// It is behind: flown, or left out.
    Behind,
    /// It is the active one.
    Active,
    /// It is the one that follows the active one.
    Next,
    /// It comes later.
    Ahead,
}

/// What a navigator is told with each command.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Here {
    /// Where the aircraft is, while that is known.
    pub at: Option<LatLon>,
}

/// A plan and the leg of it that is flown.
///
/// The active leg is known by its number, and stays the active one when others come or go before
/// it. When a change takes it out itself, a new leg to the same point in the same part of the plan
/// becomes the active one: a procedure was loaded again. Without such a leg the deck's rule
/// decides, [`ActiveRemoved`](crate::ActiveRemoved). The leg that follows
/// is the first behind all those that lay behind already.
///
/// It gives the numbers of its legs. Each navigation of a unit, and each of another unit that
/// shares the plan, needs a [`UnitNumber`] of its own, so that no two legs have one number.
#[derive(Debug, Clone, PartialEq)]
pub struct Navigation<const LEGS: usize> {
    plan: Plan<LEGS>,
    numbers: Numbers,
    active: Option<ActiveLeg>,
}

impl<const LEGS: usize> Navigation<LEGS> {
    /// Without legs, for a plan that is worked by `rules`. It is as large as its [`Plan`]: make
    /// it in a static, or behind a pointer.
    #[must_use]
    pub const fn new(rules: PlanRules, unit: UnitNumber) -> Self {
        Self {
            plan: Plan::new(rules),
            numbers: Numbers::of(unit),
            active: None,
        }
    }

    /// The plan.
    #[must_use]
    pub const fn plan(&self) -> &Plan<LEGS> {
        &self.plan
    }

    /// Lets `change` work on the plan with the numbers for new legs, and finds the active leg
    /// again. For what is no [`PlanCommand`], such as loading a procedure.
    ///
    /// # Errors
    ///
    /// Those of `change`.
    pub fn change<T>(
        &mut self,
        here: Here,
        change: impl FnOnce(&mut Plan<LEGS>, &mut Numbers) -> Result<T, PlanRefusal>,
    ) -> Result<T, PlanRefusal> {
        let was = self.stand();
        let done = change(&mut self.plan, &mut self.numbers);
        // Also after a refusal: something may have been done before it.
        self.follow(was, here);
        done
    }

    /// The leg that is flown.
    #[must_use]
    pub const fn active(&self) -> Option<&ActiveLeg> {
        self.active.as_ref()
    }

    /// The place of the active leg in the plan. None also when a point outside it is flown to.
    #[must_use]
    pub fn active_place(&self) -> Option<usize> {
        self.plan.place_of(self.active.as_ref()?.leg.id())
    }

    /// The first place that is still ahead. None when the plan does not go on behind the active
    /// leg, because a point outside it was chosen.
    fn first_ahead(&self) -> Option<usize> {
        let active = self.active.as_ref()?;
        let place = self.active_place()?;
        // Flown direct to its fix, a hold itself is still ahead.
        let is_ahead = !active.leg.is_hold() && self.plan.legs().get(place)?.is_hold();
        Some(place.saturating_add(usize::from(!is_ahead)))
    }

    /// The place of the leg that follows the active one. One that ends where the active one does
    /// leads nowhere and is passed over, unless it is a hold.
    #[must_use]
    pub fn next_place(&self) -> Option<usize> {
        let ahead = self.first_ahead()?;
        let end = self.active.as_ref()?.leg.ends_at();
        let is_new = |leg: &PlanLeg| {
            let ends = end.zip(leg.ends_at());
            leg.is_hold() || ends.is_none_or(|(a, b)| a.ident != b.ident || a.at != b.at)
        };
        let mut legs = self.plan.legs().iter().enumerate();
        let next = legs.find(|(place, leg)| *place >= ahead && is_new(leg));
        next.map(|(place, _)| place)
    }

    /// Where the leg at `place` stands. None when no leg of the plan is flown or will be, or the
    /// plan has no such place.
    #[must_use]
    pub fn progress(&self, place: usize) -> Option<Progress> {
        let ahead = self.first_ahead()?;
        self.plan.legs().get(place)?;
        Some(if self.active_place() == Some(place) {
            Progress::Active
        } else if place < ahead {
            Progress::Behind
        } else if self.next_place() == Some(place) {
            Progress::Next
        } else {
            Progress::Ahead
        })
    }

    /// Straight from `here` to the end of the active leg. A gap where one of them is not known.
    /// None when no leg is active.
    #[must_use]
    pub fn to_active(&self, here: Here) -> Option<LegFigures> {
        let end = self.active.as_ref()?.leg.known_end();
        Some(Distance::straight(here.at, end))
    }

    /// The way from `here` to the end of the leg at `place`: straight to the end of the active
    /// one, and along the plan from there. None for a leg behind, whose way is flown already.
    #[must_use]
    pub fn distance_to(&self, place: usize, here: Here) -> Option<Distance> {
        let to_active = self.to_active(here);
        if self.active_place() == Some(place) {
            return Some(Distance::along(to_active.into_iter()));
        }
        let ahead = self.first_ahead()?;
        let later = self.plan.legs().get(ahead..=place)?;
        if later.is_empty() {
            return None;
        }
        let before = Before::behind(&self.active.as_ref()?.leg);
        let way = to_active.into_iter().chain(along_row(later, before));
        Some(Distance::along(way))
    }

    /// The way that is left to the landing, or to the end of the plan once the missed approach is
    /// flown. To a point outside the plan it is the way to that point. None when no leg is active.
    #[must_use]
    pub fn remaining(&self, here: Here) -> Option<Distance> {
        let to_active = self.to_active(here)?;
        let ahead = self.first_ahead();
        let now = self.active_place();
        let landing = self.plan.to_landing().end;
        let landing = Some(landing).filter(|end| now.is_some_and(|now| *end > now));
        let end = landing.unwrap_or(self.plan.legs().len());
        let last = end.checked_sub(1).filter(|last| Some(*last) >= ahead);
        let all = last.and_then(|last| self.distance_to(last, here));
        Some(all.unwrap_or_else(|| Distance::along([to_active].into_iter())))
    }

    /// Flies the leg at `place` as the plan has it, or none where the plan has none.
    fn fly(&mut self, place: usize, here: Option<LatLon>) {
        let legs = self.plan.legs();
        let before = place.checked_sub(1).and_then(|before| legs.get(before));
        self.active = legs.get(place).map(PlanLeg::as_flown).map(|leg| {
            let from = match leg.leg().path() {
                Path::Track | Path::Arc { .. } => before.and_then(PlanLeg::known_end).or(here),
                Path::Direct => here,
                _ => None,
            };
            ActiveLeg {
                leg,
                from,
                direct: None,
            }
        });
    }
}
