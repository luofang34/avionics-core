// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Points that are put on the way of a plan while it is flown.

use avionics_base::legs::Path;

use super::{ActiveLeg, Direct, Here, Navigation};
use crate::altitude::CrewAltitude;
use crate::leg::PlanLeg;
use crate::numbers::LegId;
use crate::plan::{Along, WayBack};
use crate::refusal::PlanRefusal;

impl<const LEGS: usize> Navigation<LEGS> {
    pub(super) fn decide_along(
        &self,
        of: LegId,
        nm: f64,
        here: &Here,
    ) -> Result<Along, PlanRefusal> {
        let is_on_active = self.active_place() == Some(self.plan.lies_on(of, nm)?);
        let active = self.active.as_ref().filter(|_| is_on_active);
        // Its line does not come from the point before it when it was flown direct to.
        let begins = self
            .plan
            .place_of(of)
            .and_then(|of| self.plan.legs().get(of));
        let begins = begins.and_then(PlanLeg::known_end);
        if nm > 0.0 && active.is_some_and(|active| active.from != begins) {
            return Err(PlanRefusal::NotOnWay);
        }
        let left = active.map(|active| self.way_left(active, here).ok_or(PlanRefusal::NotOnWay));
        self.plan.along(of, nm, left.transpose()?, &self.numbers)
    }

    /// The way back from the end of the active leg to where the aircraft is, or to where the leg
    /// begins while that is not known.
    fn way_left(&self, active: &ActiveLeg, here: &Here) -> Option<WayBack> {
        let end = active.leg.known_end()?;
        let begin = active.from.or(here.at);
        let line = match *active.leg.leg().path() {
            Path::Track | Path::Direct => WayBack::between(begin?, end),
            Path::Course { deg, .. } => WayBack::on_course(deg, begin?.distance_nm(end)),
            _ => return None,
        };
        let to_go = here.at.map(|at| {
            let guidance = self.guidance(at);
            guidance.map_or_else(|| at.distance_nm(end), |guidance| guidance.to_go_nm)
        });
        Some(WayBack {
            nm: to_go.unwrap_or(line.nm),
            ..line
        })
    }

    /// Puts it in, and says whether that was done. On the active leg the way to it is flown first.
    pub(super) fn insert_along(&mut self, along: Along, here: Here) -> bool {
        let place = along.slot.place();
        let active = self.active.clone();
        let active = active.filter(|_| self.active_place() == Some(place));
        let filled = self.alter(here, |plan, numbers| plan.fill_along(along, numbers));
        if filled.is_err() {
            return false;
        }
        let new = self.plan.legs().get(place).cloned();
        if let Some((active, new)) = active.zip(new) {
            let altitude = active.direct.map(|direct| direct.altitude);
            if let Some(altitude) = altitude.filter(|it| *it != CrewAltitude::Published) {
                let behind = place.saturating_add(1);
                self.plan.put_altitude(behind, altitude);
            }
            let direct = active.direct.map(|direct| Direct {
                course_deg: direct.course_deg,
                ..Direct::STRAIGHT
            });
            self.active = Some(ActiveLeg {
                leg: new.flown(direct),
                direct,
                ..active
            });
            self.flown = None;
        }
        true
    }
}
