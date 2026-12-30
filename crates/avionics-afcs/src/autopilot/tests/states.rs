// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Every combination of modes that can be reached, crossed with every key and every change
//! of what is received or works: each does what the transition table says, and keeps the
//! rules that hold for all of them.

use std::borrow::ToOwned;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, VecDeque};
use std::format;
use std::string::String;
use std::vec::Vec;

use avionics_base::command::carry_out;
use avionics_base::step::{Clock, Tick};
use avionics_base::time::{STEP, Time};

use super::super::Autopilot;
use super::given;
use crate::installation::tests::decks::FIRST;
use crate::installation::{CheckedInstallation, Installation};
use crate::keys::{Key, Refusal};
use crate::modes::{Lateral, Vertical};
use expected::{Modes, pressed, sourceless, stepped};
use facts::Fitted::{
    self, BackCourseKey, FliesGoAround, LevelKey, RadialApproach, TakeoffMode, TrackMode,
};
use rules::{broken_rule, broken_rule_of_step};
use worlds::World;

mod expected;
mod facts;
mod losses;
mod rules;
mod worlds;

const KEYS: [Key; 21] = [
    Key::Autopilot,
    Key::Director,
    Key::Level,
    Key::Heading,
    Key::Track,
    Key::Navigation,
    Key::BackCourse,
    Key::Approach,
    Key::Altitude,
    Key::VerticalSpeed,
    Key::Airspeed,
    Key::Descent,
    Key::Wheel(3),
    Key::Wheel(-3),
    Key::Bank(2),
    Key::YawDamper,
    Key::TakeoffGoAround,
    Key::Disconnect,
    Key::Acknowledge,
    Key::Protection(true),
    Key::Protection(false),
];

/// What tells two states apart; times and references do not. The search meets most states
/// thousands of times, so this is no text.
type State = [u8; 12];

fn state_of(autopilot: &Autopilot) -> State {
    let lateral = |mode: Option<Lateral>| mode.map_or(0, |mode| mode as u8 + 1);
    let vertical = |mode: Option<Vertical>| mode.map_or(0, |mode| mode as u8 + 1);
    let alert = match &autopilot.disconnect {
        None => 0,
        Some(alert) => 1 + u8::from(alert.is_by_itself()),
    };
    [
        autopilot.director.into(),
        autopilot.engaged.into(),
        lateral(autopilot.lateral_armed),
        lateral(Some(autopilot.lateral)),
        vertical(Some(autopilot.vertical)),
        vertical(autopilot.altitude_armed),
        vertical(autopilot.path_armed),
        autopilot.descent_armed.map_or(0, |armed| armed as u8 + 1),
        alert,
        autopilot.began_at_ft.is_some().into(),
        autopilot.switch_answered.into(),
        lateral(autopilot.approach_course),
    ]
}

/// The states found so far, with the way to each.
#[derive(Default)]
struct Search {
    found: BTreeMap<State, (Autopilot, String)>,
    open: VecDeque<State>,
    wrong: Vec<String>,
}

impl Search {
    fn add(&mut self, autopilot: &Autopilot, way: impl Fn() -> String, wrong: Option<String>) {
        if let Some(why) = wrong {
            self.wrong
                .push(format!("{why}: {} -> {:?}", way(), Modes::of(autopilot)));
        }
        let state = state_of(autopilot);
        if let Entry::Vacant(place) = self.found.entry(state) {
            place.insert((autopilot.clone(), way()));
            self.open.push_back(state);
        }
    }

    fn reached(&self, wanted: &dyn Fn(&Autopilot) -> bool) -> bool {
        self.found.values().any(|(autopilot, _)| wanted(autopilot))
    }
}

/// An altitude is captured, held, or given up for another that was selected meanwhile. Which
/// of these a step does depends on how near it is, which no table of modes tells.
fn at_an_altitude(expected: Modes, now: Modes) -> bool {
    let capture = expected.altitude_armed.filter(|mode| mode.captures());
    let ends_descent = capture == Some(Vertical::DescentCapture);
    let captured = capture.is_some_and(|mode| {
        let descent_armed = expected.descent_armed.filter(|_| !ends_descent);
        let there = Modes {
            vertical: mode,
            altitude_armed: Some(Vertical::Altitude),
            descent_armed,
            ..expected
        };
        now == there
    });
    let held = Modes {
        vertical: Vertical::Altitude,
        altitude_armed: None,
        ..expected
    };
    let given_up = Modes {
        vertical: Vertical::Pitch,
        altitude_armed: now.altitude_armed.filter(|mode| mode.captures()),
        ..expected
    };
    let selected = expected.vertical == Vertical::SelectedCapture;
    captured || (expected.vertical.captures() && now == held) || (selected && now == given_up)
}

/// What is wrong with a step from `before` in `world` that led to `after`.
fn wrong_step(before: &Autopilot, after: &Autopilot, world: &World) -> Option<String> {
    let broken = broken_rule(after).or_else(|| broken_rule_of_step(after, world.facts));
    if let Some(rule) = broken {
        return Some(rule.to_owned());
    }
    let (expected, now) = (stepped(Modes::of(before), world.facts), Modes::of(after));
    if sourceless(now, world.facts) {
        return Some("a mode is armed without its source".to_owned());
    }
    let fits = expected == now || at_an_altitude(expected, now);
    (!fits).then(|| format!("a step in {} gives not {expected:?}", world.name()))
}

/// `key` selects a mode whose loss still flashes: it ends the flashing, whatever else it can
/// do (9.2, Flight Director Operation).
fn answers_a_loss(key: Key, autopilot: &Autopilot) -> bool {
    let lateral = autopilot
        .flashing
        .lost_lateral
        .as_ref()
        .map(|(mode, _)| *mode);
    let vertical = autopilot
        .flashing
        .lost_vertical
        .as_ref()
        .map(|(mode, _)| *mode);
    match key {
        Key::Heading => lateral == Some(Lateral::Heading),
        Key::Track => lateral == Some(Lateral::Track),
        Key::Navigation => {
            lateral.is_some_and(|mode| mode.navigates() && mode != Lateral::VorApproach)
        }
        Key::Altitude => vertical == Some(Vertical::Altitude),
        Key::VerticalSpeed => vertical == Some(Vertical::VerticalSpeed),
        Key::Airspeed => vertical == Some(Vertical::Airspeed),
        Key::Descent => vertical == Some(Vertical::Descent),
        Key::BackCourse => lateral == Some(Lateral::BackCourse),
        Key::Approach => {
            lateral == Some(Lateral::VorApproach)
                || vertical.is_some_and(Vertical::is_approach_path)
        }
        Key::Level => vertical == Some(Vertical::Level),
        _ => false,
    }
}

/// What is wrong with `key` pressed in `world`, which led from `before` to `after`.
fn wrong_key(
    key: Key,
    before: &Autopilot,
    after: Result<&Autopilot, Refusal>,
    world: &World,
) -> Option<String> {
    let Some((section, expected)) = pressed(key, Modes::of(before), world.facts) else {
        return Some("the table has no row".to_owned());
    };
    let answers = answers_a_loss(key, before);
    let expected = match expected {
        Err(_) if answers => Ok(Modes::of(before)),
        expected => expected,
    };
    let now = match after {
        Ok(after) if answers && answers_a_loss(key, after) => {
            return Some("the lost mode still flashes".to_owned());
        }
        Ok(after) => {
            if let Some(rule) = broken_rule(after) {
                return Some(rule.to_owned());
            }
            if sourceless(Modes::of(after), world.facts) {
                return Some("a mode is armed without its source".to_owned());
            }
            Ok(Modes::of(after))
        }
        Err(why) => Err(why),
    };
    (now != expected).then(|| format!("in {}, {section} gives {expected:?}", world.name()))
}

/// One step before [`NOW`](given::NOW), at which everything is read.
fn tick() -> Tick {
    let mut clock = Clock::new();
    let before = given::NOW.micros() - STEP.as_micros() as u64;
    clock.tick(Time::from_micros(before)).unwrap();
    clock.tick(given::NOW).unwrap()
}

/// From every state, one step in every world and every key there.
fn explore(of: CheckedInstallation, worlds: &[World]) -> Search {
    let tick = tick();
    let mut search = Search::default();
    search.add(&Autopilot::tested(of), String::new, None);
    while let Some(state) = search.open.pop_front() {
        let (autopilot, way) = search.found[&state].clone();
        for world in worlds {
            let mut after = autopilot.clone();
            let _answer = after.step(&tick, &world.inputs);
            let way = || format!("{way} @{}", world.name());
            search.add(&after, way, wrong_step(&autopilot, &after, world));
            for key in KEYS {
                let way = || format!("{} {key:?}", way());
                let mut copy = after.clone();
                let done = carry_out(&mut copy, &key, &world.given()).map(|_| &copy);
                let wrong = wrong_key(key, &after, done, world);
                if done.is_ok() {
                    search.add(&copy, way, wrong);
                } else {
                    search
                        .wrong
                        .extend(wrong.map(|wrong| format!("{wrong}: {}", way())));
                }
            }
        }
        if search.wrong.len() > 5 {
            break;
        }
    }
    let first: Vec<_> = search.wrong.iter().take(8).collect();
    assert!(search.wrong.is_empty(), "{first:#?}");
    search
}

/// The deck of the tests, which has everything that the table knows, and what holds of it.
const WHOLE: (Installation, &[Fitted]) =
    (FIRST, &[LevelKey, TrackMode, TakeoffMode, FliesGoAround]);

/// The same without all of that.
const BARE: (Installation, &[Fitted]) = {
    let mut of = FIRST;
    (of.fitted.level_key, of.fitted.track_mode) = (false, false);
    of.fitted.takeoff_mode = false;
    of.rules.go_around.stays_engaged = false;
    (of, &[])
};

/// The first one with more modes for the course of a receiver.
const BY_RADIO: (Installation, &[Fitted]) = {
    let mut of = FIRST;
    of.fitted.vor_approach = true;
    of.fitted.back_course_key = true;
    let fitted = &[
        LevelKey,
        TrackMode,
        TakeoffMode,
        FliesGoAround,
        RadialApproach,
        BackCourseKey,
    ];
    (of, fitted)
};

fn search((of, holds): (Installation, &[Fitted])) -> Search {
    let worlds = worlds::all(holds);
    let search = explore(of.checked().unwrap(), &worlds);
    can_be_left(&search, &worlds[0]);
    search
}

#[test]
fn every_state_and_every_key_do_what_the_table_says() {
    let search = search(WHOLE);
    let reached = |wanted: &dyn Fn(&Autopilot) -> bool| search.reached(wanted);
    for mode in [
        Lateral::Roll,
        Lateral::Heading,
        Lateral::Track,
        Lateral::Gps,
        Lateral::Vor,
        Lateral::Localizer,
        Lateral::BackCourse,
        Lateral::Level,
        Lateral::Takeoff,
        Lateral::GoAround,
    ] {
        assert!(
            reached(&|autopilot| autopilot.lateral == mode),
            "{mode:?} was never reached"
        );
        let armed = reached(&|autopilot| autopilot.lateral_armed == Some(mode));
        assert_eq!(armed, mode.navigates(), "{mode:?} armed");
    }
    for mode in [
        Vertical::Pitch,
        Vertical::SelectedCapture,
        Vertical::DescentCapture,
        Vertical::Altitude,
        Vertical::VerticalSpeed,
        Vertical::Airspeed,
        Vertical::Descent,
        Vertical::Glidepath,
        Vertical::Glideslope,
        Vertical::Level,
        Vertical::Takeoff,
        Vertical::GoAround,
    ] {
        assert!(
            reached(&|autopilot| autopilot.vertical == mode),
            "{mode:?} was never reached"
        );
    }
    for path in [Vertical::Glidepath, Vertical::Glideslope] {
        let both = |autopilot: &Autopilot| {
            autopilot.path_armed == Some(path) && autopilot.descent_armed.is_some()
        };
        assert!(reached(&both), "a descent and {path:?} armed together");
        let led = |autopilot: &Autopilot| {
            autopilot.path_armed == Some(path) && autopilot.vertical == Vertical::Descent
        };
        assert!(reached(&led), "{path:?} armed on the descent");
    }
}

/// An installation without the level key, the track and the takeoff mode, that is flown by
/// hand in a go-around, goes by the same table.
#[test]
fn what_is_not_installed_is_never_reached() {
    let search = search(BARE);
    for mode in [
        Lateral::Level,
        Lateral::Track,
        Lateral::Takeoff,
        Lateral::VorApproach,
    ] {
        assert!(
            !search.reached(&|autopilot| autopilot.lateral == mode),
            "{mode:?}"
        );
    }
    assert!(search.reached(&|autopilot| autopilot.lateral == Lateral::GoAround));
}

#[test]
fn the_modes_of_an_approach_by_radio_do_what_the_table_says() {
    let search = search(BY_RADIO);
    let mode = Lateral::VorApproach;
    assert!(search.reached(&|autopilot| autopilot.lateral == mode));
    assert!(search.reached(&|autopilot| autopilot.lateral_armed == Some(mode)));
    let courses = [Lateral::Localizer, Lateral::BackCourse];
    for (flown, armed) in [(0, 1), (1, 0)].map(|(a, b)| (courses[a], courses[b])) {
        let both = |of: &Autopilot| of.lateral == flown && of.lateral_armed == Some(armed);
        assert!(search.reached(&both), "{armed:?} armed on {flown:?}");
    }
}

/// From every state the button takes the autopilot off, the level key levels where there is
/// one, and two keys lead to a plain heading and altitude.
fn can_be_left(search: &Search, good: &World) {
    let press = |autopilot: &mut Autopilot, key| carry_out(autopilot, &key, &good.given()).ok();
    for (autopilot, way) in search.found.values() {
        let mut off = autopilot.clone();
        press(&mut off, Key::Disconnect);
        assert!(!off.engaged, "the button after {way}");
        let mut plain = autopilot.clone();
        if plain.of.get().fitted.level_key {
            press(&mut plain, Key::Level);
            let levels = plain.lateral == Lateral::Level && plain.vertical == Vertical::Level;
            assert!(plain.engaged && levels, "level after {way}");
        }
        if plain.lateral != Lateral::Heading {
            press(&mut plain, Key::Heading);
        }
        if plain.vertical != Vertical::Altitude {
            press(&mut plain, Key::Altitude);
        }
        assert_eq!(
            (plain.lateral, plain.vertical),
            (Lateral::Heading, Vertical::Altitude),
            "heading and altitude after {way}"
        );
    }
}
