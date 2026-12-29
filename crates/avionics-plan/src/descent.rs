// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The way down along a plan: to which altitude, how steeply, and how the aircraft lies to it.
//!
//! A path leads down to each altitude at which the end of a leg is to be crossed. Which these are
//! the deck says with a function that is asked for each leg; in a missed approach and at the
//! beginning of the plan there are none. The path has a usual angle, or that of the crew. Where
//! the crossing before is too near for it, the path is the line between the two, up to the
//! steepest angle. That stays so when the crossing before is passed. Else nothing that is behind
//! counts, nor what the crew leaves out by flying direct to a later point.
//!
//! Altitudes are those that the altimeter shows. The way is that along the legs; a corner that is
//! still ahead counts as if it was flown to its point, which is a little longer than the turn.
//!
//! Not here: whether the aircraft is near enough to its course to be led down, and when the path
//! of an approach takes the place of this one. Both are for the deck to say.

mod chosen;
mod profile;
#[cfg(test)]
mod tests;

use avionics_base::earth::{FEET_PER_NM, LatLon};
use avionics_base::legs::Path;
use libm::{atan, tan};

use super::leg::PlanLeg;
use super::navigation::{Here, Navigation, Waits};
use super::numbers::LegId;

use chosen::Chosen;
pub use chosen::DescentRefusal;
pub use profile::{AtEnd, Crossing, Profile, Unfit};

/// What a deck allows of a path. All of it comes from its data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DescentRules {
    /// The angle of a path for which the crew has chosen none, degrees below the horizon.
    pub usual_deg: f64,
    /// No path is steeper, degrees below the horizon.
    pub steepest_deg: f64,
    /// The aircraft comes down no faster, feet per minute. A crossing for which it had to is out of
    /// reach, though its path may be flown at a lower speed.
    pub fastest_fpm: f64,
    /// Farther than this above the steepest path, feet, the aircraft cannot come down to the
    /// crossing any more. Once that is so it can again only on that path. It keeps the last bit
    /// before a crossing from being too steep for a few feet.
    pub above_steepest_ft: f64,
    /// A descent that has begun counts as not begun when its top lies ahead by more than this
    /// again, seconds.
    pub begins_again_s: f64,
}

/// What is known of the aircraft in one step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Aircraft {
    /// Where it is.
    pub at: Option<LatLon>,
    /// What its altimeter shows, feet.
    pub altitude_ft: Option<f64>,
    /// How fast it is over the ground, knots.
    pub ground_kt: Option<f64>,
}

/// How the aircraft lies to the path that it is to follow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Descent {
    /// Where the path leads.
    pub crossing: Crossing,
    /// The one behind it, to which another path leads.
    pub next: Option<Crossing>,
    /// The crew has chosen to go down to it at once, whatever lies before.
    pub is_direct: bool,
    /// The way that is left to the crossing, nautical miles.
    pub to_go_nm: f64,
    /// The time that is left to it, seconds. None while the speed over the ground is not known.
    pub to_go_s: Option<f64>,
    /// The way to where the path begins for an aircraft that keeps its altitude, nautical miles.
    /// Below nothing where it is above the path.
    pub top_nm: f64,
    /// The time to there, seconds. None while the speed over the ground is not known.
    pub top_s: Option<f64>,
    /// The aircraft has come to the path. That stays so until the path lies well ahead again, and
    /// while its speed over the ground is not known.
    pub has_begun: bool,
    /// How far the aircraft is above the crossing, feet. Below nothing where it is lower.
    pub above_crossing_ft: f64,
    /// How far the aircraft is above the path, feet. The path is drawn on upward beyond its top, so
    /// that this is below nothing before the top, and nothing at it.
    pub above_path_ft: f64,
    /// The rate of descent that keeps to the path, feet per minute. Before the top it is that of
    /// the path all the same.
    pub path_fpm: Option<f64>,
    /// The rate of descent that leads from here to the crossing, feet per minute: nothing for an
    /// aircraft that is lower. None in the last second before it.
    pub needed_fpm: Option<f64>,
    /// The last crossing before this one that cannot be reached any more, and was left for it.
    pub unable: Option<LegId>,
}

/// Why there is no path to follow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NoDescent {
    /// No leg is flown, or none of the plan has an altitude that can be flown.
    NoCrossing,
    /// Every one with such an altitude is behind.
    Passed,
    /// The plan does not go on by itself.
    Suspended,
    /// Nobody knows how long the way along this leg is, which lies before the crossing.
    Gap(LegId),
    /// It is not known where the aircraft is.
    NoPlace,
    /// It is not known how high the aircraft is.
    NoAltitude,
    /// The aircraft is too high to come down to this one, and to none behind it a way is known.
    Unable(Crossing),
}

/// The path down that is followed, with what the crew has chosen for it. It is small, and a copy
/// of it can try what a command would do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DescentPath {
    rules: DescentRules,
    /// What the crew has chosen for one crossing.
    chosen: Option<Chosen>,
    /// The crossing whose path the aircraft has come to.
    begun: Option<LegId>,
    /// The last crossing that could not be reached any more.
    unable: Option<LegId>,
}

/// A crossing that is ahead, and the way to it.
#[derive(Debug, Clone, Copy)]
struct Ahead {
    crossing: Crossing,
    nm: f64,
    /// The first leg on the way whose length nobody knows.
    gap: Option<LegId>,
}

/// Feet down for each nautical mile along a path of this angle.
fn feet_per_nm(angle_deg: f64) -> f64 {
    tan(angle_deg.to_radians()) * FEET_PER_NM
}

/// The angle of a path that goes down so many feet in so many nautical miles, degrees.
fn angle_deg(feet: f64, nm: f64) -> f64 {
    atan(feet / (nm * FEET_PER_NM)).to_degrees()
}

/// The feet down for each nautical mile that this rate gives at this speed over the ground.
fn feet_per_nm_at(fpm: f64, ground_kt: f64) -> f64 {
    fpm * 60.0 / ground_kt
}

impl Aircraft {
    /// Where it is, if that is a place at all.
    fn place(&self) -> Option<LatLon> {
        let is_place = |at: &LatLon| at.lat_deg.is_finite() && at.lon_deg.is_finite();
        self.at.filter(is_place)
    }

    /// Over the ground, where it moves at all.
    fn moves_kt(&self) -> Option<f64> {
        self.ground_kt.filter(|kt| kt.is_finite() && *kt > 0.0)
    }

    fn seconds(&self, nm: f64) -> Option<f64> {
        Some(nm / self.moves_kt()? * 3_600.0)
    }
}

impl DescentPath {
    /// Nothing is chosen yet.
    #[must_use]
    pub const fn new(rules: DescentRules) -> Self {
        Self {
            rules,
            chosen: None,
            begun: None,
            unable: None,
        }
    }

    /// How the aircraft lies to the path in this step. `wanted` says at which altitude the end of
    /// a leg is to be crossed, feet.
    ///
    /// What the crew has chosen for a crossing goes with it: once that is behind, or not in the
    /// plan any more, or without an altitude.
    ///
    /// # Errors
    ///
    /// There is no path to follow now, and why.
    pub fn step<const LEGS: usize>(
        &mut self,
        flown: &Navigation<LEGS>,
        aircraft: &Aircraft,
        wanted: impl Fn(&PlanLeg) -> Option<f64>,
    ) -> Result<Descent, NoDescent> {
        self.drop_chosen(flown, &wanted);
        let descent = self.look(flown, aircraft, &wanted);
        let begun = descent.as_ref().ok().filter(|descent| descent.has_begun);
        let begun = begun.map(|descent| descent.crossing.leg);
        (self.begun, self.unable) = match &descent {
            Ok(descent) => (begun, descent.unable),
            Err(NoDescent::Unable(crossing)) => (None, Some(crossing.leg)),
            Err(NoDescent::NoCrossing | NoDescent::Passed) => (None, None),
            // Nothing else is known, as while the place is lost for a moment.
            Err(_) => (self.begun, self.unable),
        };
        descent
    }

    fn look<const LEGS: usize>(
        &self,
        flown: &Navigation<LEGS>,
        aircraft: &Aircraft,
        wanted: impl Fn(&PlanLeg) -> Option<f64>,
    ) -> Result<Descent, NoDescent> {
        let profile = self.profile(flown, wanted);
        let mut unable = None;
        let mut found: Option<Descent> = None;
        let at = aircraft.place();
        for it in ways(flown, at, &profile)? {
            if let Some(found) = found {
                let next = Some(it.crossing);
                return Ok(Descent { next, ..found });
            }
            if let Some(leg) = it.gap {
                let why = unable.map_or(NoDescent::Gap(leg), NoDescent::Unable);
                return Err(why);
            }
            at.ok_or(NoDescent::NoPlace)?;
            let altitude_ft = aircraft.altitude_ft.filter(|ft| ft.is_finite());
            let above_ft = altitude_ft.ok_or(NoDescent::NoAltitude)? - it.crossing.ft;
            if self.can_reach(flown, &it, above_ft, aircraft) {
                found = Some(Descent {
                    unable: unable.map(|crossing: Crossing| crossing.leg),
                    is_direct: self.is_direct_to(it.crossing.leg),
                    ..self.lies(it.crossing, it.nm, above_ft, aircraft)
                });
            } else {
                unable = Some(it.crossing);
            }
        }
        let had_one = || profile.ends().any(|end| end.crossing().is_some());
        found.ok_or_else(|| match unable {
            Some(crossing) => NoDescent::Unable(crossing),
            None if had_one() => NoDescent::Passed,
            None => NoDescent::NoCrossing,
        })
    }

    /// Whether the aircraft can still come down to a crossing, `above_ft` above it.
    fn can_reach<const LEGS: usize>(
        &self,
        flown: &Navigation<LEGS>,
        ahead: &Ahead,
        above_ft: f64,
        aircraft: &Aircraft,
    ) -> bool {
        // Those that lie before the last of them could not be reached either.
        let was_unable = self.unable.is_some_and(|unable| {
            let place = |leg| flown.plan().place_of(leg);
            let places = place(ahead.crossing.leg).zip(place(unable));
            unable == ahead.crossing.leg || places.is_some_and(|(one, last)| one < last)
        });
        let more_ft = if was_unable {
            0.0
        } else {
            self.rules.above_steepest_ft
        };
        above_ft <= ahead.nm * self.steepest(aircraft) + more_ft
    }

    /// The steepest way down at the present speed, feet for each nautical mile.
    fn steepest(&self, aircraft: &Aircraft) -> f64 {
        let by_angle = feet_per_nm(self.rules.steepest_deg);
        let by_rate = aircraft
            .moves_kt()
            .map(|kt| feet_per_nm_at(self.rules.fastest_fpm, kt));
        by_rate.map_or(by_angle, |by_rate| by_rate.min(by_angle))
    }

    /// How an aircraft `above_ft` above a crossing and `nm` before it lies to the path there.
    fn lies(&self, crossing: Crossing, nm: f64, above_ft: f64, aircraft: &Aircraft) -> Descent {
        let slope = feet_per_nm(crossing.angle_deg);
        let top_nm = nm - above_ft.max(0.0) / slope;
        let top_s = aircraft.seconds(top_nm);
        let is_far = top_s.is_some_and(|top_s| top_s > self.rules.begins_again_s);
        let had_begun = self.begun == Some(crossing.leg) && !is_far;
        let to_go_s = aircraft.seconds(nm);
        Descent {
            crossing,
            next: None,
            is_direct: false,
            to_go_nm: nm,
            to_go_s,
            top_nm,
            top_s,
            has_begun: top_nm <= 0.0 || had_begun,
            above_crossing_ft: above_ft,
            above_path_ft: above_ft - nm * slope,
            path_fpm: aircraft.moves_kt().map(|kt| slope * kt / 60.0),
            needed_fpm: to_go_s
                .filter(|seconds| *seconds >= 1.0)
                .map(|seconds| above_ft.max(0.0) * 60.0 / seconds),
            unable: None,
        }
    }
}

/// The path can go down along this leg, if its length is known. Nobody knows how often a hold is flown
/// round or how far a reversal goes out.
fn has_way(leg: &PlanLeg) -> bool {
    !matches!(leg.leg().path(), Path::Hold { .. } | Path::Reversal { .. })
}

/// The crossings that are ahead, the nearest first, and the way to each. The length of the way
/// means nothing while it is not known where the aircraft is.
fn ways<'a, const LEGS: usize>(
    flown: &'a Navigation<LEGS>,
    at: Option<LatLon>,
    profile: &'a Profile<LEGS>,
) -> Result<impl Iterator<Item = Ahead> + 'a, NoDescent> {
    let active = flown.active().ok_or(NoDescent::NoCrossing)?;
    let has_length = match flown.waits() {
        Some(Waits::Stopped | Waits::AtMissedPoint | Waits::Holding) => {
            return Err(NoDescent::Suspended);
        }
        Some(Waits::ForAltitude | Waits::ForCrew) => false,
        None => has_way(active.leg()),
    };
    let leg = active.leg();
    let line = at.and_then(|at| flown.guidance(at));
    let straight = || flown.to_active(Here { at })?.nm;
    let nm = line.map(|line| line.to_go_nm).or_else(straight);
    let is_known = has_length && (nm.is_some() || (at.is_none() && leg.known_end().is_some()));
    let first = Ahead {
        crossing: Crossing::none(leg.id()),
        nm: nm.unwrap_or(0.0),
        gap: (!is_known).then_some(leg.id()),
    };
    // Behind the place where it is to be reached the altitude still counts at the end of the leg.
    let place_nm = first.nm - active.direct().map_or(0.0, |direct| direct.before_nm);
    let crossing_nm = if place_nm > 0.0 { place_nm } else { first.nm };
    // Beyond its end the crossing there is behind.
    let is_there = crossing_nm > 0.0 || at.is_none() || first.gap.is_some();
    let here = profile.active().filter(|_| is_there);
    let here = here.map(|crossing| Ahead {
        crossing,
        nm: crossing_nm,
        ..first
    });
    let ahead = flown.first_ahead();
    let later = ahead.map(|place| profile.from(place)).into_iter();
    let later = later.flatten().scan(first, |way, step| {
        way.nm += step.nm;
        way.gap = way.gap.or(step.gap);
        Some(step.crossing.map(|crossing| Ahead { crossing, ..*way }))
    });
    Ok(here.into_iter().chain(later.flatten()))
}
