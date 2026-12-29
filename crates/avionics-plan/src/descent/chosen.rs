// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the crew chooses for the path down.

use super::super::leg::PlanLeg;
use super::super::navigation::Navigation;
use super::super::numbers::LegId;
use super::{Aircraft, DescentPath, NoDescent, angle_deg, feet_per_nm_at, ways};

/// The angle of the crew for the path to one crossing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Chosen {
    /// The leg at whose end the crossing is.
    pub(super) leg: LegId,
    /// Degrees below the horizon.
    pub(super) angle_deg: f64,
    /// Those before it are passed over.
    pub(super) is_direct: bool,
}

/// Why the crew cannot have a path as it wants. The words are the deck's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DescentRefusal {
    /// No crossing at the end of this leg is ahead.
    NoCrossing,
    /// The angle or the rate does not lead down, or is none.
    NotDown,
    /// It would be steeper than any path may be.
    TooSteep,
    /// There is no path now.
    NoPath(NoDescent),
}

impl DescentPath {
    /// Gives the path to the crossing at the end of `leg` this angle, degrees below the horizon.
    /// What was chosen for another one is forgotten, and a descent to that at once ends.
    ///
    /// # Errors
    ///
    /// It is no angle that leads down, or a steeper one than the rules allow.
    pub fn choose_angle(&mut self, leg: LegId, angle_deg: f64) -> Result<(), DescentRefusal> {
        // No figure at all is refused as well.
        if !(angle_deg > 0.0 && angle_deg < 90.0) {
            return Err(DescentRefusal::NotDown);
        }
        if angle_deg > self.rules.steepest_deg {
            return Err(DescentRefusal::TooSteep);
        }
        let is_direct = self.is_direct_to(leg);
        self.chosen = Some(Chosen {
            leg,
            angle_deg,
            is_direct,
        });
        Ok(())
    }

    /// The same by the rate of descent that keeps to the path at a speed over the ground.
    ///
    /// # Errors
    ///
    /// The rate is greater than the rules allow, the two give no angle, or one that is refused.
    pub fn choose_rate(
        &mut self,
        leg: LegId,
        fpm: f64,
        ground_kt: f64,
    ) -> Result<(), DescentRefusal> {
        if fpm > self.rules.fastest_fpm {
            return Err(DescentRefusal::TooSteep);
        }
        if ground_kt <= 0.0 {
            return Err(DescentRefusal::NotDown);
        }
        self.choose_angle(leg, angle_deg(feet_per_nm_at(fpm, ground_kt), 1.0))
    }

    /// Goes down at once, from where the aircraft is to the crossing at the end of `leg`. The path
    /// is spread over the whole way along the plan, and the crossings before it are passed over.
    ///
    /// # Errors
    ///
    /// No crossing is ahead there, the aircraft is not above it or too high to come down to it,
    /// or there is no path now.
    pub fn fly_direct<const LEGS: usize>(
        &mut self,
        leg: LegId,
        flown: &Navigation<LEGS>,
        aircraft: &Aircraft,
        wanted: impl Fn(&PlanLeg) -> Option<f64>,
    ) -> Result<(), DescentRefusal> {
        // Whatever stands before it does not count for it.
        let mut path = *self;
        path.chosen = Some(Chosen {
            leg,
            angle_deg: self.rules.usual_deg,
            is_direct: true,
        });
        let profile = path.profile(flown, wanted);
        let at = aircraft.place();
        let mut ahead = ways(flown, at, &profile).map_err(DescentRefusal::NoPath)?;
        let ahead = ahead.find(|ahead| ahead.crossing.leg == leg);
        let ahead = ahead.ok_or(DescentRefusal::NoCrossing)?;
        let why = |why| Err(DescentRefusal::NoPath(why));
        if let Some(gap) = ahead.gap {
            return why(NoDescent::Gap(gap));
        }
        if at.is_none() {
            return why(NoDescent::NoPlace);
        }
        let Some(altitude_ft) = aircraft.altitude_ft.filter(|ft| ft.is_finite()) else {
            return why(NoDescent::NoAltitude);
        };
        let above_ft = altitude_ft - ahead.crossing.ft;
        if above_ft > ahead.nm * self.steepest(aircraft) {
            return Err(DescentRefusal::TooSteep);
        }
        path.choose_angle(leg, angle_deg(above_ft, ahead.nm))?;
        // It begins where the aircraft is.
        path.begun = Some(leg);
        *self = path;
        Ok(())
    }

    /// Forgets what the crew has chosen: every path has its usual angle again, and none is passed
    /// over.
    pub const fn forget(&mut self) {
        self.chosen = None;
    }

    /// The crew goes down to this one at once.
    pub(super) fn is_direct_to(&self, leg: LegId) -> bool {
        let direct = self.chosen.filter(|chosen| chosen.is_direct);
        direct.is_some_and(|chosen| chosen.leg == leg)
    }

    /// Forgets what was chosen for a crossing that is not ahead any more.
    pub(super) fn drop_chosen<const LEGS: usize>(
        &mut self,
        flown: &Navigation<LEGS>,
        wanted: impl Fn(&PlanLeg) -> Option<f64>,
    ) {
        let is_ahead = |chosen: &Chosen| {
            let active = flown.active();
            if let Some(active) = active.filter(|active| active.leg().id() == chosen.leg) {
                return wanted(active.leg());
            }
            let place = flown.plan().place_of(chosen.leg)?;
            // Before a leg is flown all of them are.
            let is_later = active.is_none() || flown.active_place()? < place;
            wanted(flown.plan().legs().get(place).filter(|_| is_later)?)
        };
        self.chosen = self.chosen.filter(|chosen| is_ahead(chosen).is_some());
    }
}
