// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Recorded flights, given to the autopilot once more: a change that is to change nothing for the
//! crew leaves all that it makes of them as it is.
//!
//! A flight is what the first deck gave its autopilot, most of them in wind: the readings, the
//! courses, the keys and the events. The aircraft does not answer to what the autopilot asks for
//! here, so that depends on nothing but the autopilot. The sum over it, and the rows at which its
//! modes or signs change, stand in the [file](recording) of the flight. Where they are others, this
//! prints every row:
//!
//! ```text
//! cargo test -p avionics-afcs --lib -- --ignored --exact --nocapture autopilot::tests::flights::every_row
//! ```
//!
//! Run at both versions, and compared, it names the first row that differs and what does in it.
//! After a change that is meant, `every_change` in the place of `every_row` prints what goes to the
//! end of the files.

use std::io::Write as _;
use std::string::String;
use std::vec::Vec;
use std::{format, thread};

use avionics_base::command::carry_out;
use avionics_base::step::Clock;
use avionics_base::time::{STEP, Time};

use super::super::Autopilot;
use crate::inputs::Given;
use crate::installation::tests::decks::FIRST;
use made::{Made, Sum};
use recording::{Done, Recording};

mod made;
mod recording;

/// Each by its name, and its file.
static FLIGHTS: [(&str, &str); 16] = [
    ("headings", include_str!("flights/headings.txt")),
    ("altitudes", include_str!("flights/altitudes.txt")),
    ("speeds", include_str!("flights/speeds.txt")),
    ("localizer", include_str!("flights/localizer.txt")),
    ("glidepath", include_str!("flights/glidepath.txt")),
    (
        "descent-then-path",
        include_str!("flights/descent-then-path.txt"),
    ),
    ("own-plan", include_str!("flights/own-plan.txt")),
    ("descent", include_str!("flights/descent.txt")),
    (
        "descent-that-waits",
        include_str!("flights/descent-that-waits.txt"),
    ),
    ("radial", include_str!("flights/radial.txt")),
    ("front-course", include_str!("flights/front-course.txt")),
    ("back-course", include_str!("flights/back-course.txt")),
    ("by-hand", include_str!("flights/by-hand.txt")),
    ("losses", include_str!("flights/losses.txt")),
    (
        "from-the-ground",
        include_str!("flights/from-the-ground.txt"),
    ),
    (
        "without-the-engine",
        include_str!("flights/without-the-engine.txt"),
    ),
];

/// Gives a flight to an autopilot, and `look`s at what that makes of every row.
fn fly(flight: &Recording, look: &mut dyn FnMut(usize, &Made)) {
    let mut of = FIRST;
    of.fitted.yaw_damper = flight.has_yaw_damper;
    let of = of.checked().unwrap();
    let mut autopilot = if flight.is_tested {
        Autopilot::tested(of)
    } else {
        Autopilot::new(of)
    };
    let (mut clock, mut now) = (Clock::new(), Time::default());
    for row in 0..flight.rows {
        let done = flight.done(row);
        if done.is_none() {
            now = now.after(STEP);
        }
        let inputs = &flight.inputs(row, now);
        let given = Given { now, inputs };
        let (mut turn_deg, mut refused) = (None, None);
        match done {
            None => {
                let answer = autopilot.step(&clock.tick(now).unwrap(), inputs);
                turn_deg = answer.heading_turn_deg;
            }
            Some(Done::Pressed(key)) => refused = carry_out(&mut autopilot, &key, &given).err(),
            Some(Done::Told(event)) => {
                let _answer = autopilot.tell(event, &given);
            }
        }
        let (shown, demand) = (autopilot.shown(), autopilot.demand());
        look(row, &Made::of(&shown, &demand, turn_deg, refused));
    }
}

/// The sum over what is made of `flight`, and the rows at which the words of it change.
fn sum_up(flight: &Recording) -> (u64, Vec<(usize, String)>) {
    let (mut sum, mut changes) = (Sum::new(), Vec::<(usize, String)>::new());
    fly(flight, &mut |row, made| {
        sum.add(made);
        if changes.last().is_none_or(|last| last.1 != made.words) {
            changes.push((row, made.words.clone()));
        }
    });
    (sum.0, changes)
}

/// The first change that `flown` and the file of the flight do not share, as each has it.
fn first_other(flight: &Recording, flown: &[(usize, String)]) -> String {
    let flown = flown.iter().map(|(row, words)| (*row, words.as_str()));
    let [mut flown, mut was] = [flown.collect::<Vec<_>>(), flight.words.clone()];
    let same = flown.iter().zip(&was).take_while(|(now, was)| now == was);
    let same = same.count();
    flown.drain(..same);
    was.drain(..same);
    match (was.first(), flown.first()) {
        (None, None) => "the same modes with other numbers".into(),
        (was, now) => format!("was {was:?}, is {now:?}"),
    }
}

#[test]
fn the_recorded_flights_come_out_as_they_were() {
    let others = thread::scope(|scope| {
        let flights = FLIGHTS.map(|(name, file)| {
            let thread = scope.spawn(|| {
                let flight = Recording::read(file);
                let (sum, changes) = sum_up(&flight);
                let words = changes.iter().map(|(row, words)| (*row, words.as_str()));
                let is_same = sum == flight.sum && words.eq(flight.words.iter().copied());
                (!is_same).then(|| first_other(&flight, &changes))
            });
            (name, thread)
        });
        let others = flights.map(|(name, thread)| thread.join().expect(name).map(|it| (name, it)));
        others.into_iter().flatten().collect::<Vec<_>>()
    });
    assert!(others.is_empty(), "{others:#?}");
}

#[test]
#[ignore = "prints what is made of every row of every flight, to compare two versions"]
fn every_row() {
    let mut out = std::io::BufWriter::new(std::io::stdout());
    for (name, file) in FLIGHTS {
        fly(&Recording::read(file), &mut |row, made| {
            writeln!(out, "{name} {row} {made}").unwrap();
        });
    }
}

#[test]
#[ignore = "prints the sums and the changes, as they stand in the files"]
fn every_change() {
    let mut out = std::io::BufWriter::new(std::io::stdout());
    for (name, file) in FLIGHTS {
        let (sum, changes) = sum_up(&Recording::read(file));
        writeln!(out, "{name}\nsum {sum:#018x}").unwrap();
        for (row, words) in changes {
            writeln!(out, "> {row} {words}").unwrap();
        }
    }
}
