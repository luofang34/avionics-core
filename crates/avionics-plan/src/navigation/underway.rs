// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The aircraft on the line of the active leg, and the change to the next leg.

use avionics_base::earth::{LatLon, wrap_180};
use avionics_base::legs::{Begin, End, Flown, Moving, Pair, Path, Side, Steer};
use avionics_base::navdata::FixRole;

use super::{ActiveLeg, Navigation, PlanOutcome};
use crate::figures::Before;
use crate::leg::{Part, PlanLeg};

/// A leg shorter than this has no course of its own, nautical miles.
const NO_LENGTH_NM: f64 = 0.01;

/// Whether the plan goes on by itself at the end of the active leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(super) enum Sequence {
    /// It does.
    #[default]
    Running,
    /// The crew has stopped it. The leg is flown on beyond its end.
    Stopped,
    /// It has come to the missed approach point.
    AtMissedPoint,
}

/// What the plan waits for before it goes on to the next leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Waits {
    /// The crew, who has stopped it.
    Stopped,
    /// The crew, at the missed approach point.
    AtMissedPoint,
    /// The crew, who leaves the hold, or the altitude at which the hold ends.
    Holding,
    /// The altitude that ends the leg, or the crew, who can end it before.
    ForAltitude,
    /// The crew, who alone ends the leg, or a line of the next leg that this one does not meet.
    ForCrew,
}

/// How the aircraft lies to the line of the active leg.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guidance {
    /// The true course the crew is shown and is to steer, degrees. In the turn from one leg to
    /// the next it is that of the leg it leads onto, and on a leg without a line its heading.
    pub shown_deg: f64,
    /// The true course of the line where the aircraft is, degrees: on an arc its tangent.
    pub course_deg: f64,
    /// How far it is to the right of the line, nautical miles. None on a leg without a line,
    /// along which the wind may carry it.
    pub across_nm: Option<f64>,
    /// The side to turn to while the turn onto a heading is flown.
    pub turn: Option<Side>,
    /// What is left of the line, nautical miles. Below nothing beyond its end. On a leg without a
    /// length it is the distance to its point, on both sides of that.
    pub to_go_nm: f64,
    /// The end of the leg lies ahead. False beyond it, and on a leg that leads away from its fix.
    pub is_to: bool,
}

impl ActiveLeg {
    /// How its line is come to: at its beginning, wherever the aircraft is. None where that is
    /// not known before it is flown.
    fn beginning(&self) -> Option<Begin> {
        let from = self.from?;
        let has_line = from.distance_nm(self.leg.known_end()?) >= NO_LENGTH_NM;
        let course_deg = self.leg.figures(Before::Place(from)).course_deg?;
        has_line.then(|| Begin {
            fix: Some(from),
            ..Begin::from(from, course_deg)
        })
    }
}

impl<const LEGS: usize> Navigation<LEGS> {
    /// Follows the aircraft along the active leg, and goes on to the next where that one is over.
    /// To be called at every step while it is known where the aircraft is. Without a position
    /// nothing is over.
    pub fn step(&mut self, moving: &Moving) -> PlanOutcome {
        let was_id = self.active.as_ref().map(|active| active.leg.id());
        let was = (was_id, self.sequence, self.waits());
        // A leg can be shorter than the turn onto it, so that several are over in one step.
        for _ in 0..LEGS {
            let begin = self.over(moving);
            // Farther from the point than an aircraft that flies over it: no crossing was seen, as when the
            // satellites were lost before it. The crew has chosen what comes behind it, and is not held up
            // unless it has stopped the plan since.
            let goes_on = self.goes_missed && self.sequence == Sequence::Running;
            if begin.is_none() && goes_on && self.is_beyond_missed_point(moving.at) {
                let Some(next) = self.next_place() else { break };
                self.fly(next, Some(moving.at));
                continue;
            }
            let Some(begin) = begin else { break };
            if self.is_at_missed_point() && !self.goes_missed {
                self.sequence = Sequence::AtMissedPoint;
            }
            let next = self.next_place();
            let Some(next) = next.filter(|_| self.sequence == Sequence::Running) else {
                if self.sequence == Sequence::Running
                    && let Some(hold) = self.off_route_hold.take()
                {
                    self.fly_off_route_hold(hold, moving.at);
                    self.take_up(&begin, moving);
                    continue;
                }
                break;
            };
            let (goes_missed, joined_inside) = (self.goes_missed, self.joined_inside);
            let joined_direct = self.joined_direct;
            self.fly(next, Some(moving.at));
            self.goes_missed = goes_missed && self.has_missed_ahead();
            self.joined_inside = joined_inside && self.is_on_approach();
            self.joined_direct = joined_direct;
            self.take_up(&begin, moving);
        }
        let now_id = self.active.as_ref().map(|active| active.leg.id());
        let active_changed = was.0 != now_id;
        if active_changed || (was.1, was.2) != (self.sequence, self.waits()) {
            self.revision = self.revision.next();
        }
        PlanOutcome {
            plan_changed: false,
            active_changed,
        }
    }

    /// The line of the active leg and the place of the aircraft on it. None before the first step
    /// on that leg, and where there is no way along it.
    #[must_use]
    pub const fn flown(&self) -> Option<&Flown> {
        self.flown.as_ref()
    }

    /// How an aircraft at `here` lies to the line of the active leg. None without such a line:
    /// see [`Self::flown`].
    #[must_use]
    pub fn guidance(&self, here: LatLon) -> Option<Guidance> {
        let (leg, flown) = (&self.active.as_ref()?.leg, self.flown.as_ref()?);
        let to_go_nm = flown.to_go_nm(here);
        let leads_away = leg.point().is_some() && leg.ends_at().is_none();
        let is_to = to_go_nm > 0.0 && !leads_away;
        Some(match flown.steer(leg.leg(), here) {
            Some(Steer::Along(line)) => Guidance {
                shown_deg: flown.shown_deg(here)?,
                course_deg: line.course_deg,
                across_nm: Some(line.across_nm),
                turn: None,
                to_go_nm,
                is_to,
            },
            Some(Steer::Heading { deg, turn }) => Guidance {
                shown_deg: deg,
                course_deg: deg,
                across_nm: None,
                turn,
                to_go_nm,
                is_to,
            },
            // A leg without a length goes straight on as it was come to.
            None => {
                let course_deg = flown.row().next.course_deg;
                let end = leg.known_end()?;
                Guidance {
                    shown_deg: course_deg,
                    course_deg,
                    across_nm: Some(here.about(end, course_deg).across_nm),
                    turn: None,
                    to_go_nm: here.distance_nm(end),
                    is_to: wrap_180(here.course_deg(end) - course_deg).abs() <= 90.0,
                }
            }
        })
    }

    /// What the plan waits for. None while it goes on by itself, and when no leg is active.
    #[must_use]
    pub fn waits(&self) -> Option<Waits> {
        match self.sequence {
            Sequence::Stopped => return Some(Waits::Stopped),
            // While the line is drawn again it is not known whether the point is still behind.
            Sequence::AtMissedPoint if self.flown.is_some() => return Some(Waits::AtMissedPoint),
            Sequence::AtMissedPoint | Sequence::Running => {}
        }
        let (leg, flown) = (&self.active.as_ref()?.leg, self.flown.as_ref()?);
        match leg.leg().end() {
            // Published to be flown round once.
            End::Fix if leg.is_hold() => None,
            _ if leg.is_hold() => {
                let stays = flown.is_holding() && !flown.is_leaving();
                stays.then_some(Waits::Holding)
            }
            End::Altitude(_) => Some(Waits::ForAltitude),
            _ => flown.waits_for_crew(leg.leg()).then_some(Waits::ForCrew),
        }
    }

    /// The leg that is flown ends at the missed approach point of the plan, where that always waits.
    pub(super) fn is_at_missed_point(&self) -> bool {
        let active = self.active.as_ref();
        active.is_some_and(|active| active.leg.role() == FixRole::MissedApproachPoint)
            && self.active_place().is_some()
    }

    /// The missed approach point to which the active leg leads lies behind `here`. A leg with a course
    /// of its own leads back to its point from there, so that its line does not tell.
    pub(super) fn is_beyond_missed_point(&self, here: LatLon) -> bool {
        let Some(active) = self.active.as_ref().filter(|_| self.is_at_missed_point()) else {
            return false;
        };
        match (active.leg.leg().path(), active.leg.known_end()) {
            (Path::Course { deg, .. }, Some(end)) => here.about(end, *deg).along_nm > 0.0,
            _ => self
                .guidance(here)
                .is_some_and(|guidance| guidance.to_go_nm < 0.0),
        }
    }

    /// Whether the crew has chosen the missed approach, which is still ahead: the plan does not
    /// wait at its point.
    #[must_use]
    pub const fn goes_missed(&self) -> bool {
        self.goes_missed
    }

    /// An approach is flown, and its missed approach is still ahead.
    pub(super) fn has_missed_ahead(&self) -> bool {
        let Some(place) = self.active_place() else {
            return false;
        };
        let legs = self.plan.legs().get(place..).unwrap_or_default();
        let is_flown = |leg: &PlanLeg| leg.part() == Part::Approach && !leg.is_missed();
        legs.first().is_some_and(is_flown) && legs.iter().any(PlanLeg::is_missed)
    }

    /// Goes on along the active leg. How the next one is come to, once this one is over.
    fn over(&mut self, moving: &Moving) -> Option<Begin> {
        if self.flown.is_none() {
            let begin = self.active.as_ref()?.beginning();
            self.take_up(&begin.unwrap_or_else(|| moving.here()), moving);
            if let Some(flown) = &mut self.flown {
                flown.entered_at(moving.at);
            }
            // The leg has changed, and its new line may lead to the missed approach point again.
            let guidance = self.guidance(moving.at);
            let leads_there = guidance.is_some_and(|guidance| guidance.is_to);
            if self.sequence == Sequence::AtMissedPoint && leads_there {
                self.sequence = Sequence::Running;
            }
        }
        let next = self.goes_on_to();
        let leg = self.active.as_ref()?.leg.leg();
        let pair = Pair {
            leg,
            next: next.as_ref().map(PlanLeg::leg),
        };
        let flown = self.flown.as_mut()?;
        if self.leaves_hold {
            self.leaves_hold = false;
            // Without room for the turn inbound the hold is left at the end of the round.
            flown.leave_hold(leg, moving).ok()?;
        }
        flown.keep_holding(self.sequence == Sequence::Stopped);
        flown.step(pair, moving).ok()?
    }

    /// Takes up the active leg by `begin`. A leg along which there is no way is not flown.
    fn take_up(&mut self, begin: &Begin, moving: &Moving) {
        let next = self.goes_on_to();
        self.flown = self.active.as_ref().and_then(|active| {
            let pair = Pair {
                leg: active.leg.leg(),
                next: next.as_ref().map(PlanLeg::leg),
            };
            Flown::take_up(pair, begin, &moving.pace).ok()?
        });
    }

    /// The leg the line leads into behind the active one, as it is flown.
    pub(super) fn goes_on_to(&self) -> Option<PlanLeg> {
        if self.sequence != Sequence::Running {
            return None;
        }
        if let Some(hold) = &self.off_route_hold {
            return Some(hold.as_flown());
        }
        if self.is_at_missed_point() {
            return None;
        }
        let next = self.plan.legs().get(self.next_place()?)?;
        Some(next.as_flown())
    }
}
