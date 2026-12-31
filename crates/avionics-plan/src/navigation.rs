// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A plan that is flown: which of its legs is the active one, and what is still ahead.

mod along;
mod command;
mod direct;
mod follow;
mod hold;
mod phase;
mod replace;
#[cfg(test)]
pub(crate) mod tests;
mod underway;

use avionics_base::earth::LatLon;
use avionics_base::legs::{Flown, Path};
use avionics_base::memory::Ident;
use avionics_base::navdata::ProcedureLeg;

use super::altitude::CrewAltitude;
use super::ends::PlanEnd;
use super::figures::{Before, Distance, LegFigures, along_row};
use super::leg::PlanLeg;
use super::numbers::{LegId, Numbers, UnitNumber};
use super::plan::{MissedApproach, Plan, PlanRules};
use super::procedure::LoadedProcedure;
use super::refusal::PlanRefusal;
use underway::Sequence;

pub use command::{PlanChange, PlanCommand, PlanOutcome};
pub use phase::{FlightPhase, PhaseReach, TerminalAirports, TurnAhead};
pub use underway::{Guidance, Waits};

/// How a point is flown direct to.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Direct {
    /// The true course to it that the crew has chosen, degrees. None: straight from where the
    /// aircraft was.
    pub course_deg: Option<f64>,
    /// What the crew says of the altitude there. `Published` leaves that of the plan, if it has one.
    pub altitude: CrewAltitude,
    /// So far before the point its altitude is to be reached, nautical miles along the course. It
    /// counts up to the point itself: the way to a lower one begins there.
    pub before_nm: f64,
}

impl Direct {
    /// Straight there, and at the altitude that the plan has.
    pub const STRAIGHT: Self = Self {
        course_deg: None,
        altitude: CrewAltitude::Published,
        before_nm: 0.0,
    };
}

/// The leg that is flown.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveLeg {
    leg: PlanLeg,
    from: Option<LatLon>,
    from_leg: Option<LegId>,
    from_ident: Option<Ident>,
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

    /// The leg of the plan at whose end it began, or behind which it follows in the same part of the plan with
    /// a course of its own. None for a direct-to leg or when it did not begin at a leg of the plan.
    #[must_use]
    pub const fn from_leg(&self) -> Option<LegId> {
        self.from_leg
    }

    /// The identifier of the waypoint at the end of [`Self::from_leg`]. None without such a leg, and where
    /// it does not end at a waypoint.
    #[must_use]
    pub const fn from_ident(&self) -> Option<Ident> {
        self.from_ident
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

/// Moves with every change of a navigation: of its plan, or of the leg that is flown. Whoever keeps
/// what was worked out of them keeps this beside it: as long as it is the same, nothing has
/// changed. It can also move although all is as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Revision(u32);

impl Revision {
    const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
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
    /// The line of the active leg, once a step has been made on it.
    flown: Option<Flown>,
    sequence: Sequence,
    /// The crew leaves the hold that is flown, which the next step does.
    leaves_hold: bool,
    /// The crew has chosen the missed approach before its point.
    goes_missed: bool,
    /// A point behind the final fix was flown direct to, and the approach goes on from there.
    joined_inside: bool,
    /// The crew has flown direct to a leg of the plan, and has activated none since.
    joined_direct: bool,
    /// A crew hold waiting behind an off-route direct-to leg.
    off_route_hold: Option<PlanLeg>,
    revision: Revision,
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
            flown: None,
            sequence: Sequence::Running,
            leaves_hold: false,
            goes_missed: false,
            joined_inside: false,
            joined_direct: false,
            off_route_hold: None,
            revision: Revision(0),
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
        self.revision = self.revision.next();
        self.alter(here, change)
    }

    /// Loads `procedure` with its `legs`, as [`Plan::load`] does, or with an `end` as
    /// [`Plan::load_at`]. By [`MissedApproach::StaysWhileFlown`](crate::MissedApproach) the missed
    /// approach that is flown stays before the new approach.
    ///
    /// # Errors
    ///
    /// Those of the two.
    pub fn load(
        &mut self,
        here: Here,
        procedure: LoadedProcedure,
        end: Option<PlanEnd>,
        legs: &[ProcedureLeg],
    ) -> Result<(), PlanRefusal> {
        let stays = self.plan.rules().missed_approach == MissedApproach::StaysWhileFlown;
        let active = self.active.as_ref().filter(|_| stays);
        let kept = active.and_then(|active| self.plan.missed_until(active.leg.id()));
        self.change(here, |plan, numbers| {
            plan.put((procedure, legs), end, kept, numbers)
        })
    }

    /// Which state of the plan and the active leg this is.
    #[must_use]
    pub const fn revision(&self) -> Revision {
        self.revision
    }

    fn alter<T>(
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
    pub(crate) fn first_ahead(&self) -> Option<usize> {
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

    /// No leg is flown, and nothing is left of how one was.
    fn leave(&mut self) {
        self.active = None;
        self.flown = None;
        self.sequence = Sequence::Running;
        self.leaves_hold = false;
        self.goes_missed = false;
        self.joined_inside = false;
        self.joined_direct = false;
        self.off_route_hold = None;
    }

    fn set_sequence(&mut self, sequence: Sequence) {
        self.sequence = sequence;
        self.plan_again();
    }

    /// Another leg can follow from now on.
    fn plan_again(&mut self) {
        if let Some(flown) = &mut self.flown {
            flown.plan_again();
        }
    }

    /// Flies the leg at `place` as the plan has it, or none where the plan has none.
    fn fly(&mut self, place: usize, here: Option<LatLon>) {
        self.leave();
        let legs = self.plan.legs();
        let before = place.checked_sub(1).and_then(|before| legs.get(before));
        self.active = legs.get(place).map(PlanLeg::as_flown).map(|leg| {
            let origin = before.filter(|leg| leg.known_end().is_some());
            let from_leg = origin.map(PlanLeg::id);
            let from_ident = origin.and_then(PlanLeg::ends_at).map(|point| point.ident);
            let (from, from_leg, from_ident) = match leg.leg().path() {
                Path::Track | Path::Arc { .. } => {
                    let from = origin.and_then(PlanLeg::known_end).or(here);
                    (from, from_leg, from_ident)
                }
                // Its line follows from its own course and end. Inside a procedure it leads on from the point
                // before all the same, but not from the airport to which vectors to final were loaded, nor
                // from the missed approach of the approach before.
                Path::Course { .. }
                    if before.is_some_and(|before| {
                        before.part() == leg.part() && (leg.is_missed() || !before.is_missed())
                    }) =>
                {
                    (None, from_leg, from_ident)
                }
                Path::Direct => (here, None, None),
                _ => (None, None, None),
            };
            ActiveLeg {
                leg,
                from,
                from_leg,
                from_ident,
                direct: None,
            }
        });
    }
}
