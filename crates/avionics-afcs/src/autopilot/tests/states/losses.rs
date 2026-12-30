// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What can be lost, and the facts that go with it.

use super::super::given::{servos, wheels, yoke};
use super::facts::Down::{Ahead, EndsFirst, InScale, Met, Shown};
use super::facts::Fact::*;
use super::facts::Facts;
use crate::inputs::{DescentBar, Guide, Inputs, ReceiverBar};

/// Its name, what it takes from what is read, and what from the facts.
type Loss = (&'static str, fn(&mut Inputs), fn(Facts) -> Facts);

pub(super) const LOSSES: [Loss; 11] = [
    ("", |_| {}, |facts| facts),
    (
        "on the ground",
        |inputs| inputs.airframe = wheels(true),
        |facts| facts.with(&[Ground]),
    ),
    ("without air data", lose_air, |facts| {
        let descent = [Ahead, Shown, InScale, Met, EndsFirst];
        facts.without(&[Air]).without_descent(&descent)
    }),
    (
        "without attitude",
        |inputs| (inputs.attitude, inputs.heading) = (None, None),
        |facts| facts.without(&[Attitude, Heading]),
    ),
    (
        "without heading",
        |inputs| inputs.heading = None,
        |facts| facts.without(&[Heading]),
    ),
    ("without position", lose_position, |facts| {
        let facts = facts.without(&[Position, Track, Path]);
        let facts = facts.without_descent(&[Shown, InScale, Met, EndsFirst]);
        // What the satellites guided along has no needle left.
        if facts.has(GpsSource) {
            facts.without(&[Guided, Near, PathMet])
        } else {
            facts.without(&[Guided])
        }
    }),
    ("without signal", lose_signal, |facts| {
        if facts.has(GpsSource) {
            return facts;
        }
        // The frequency stays: nothing heard on a localizer's is not a range.
        facts.without(&[RangeHeard, Localizer, Back, Near, Slope, PathMet])
    }),
    (
        "without glide slope",
        |inputs| {
            if let Some(course) = &mut inputs.course {
                course.glide_slope = None;
            }
        },
        |facts| {
            if facts.has(Slope) {
                facts.without(&[Slope, PathMet])
            } else {
                facts
            }
        },
    ),
    (
        "without servos",
        |inputs| inputs.servos = servos(false),
        |facts| facts.without(&[Servos]),
    ),
    (
        "button held",
        |inputs| inputs.yoke = yoke(true, false),
        |facts| facts.with(&[Held]),
    ),
    (
        "trimming",
        |inputs| inputs.yoke = yoke(false, true),
        |facts| facts.with(&[Trims]),
    ),
];

fn lose_air(inputs: &mut Inputs) {
    (inputs.air, inputs.worked_out) = (None, None);
    if let Some(descent) = &mut inputs.descent {
        (descent.path, descent.barred) = (None, Some(DescentBar::NoAltitude));
    }
}

/// A deck that does not know where the aircraft is gives neither what the plan leads along nor what
/// a receiver hears.
fn lose_position(inputs: &mut Inputs) {
    inputs.ground = None;
    if let Some(plan) = &mut inputs.plan {
        (plan.steering, plan.glidepath) = (None, None);
    }
    if let Some(course) = &mut inputs.course {
        course.barred = Some(ReceiverBar::NoPosition);
        if course.guide == Guide::Gps {
            (course.needle, course.beside_nm) = (None, None);
        }
    }
    if let Some(descent) = &mut inputs.descent {
        descent.path = None;
    }
}

fn lose_signal(inputs: &mut Inputs) {
    if let Some(course) = &mut inputs.course
        && course.guide != Guide::Gps
    {
        (course.needle, course.beside_nm) = (None, None);
        (course.station_nm, course.glide_slope) = (None, None);
    }
}
