// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Direct-to matching and cancellation helpers.

use avionics_base::earth::LatLon;
use avionics_base::navdata::NavPoint;

use super::{Direct, Here, Navigation};
use crate::leg::{Part, PlanLeg};
use crate::refusal::PlanRefusal;

impl<const LEGS: usize> Navigation<LEGS> {
    pub(super) fn decide_direct<'a>(
        &self,
        point: &'a NavPoint,
        direct: Direct,
        here: &Here,
    ) -> Result<(Option<usize>, &'a NavPoint, Direct), PlanRefusal> {
        if !point.at.is_on_earth() {
            return Err(PlanRefusal::NotSound);
        }
        check_direct(&direct, here)?;
        match self.place_ending_at(point) {
            Some(place) if !self.plan.is_locked() => Ok((Some(place), point, direct)),
            _ if self.numbers.has(1) => Ok((None, point, direct)),
            _ => Err(PlanRefusal::NoNumber),
        }
    }

    /// The place of a leg that ends at `point`: the active one or the first ahead, else the first
    /// of all.
    fn place_ending_at(&self, point: &NavPoint) -> Option<usize> {
        let ends_there = |leg: &PlanLeg| {
            let end = leg.ends_at();
            end.is_some_and(|end| end.ident == point.ident && end.at == point.at)
        };
        let now = self.active_place();
        let legs = self.plan.legs();
        let ahead = legs.iter().skip(now.unwrap_or(0)).position(ends_there);
        let ahead = ahead.map(|place| place.saturating_add(now.unwrap_or(0)));
        ahead.or_else(|| legs.iter().position(ends_there))
    }

    pub(super) fn decide_cancel(&self, here: Here) -> Result<Option<usize>, PlanRefusal> {
        let active = self.active.as_ref();
        let active = active.filter(|active| active.direct.is_some());
        active.ok_or(PlanRefusal::NoDirect)?;
        self.check_found()?;
        if !self.plan.ends_are_bound() && !self.plan.has_way() {
            return Ok(None);
        }
        let now = self.active_place();
        let nearest = here.at.and_then(|at| self.nearest(at, now));
        let place = nearest.or(now).or_else(|| {
            let mut legs = self.plan.legs().iter();
            legs.position(|leg| leg.part() != Part::Origin)
        });
        Ok(place)
    }

    /// The place of the leg that is closest to `at`, when the one at `now` is flown to. An arc
    /// counts as the straight line between its ends.
    fn nearest(&self, at: LatLon, now: Option<usize>) -> Option<usize> {
        let legs = self.plan.legs();
        let landing = self.plan.to_landing().end;
        let is_missed = now
            .and_then(|now| legs.get(now))
            .is_some_and(PlanLeg::is_missed);
        let end = if is_missed { legs.len() } else { landing };
        let pairs = legs.iter().zip(legs.iter().enumerate().skip(1)).take(end);
        let away = pairs.filter_map(|(before, (place, leg))| {
            let (from, to) = (before.known_end()?, leg.known_end()?);
            // One that stays before another approach lies before the landing.
            let is_flown = place < end && !leg.is_hold() && (is_missed || !leg.is_missed());
            is_flown.then(|| (place, away_nm(at, [from, to])))
        });
        let nearest = away.min_by(|(_, a), (_, b)| a.total_cmp(b));
        nearest.map(|(place, _)| place)
    }
}

pub(super) fn check_direct(direct: &Direct, here: &Here) -> Result<(), PlanRefusal> {
    let is_course = direct.course_deg.is_none_or(f64::is_finite);
    let is_before = direct.before_nm.is_finite() && direct.before_nm >= 0.0;
    if !is_course || !is_before || !direct.altitude.is_sound() {
        return Err(PlanRefusal::NotSound);
    }
    here.at.map(drop).ok_or(PlanRefusal::NoPosition)
}

/// How far `at` is from the line between two places, nautical miles.
fn away_nm(at: LatLon, [from, to]: [LatLon; 2]) -> f64 {
    let place = at.about(from, from.course_deg(to));
    if place.along_nm <= 0.0 {
        at.distance_nm(from)
    } else if place.along_nm >= from.distance_nm(to) {
        at.distance_nm(to)
    } else {
        place.across_nm.abs()
    }
}
