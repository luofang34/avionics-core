// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What an autopilot may find around it, each time with the facts that a crew would see there.
//!
//! The facts are written down by hand, from where the aircraft is and what is taken away. The
//! autopilot is asked for none of them.

use std::format;
use std::string::String;
use std::vec::Vec;

use avionics_base::navdata::ApproachGuidance;

use super::super::given;
use super::facts::{Facts, Fitted};
use super::losses::LOSSES;
use crate::inputs::{Given, Inputs};

use super::facts::Down::{self, Ahead, EndsFirst, Free, HasRoom, InScale, Met, Shown};
use super::facts::Fact::{self, *};

/// What is read in a place, and what holds there.
pub(super) struct World {
    place: &'static str,
    loss: &'static str,
    pub(super) inputs: Inputs,
    pub(super) facts: Facts,
}

impl World {
    pub(super) fn name(&self) -> String {
        format!("{} {}", self.place, self.loss)
    }

    pub(super) const fn given(&self) -> Given<'_> {
        Given {
            now: given::NOW,
            inputs: &self.inputs,
        }
    }
}

const EVERYTHING_WORKS: &[Fact] = &[Attitude, Heading, Track, Air, Position, Servos];
/// A plan followed on satellites.
const PLAN: &[Fact] = &[GpsSource, Guided, Near];
/// The satellite course and the localizer of an approach.
const BY_LOCALIZER: &[Fact] = &[GpsSource, Guided, Near, LocalizerAhead];
const BY_GLIDEPATH: &[Fact] = &[GpsSource, Guided, Near, GlidepathAhead];
/// The end of a descent comes before the selected altitude, and that is well below.
const BEFORE: &[Down] = &[Ahead, HasRoom, EndsFirst];
const ABOVE: &[Down] = &[Ahead, Shown, InScale, HasRoom, EndsFirst];
const FOLLOWED: &[Down] = &[Ahead, Shown, InScale, Met, HasRoom, EndsFirst];
const FOLLOWED_FREELY: &[Down] = &[Ahead, Shown, InScale, Met, Free, HasRoom, EndsFirst];

/// On the way to the localizer of an approach, and on that to its runway by satellite.
fn to_localizer() -> Inputs {
    given::to_approach(ApproachGuidance::Ils, true)
}

fn to_glidepath() -> Inputs {
    given::to_approach(ApproachGuidance::Lpv, false)
}

/// A descent that has not begun, and one that is met.
fn before_descent(inputs: Inputs) -> Inputs {
    given::with_descent(inputs, None, 1_500.0)
}

fn on_descent(inputs: Inputs) -> Inputs {
    given::with_descent(inputs, Some(0.0), 1_500.0)
}

/// A name, what is read there and what holds there.
type Place = (&'static str, fn() -> Inputs, &'static [&'static [Fact]]);
/// The same, and what holds for the descent there.
type Descent = (Place, &'static [Down]);

const PLACES: &[Place] = &[
    ("cruise", given::cruise, &[&[GpsSource]]),
    ("course", || given::along_plan(0.0), &[PLAN]),
    (
        "beside course",
        || given::along_plan(8.0),
        &[&[GpsSource, Guided]],
    ),
    ("radial", given::on_radial, &[&[Range, RangeHeard, Near]]),
    (
        "localizer",
        || given::by_localizer(0.0, 0.6),
        &[&[Localizer, Slope, Near]],
    ),
    (
        "radial without a database",
        || given::without_database(given::on_radial()),
        &[&[Range, RangeHeard, Near, NoNavdata]],
    ),
    (
        "localizer without a database",
        || given::without_database(given::by_localizer(0.0, 0.6)),
        &[&[Localizer, Slope, Near, NoNavdata]],
    ),
    (
        "beside localizer",
        || given::by_localizer(4.0, 0.6),
        &[&[Localizer, Slope]],
    ),
    (
        "back course",
        || given::back_along_localizer(0.0),
        &[&[Localizer, Slope, Near, Back]],
    ),
    (
        "beside back course",
        || given::back_along_localizer(4.0),
        &[&[Localizer, Slope, Back]],
    ),
    ("climbing", || given::climbing(90.0, 600.0), &[PLAN]),
    ("nearly up", || given::climbing(30.0, 600.0), &[PLAN]),
    ("level at it", || given::climbing(0.0, 0.0), &[PLAN]),
    (
        "glide slope",
        || given::by_localizer(0.0, 0.05),
        &[&[Localizer, Slope, PathMet, Near]],
    ),
    ("localizer approach", to_localizer, &[BY_LOCALIZER]),
    ("satellite approach", to_glidepath, &[BY_GLIDEPATH]),
    (
        "glidepath",
        || given::by_glidepath(0.05),
        &[BY_GLIDEPATH, &[Path, PathMet]],
    ),
    (
        "switched",
        || given::switched(false, 0.6),
        &[&[Localizer, Slope, Guided, SwitchedItself, Switched]],
    ),
    (
        "past final",
        || given::switched(true, 0.05),
        &[&[Localizer, Slope, PathMet, Guided, SwitchedItself]],
    ),
    (
        "satellites by hand",
        || given::to_approach(ApproachGuidance::Ils, false),
        &[PLAN],
    ),
];

const DESCENTS: &[Descent] = &[
    (
        (
            "before descent",
            || before_descent(given::along_plan(0.0)),
            &[PLAN],
        ),
        BEFORE,
    ),
    (
        (
            "beside descent",
            || before_descent(given::along_plan(8.0)),
            &[&[GpsSource, Guided]],
        ),
        BEFORE,
    ),
    (
        ("on descent", || on_descent(given::along_plan(0.0)), &[PLAN]),
        FOLLOWED,
    ),
    (
        (
            "descent to the selected altitude",
            || given::with_descent(given::along_plan(0.0), Some(0.0), 2_000.0),
            &[PLAN],
        ),
        &[Ahead, Shown, InScale, Met, HasRoom],
    ),
    (
        ("end of descent", given::end_of_descent, &[PLAN]),
        &[Ahead, Shown, HasRoom, EndsFirst],
    ),
    (
        (
            "above descent",
            || given::with_descent(given::along_plan(0.0), Some(190.0), 1_500.0),
            &[PLAN],
        ),
        ABOVE,
    ),
    (
        (
            "own descent",
            || given::with_free_descent(given::along_plan(0.0)),
            &[PLAN],
        ),
        FOLLOWED_FREELY,
    ),
    (
        (
            "descent by a receiver",
            given::descent_by_receiver,
            &[&[Range, RangeHeard, Near, Guided]],
        ),
        FOLLOWED_FREELY,
    ),
    (
        (
            "descent on a held course",
            given::descent_on_held_course,
            &[PLAN, &[CourseHeld]],
        ),
        FOLLOWED_FREELY,
    ),
    (
        (
            "descent kept back",
            || given::with_descent(given::along_plan(0.0), Some(0.0), 6_000.0),
            &[PLAN],
        ),
        &[Ahead, Shown, InScale, Met],
    ),
    (
        (
            "descent past the final fix",
            given::descent_past_final_fix,
            &[BY_GLIDEPATH, &[Path, PastFinal]],
        ),
        FOLLOWED,
    ),
    (
        (
            "descent to a localizer",
            || before_descent(to_localizer()),
            &[BY_LOCALIZER],
        ),
        BEFORE,
    ),
    (
        (
            "descent to a glidepath",
            || before_descent(to_glidepath()),
            &[BY_GLIDEPATH],
        ),
        BEFORE,
    ),
    (
        (
            "on descent to a localizer",
            || on_descent(to_localizer()),
            &[BY_LOCALIZER],
        ),
        FOLLOWED,
    ),
    (
        (
            "on descent to a glidepath",
            || on_descent(to_glidepath()),
            &[BY_GLIDEPATH],
        ),
        FOLLOWED,
    ),
];

/// Every place with every loss, in an aircraft that has what is `fitted`.
pub(super) fn all(fitted: &[Fitted]) -> Vec<World> {
    let works = Facts::of(fitted).with(EVERYTHING_WORKS);
    let level = PLACES.iter().map(|place| (place, &[][..]));
    let descents = DESCENTS.iter().map(|(place, down)| (place, *down));
    let mut worlds = Vec::new();
    for ((place, reads, facts), down) in level.chain(descents) {
        let works = works.with_descent(down);
        let here = facts.iter().fold(works, |all, more| all.with(more));
        for (loss, lose, less) in LOSSES {
            let mut inputs = reads();
            lose(&mut inputs);
            worlds.push(World {
                place,
                loss,
                inputs,
                facts: less(here),
            });
        }
    }
    worlds
}
