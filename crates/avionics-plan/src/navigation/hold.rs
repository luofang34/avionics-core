// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Crew-defined holding commands and active holding pattern queries.

use avionics_base::earth::LatLon;
use avionics_base::legs::Path;
use avionics_base::memory::Ident;
use avionics_base::navdata::{NavPoint, PointKind};

use super::{ActiveLeg, Direct, Here, Navigation};
use crate::hold::{ActiveHold, HoldSpec};
use crate::leg::{Part, PlanLeg};
use crate::numbers::LegId;
use crate::plan::HoldTarget;
use crate::refusal::PlanRefusal;

/// Maximum distance between a requested direct-to-hold point and an active-plan waypoint when
/// matching by identifier without an explicit [`LegId`], nautical miles.
const HOLD_MATCH_NM: f64 = 0.05;

/// Resolved placement for an in-plan direct-to-hold command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DirectHold {
    pub(super) place: usize,
    pub(super) target: HoldTarget,
}

impl<const LEGS: usize> Navigation<LEGS> {
    /// The active holding pattern, if the active leg is a hold.
    #[must_use]
    pub fn active_hold(&self) -> Option<ActiveHold> {
        let active = self.active.as_ref()?;
        let Path::Hold {
            inbound_deg,
            turn,
            length,
        } = *active.leg.leg().path()
        else {
            return None;
        };
        let point = active.leg.ends_at()?;
        let flown = self.flown.as_ref();
        Some(ActiveHold {
            leg_id: active.leg.id(),
            fix: point.at,
            ident: point.ident,
            is_crew_hold: active.leg.is_crew_hold(),
            inbound_true_deg: inbound_deg,
            turn,
            length,
            efc_utc_s: active.leg.efc_utc_s(),
            entry: flown.and_then(|flown| flown.row().round.map(|round| round.entry)),
            is_outbound: flown.is_some_and(|flown| flown.is_holding() && !flown.is_turning_back()),
        })
    }

    pub(super) fn decide_hold_at_leg(
        &self,
        leg: LegId,
        hold: HoldSpec,
    ) -> Result<HoldTarget, PlanRefusal> {
        self.plan.hold_target(leg, &hold, &self.numbers)
    }

    pub(super) fn decide_hold_at_ppos(
        &self,
        hold: HoldSpec,
        given: &Here,
    ) -> Result<HoldSpec, PlanRefusal> {
        if !hold.is_sound() {
            return Err(PlanRefusal::NotSound);
        }
        given.at.ok_or(PlanRefusal::NoPosition)?;
        if !self.numbers.has(1) {
            return Err(PlanRefusal::NoNumber);
        }
        Ok(hold)
    }

    pub(super) fn decide_direct_to_hold(
        &self,
        leg: Option<LegId>,
        point: &NavPoint,
        hold: HoldSpec,
        given: &Here,
    ) -> Result<Option<DirectHold>, PlanRefusal> {
        if !point.at.is_on_earth() || !hold.is_sound() {
            return Err(PlanRefusal::NotSound);
        }
        given.at.ok_or(PlanRefusal::NoPosition)?;
        if let Some(id) = leg {
            self.check_found()?;
            let place = self.plan.place_of(id).ok_or(PlanRefusal::NoSuchLeg)?;
            let target = self.plan.hold_target(id, &hold, &self.numbers)?;
            return Ok(Some(DirectHold { place, target }));
        }
        if !self.plan.is_locked()
            && let Some(place) = self.match_hold_waypoint(point)
        {
            let id = self
                .plan
                .legs()
                .get(place)
                .map(PlanLeg::id)
                .ok_or(PlanRefusal::NoSuchLeg)?;
            let target = self.plan.hold_target(id, &hold, &self.numbers)?;
            return Ok(Some(DirectHold { place, target }));
        }
        if !self.numbers.has(2) {
            return Err(PlanRefusal::NoNumber);
        }
        Ok(None)
    }

    pub(super) fn make_hold_at_leg(
        &mut self,
        target: HoldTarget,
        hold: HoldSpec,
        here: Here,
    ) -> bool {
        self.alter(here, |plan, numbers| {
            plan.apply_crew_hold(target, &hold, numbers)
        })
        .is_ok()
    }

    pub(super) fn make_hold_at_ppos(&mut self, hold: HoldSpec, here: Here) {
        let Some(at) = here.at else { return };
        let Some(id) = self.numbers.next() else {
            return;
        };
        let Ok(ident) = Ident::new("PPOS") else {
            return;
        };
        let point = NavPoint::new(ident, PointKind::User, at);
        let leg = PlanLeg::crew_hold(id, Part::Enroute, point, &hold);
        self.fly_direct(leg, Direct::STRAIGHT, Some(at));
    }

    pub(super) fn make_direct_to_hold(
        &mut self,
        placement: Option<DirectHold>,
        point: &NavPoint,
        hold: HoldSpec,
        here: Here,
    ) -> bool {
        let Some(DirectHold { place, target }) = placement else {
            if let (Some(direct_id), Some(hold_id)) = (self.numbers.next(), self.numbers.next()) {
                let direct_leg = PlanLeg::to(direct_id, Part::Enroute, point.clone());
                let hold_leg = PlanLeg::crew_hold(hold_id, Part::Enroute, point.clone(), &hold);
                self.fly_direct(
                    direct_leg.flown(Some(Direct::STRAIGHT)),
                    Direct::STRAIGHT,
                    here.at,
                );
                self.off_route_hold = Some(hold_leg);
            }
            return false;
        };
        let plan_changed = self
            .alter(here, |plan, numbers| {
                plan.apply_crew_hold(target, &hold, numbers)
            })
            .is_ok();
        if let Some(leg) = self.plan.flown(place, Some(Direct::STRAIGHT)) {
            self.fly_direct(leg, Direct::STRAIGHT, here.at);
            self.joined_inside = self.is_inside_final(place);
            self.joined_direct = true;
        }
        plan_changed
    }

    /// Transitions from an off-route direct-to leg into its attached crew hold leg.
    pub(super) fn fly_off_route_hold(&mut self, hold: PlanLeg, at: LatLon) {
        self.leave();
        self.active = Some(ActiveLeg {
            leg: hold,
            from: Some(at),
            from_leg: None,
            from_ident: None,
            direct: Some(Direct::STRAIGHT),
        });
    }

    /// Finds the active-or-ahead (else first) non-hold waypoint matching `point` by ident and
    /// proximity.
    fn match_hold_waypoint(&self, point: &NavPoint) -> Option<usize> {
        let matches = |leg: &PlanLeg| {
            !leg.is_crew_hold()
                && leg.ends_at().is_some_and(|end| {
                    end.ident == point.ident && end.at.distance_nm(point.at) <= HOLD_MATCH_NM
                })
        };
        let now = self.active_place().unwrap_or(0);
        let legs = self.plan.legs();
        let ahead = legs.iter().skip(now).position(matches);
        ahead
            .map(|place| place.saturating_add(now))
            .or_else(|| legs.iter().position(matches))
    }
}
