// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What an autopilot was given in a flight, and what it made of it, read from the file of that.
//!
//! A row is a step, or something that comes between two steps: a key, or an event that the deck
//! tells of. The lines of a file are:
//!
//! - `begins`: whether the servos have passed their test already, or have just been given power,
//!   and whether the aircraft has a yaw damper.
//! - `rows`: how many there are.
//! - `done`: the keys and the events, each with its row.
//! - One for each value: how it goes from one row to the next, its name, and what it is at the rows
//!   that are written, a dash where there is none. `~` goes along a straight line between two of
//!   them, `@` is a direction that does the same the short way round, and `=` stays until the next
//!   one.
//! - `sum`: that over what the autopilot has made of every row.
//! - `>`: a row at which its [words](super::made::Made::words) become others, and these.

use std::collections::BTreeMap;
use std::vec::Vec;

use avionics_base::time::Time;

use crate::inputs::Inputs;
use crate::keys::{Event, Glide, Key};

mod inputs;

/// How a value goes from one written row to the next.
#[derive(Clone, Copy, PartialEq)]
enum Goes {
    Gradually,
    Round,
    AtOnce,
}

struct Value {
    goes: Goes,
    knots: Vec<(usize, Option<f64>)>,
}

impl Value {
    fn at(&self, row: usize) -> Option<f64> {
        let next = self.knots.partition_point(|knot| knot.0 <= row);
        let (from, begun) = self.knots[next.checked_sub(1)?];
        let begun = begun?;
        let after = self
            .knots
            .get(next)
            .and_then(|knot| Some((knot.0, knot.1?)));
        let value = match after.filter(|_| self.goes != Goes::AtOnce) {
            Some((to, end)) => {
                let share = (row - from) as f64 / (to - from) as f64;
                begun + (end - begun) * share
            }
            None => begun,
        };
        Some(if self.goes == Goes::Round {
            value.rem_euclid(360.0)
        } else {
            value
        })
    }
}

/// What comes between two steps.
#[derive(Clone, Copy)]
pub(super) enum Done {
    Pressed(Key),
    Told(Event),
}

/// A flight as it was recorded.
#[derive(Default)]
pub(super) struct Recording {
    /// The servos have passed their test.
    pub(super) is_tested: bool,
    pub(super) has_yaw_damper: bool,
    pub(super) rows: usize,
    done: Vec<(usize, Done)>,
    values: BTreeMap<&'static str, Value>,
    /// Over what an autopilot has to make of every row.
    pub(super) sum: u64,
    /// The rows at which its words become others.
    pub(super) words: Vec<(usize, &'static str)>,
}

/// `row:what` in each word of a line.
fn pairs(line: &'static str) -> impl Iterator<Item = (usize, &'static str)> {
    let words = line.split_whitespace();
    words.map(|word| {
        let (row, what) = word.split_once(':').expect(word);
        (row.parse().expect(word), what)
    })
}

fn done(name: &str) -> Done {
    let (name, of) = name
        .strip_suffix(')')
        .and_then(|name| name.split_once('('))
        .unwrap_or((name, ""));
    let holds = |of: &str| of.parse::<bool>().unwrap();
    let event = match name {
        "SourceChosen" => Event::SourceChosen {
            from_plan: holds(of),
        },
        "StationTuned" => Event::StationTuned,
        "GlideBegins" => {
            let (along_plan, airspeed_kt) = of.split_once(',').unwrap();
            Event::Glide(Glide::Begins {
                along_plan: holds(along_plan),
                airspeed_kt: airspeed_kt.parse().unwrap(),
            })
        }
        "GlideEngages" => Event::Glide(Glide::Engages),
        "GlideEnds" => Event::Glide(Glide::Ends {
            leaves_course: holds(of),
        }),
        _ => return Done::Pressed(key(name, of)),
    };
    Done::Told(event)
}

fn key(name: &str, of: &str) -> Key {
    match name {
        "Autopilot" => Key::Autopilot,
        "Director" => Key::Director,
        "Level" => Key::Level,
        "Heading" => Key::Heading,
        "Track" => Key::Track,
        "Navigation" => Key::Navigation,
        "Approach" => Key::Approach,
        "Altitude" => Key::Altitude,
        "VerticalSpeed" => Key::VerticalSpeed,
        "Airspeed" => Key::Airspeed,
        "Descent" => Key::Descent,
        "Wheel" => Key::Wheel(of.parse().unwrap()),
        "Bank" => Key::Bank(of.parse().unwrap()),
        "YawDamper" => Key::YawDamper,
        "TakeoffGoAround" => Key::TakeoffGoAround,
        "Disconnect" => Key::Disconnect,
        "Protection" => Key::Protection(of.parse().unwrap()),
        "Acknowledge" => Key::Acknowledge,
        other => panic!("no key {other}"),
    }
}

fn value(goes: Goes, knots: &'static str) -> Value {
    let number = |what: &str| (what != "-").then(|| what.parse().unwrap());
    Value {
        goes,
        knots: pairs(knots)
            .map(|(row, what)| (row, number(what)))
            .collect(),
    }
}

impl Recording {
    pub(super) fn read(text: &'static str) -> Self {
        let mut read = Self::default();
        for line in text.lines() {
            let (mark, rest) = line.split_once(' ').unwrap_or((line, ""));
            let goes = match mark {
                "~" => Goes::Gradually,
                "@" => Goes::Round,
                "=" => Goes::AtOnce,
                _ => {
                    read.take(mark, rest);
                    continue;
                }
            };
            let (name, knots) = rest.split_once(' ').unwrap();
            read.values.insert(name, value(goes, knots));
        }
        read
    }

    fn take(&mut self, mark: &str, rest: &'static str) {
        match mark {
            "begins" => {
                self.is_tested = rest.starts_with("tested");
                self.has_yaw_damper = rest.ends_with("yaw-damper");
            }
            "rows" => self.rows = rest.parse().unwrap(),
            "done" => self.done = pairs(rest).map(|(row, what)| (row, done(what))).collect(),
            "sum" => {
                let sum = rest.trim_start_matches("0x");
                self.sum = u64::from_str_radix(sum, 16).unwrap();
            }
            ">" => {
                let (row, words) = rest.split_once(' ').unwrap();
                self.words.push((row.parse().unwrap(), words));
            }
            other => panic!("no line begins with {other}"),
        }
    }

    /// What comes at `row` in the place of a step.
    pub(super) fn done(&self, row: usize) -> Option<Done> {
        let at = self.done.binary_search_by_key(&row, |done| done.0);
        at.ok().map(|at| self.done[at].1)
    }

    /// What was read at `row`, as read `now`.
    pub(super) fn inputs(&self, row: usize, now: Time) -> Inputs {
        inputs::Row { of: self, row, now }.inputs()
    }

    fn value(&self, name: &str, row: usize) -> Option<f64> {
        self.values.get(name).expect(name).at(row)
    }
}
