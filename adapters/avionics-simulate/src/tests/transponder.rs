// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_base::readings::{Transponder, Unit, UnitKind};
use avionics_base::transponder::{Code, Mode, Squawk, Working};
use sim_rf::SurfacePatch;
use sim_scenery::SceneryError;

use super::*;

const FIRST: Unit = Unit {
    kind: UnitKind::Transponder,
    number: 1,
};
/// Milliseconds from one step to the next.
const STEP: u64 = 100;
/// Milliseconds in which the antenna of every radar turns twice.
const TWO_TURNS: u64 = 9_600;

/// Ground that cannot be read.
pub(super) struct Unread;

impl RadarSurface for Unread {
    fn patch(&self, _position: &Geodetic) -> Result<Option<SurfacePatch>, SceneryError> {
        Err(SceneryError::Deferred {
            capability: "the ground",
        })
    }
}

/// An aircraft in the air, 30 km from the radar of an airport.
fn near_a_radar() -> World {
    World {
        place: Geodetic::from_degrees(39.4, -75.466, 1_500.0),
        ..World::new()
    }
}

fn code(digits: [u8; 4]) -> Code {
    Code::from_digits(digits).expect("a code")
}

fn fitted(world: &World, mode: Mode) -> Sensors {
    world.sensors().with_transponder(code([4, 5, 2, 1]), mode)
}

/// What it says at the step at `millis`.
fn says(world: &mut World, sensors: &mut Sensors, millis: u64) -> Transponder {
    world.now = millis;
    let said = world.step(sensors);
    let [message] = said.readings().transponders else {
        panic!("one transponder");
    };
    assert_eq!((message.from().unit(), message.at()), (FIRST, ours(millis)));
    body(message)
}

/// Whether it replies at each step of two turns from `start` on.
fn replies(world: &mut World, sensors: &mut Sensors, start: u64) -> Vec<Option<bool>> {
    (0..=TWO_TURNS / STEP)
        .map(|step| says(world, sensors, start + step * STEP).replying.known())
        .collect()
}

fn press() -> Squawk {
    Squawk {
        ident: true,
        ..Squawk::nothing(FIRST)
    }
}

#[test]
fn a_deck_without_a_transponder_hears_of_none_and_asks_none() {
    let world = near_a_radar();
    let mut sensors = world.sensors();
    assert_eq!(sensors.squawk(&press()), Err(NoTransponder));
    assert!(world.step(&mut sensors).readings().transponders.is_empty());
}

#[test]
fn another_unit_is_refused_and_nothing_is_done() {
    let mut world = near_a_radar();
    let mut sensors = fitted(&world, Mode::On);
    let before = sensors.clone();
    let second = Unit { number: 2, ..FIRST };
    let radio = Unit {
        kind: UnitKind::Com,
        number: 1,
    };
    for transponder in [second, radio] {
        let asked = Squawk {
            transponder,
            code: Some(Code::VISUAL),
            mode: Some(Mode::Standby),
            ident: true,
        };
        assert_eq!(sensors.squawk(&asked), Err(NoTransponder));
        assert_eq!(sensors, before);
    }
    let said = says(&mut world, &mut sensors, 1_000);
    assert_eq!(said.identifying.known(), Some(false));
}

#[test]
fn it_begins_as_it_is_fitted_and_is_set_as_it_is_asked() {
    let mut world = near_a_radar();
    let mut sensors = fitted(&world, Mode::Standby);
    let said = says(&mut world, &mut sensors, 1_000);
    assert_eq!(said.code.known(), Some(code([4, 5, 2, 1])));
    assert_eq!(said.mode.known(), Some(Mode::Standby));

    let nothing = Squawk::nothing(FIRST);
    // Up and down, and the greatest and the least digit.
    for (number, digits) in (1..).zip([[0, 7, 3, 1], [7, 0, 0, 7], [1, 2, 0, 0]]) {
        let asked = Squawk {
            code: Some(code(digits)),
            ..nothing
        };
        assert_eq!(sensors.squawk(&asked), Ok(()));
        let said = says(&mut world, &mut sensors, 1_000 + number * STEP);
        assert_eq!(said.code.known(), Some(code(digits)));
        assert_eq!(said.mode.known(), Some(Mode::Standby), "was not asked");
    }
    let asked = Squawk {
        mode: Some(Mode::On),
        ..nothing
    };
    assert_eq!(sensors.squawk(&asked), Ok(()));
    let said = says(&mut world, &mut sensors, 2_000);
    assert_eq!(said.mode.known(), Some(Mode::On));
    assert_eq!(said.code.known(), Some(Code::VISUAL), "was not asked");
}

#[test]
fn it_works_as_the_mode_and_the_ground_have_it() {
    for (mode, on_ground, working) in [
        (Mode::Standby, false, Working::Standby),
        (Mode::Standby, true, Working::Standby),
        (Mode::On, false, Working::On),
        (Mode::On, true, Working::On),
        (Mode::Altitude, false, Working::Altitude),
        (Mode::Altitude, true, Working::Ground),
    ] {
        let mut world = near_a_radar();
        world.airframe.gear_wow = [false, on_ground, false];
        let mut sensors = fitted(&world, mode);
        let said = says(&mut world, &mut sensors, 1_000);
        assert_eq!(said.working.known(), Some(working));
        assert_eq!(said.mode.known(), Some(mode));

        let replies = replies(&mut world, &mut sensors, 1_100);
        let answers = matches!(working, Working::On | Working::Altitude);
        assert_eq!(replies.contains(&Some(true)), answers, "{working:?}");
        assert!(
            replies.contains(&Some(false)),
            "a beam goes by: {working:?}"
        );
        assert!(!replies.contains(&None), "{working:?}");
    }
}

#[test]
fn far_from_every_radar_it_answers_nobody() {
    let mut world = World::new();
    let mut sensors = fitted(&world, Mode::Altitude);
    let replies = replies(&mut world, &mut sensors, 1_000);
    assert!(replies.iter().all(|replying| *replying == Some(false)));
}

#[test]
fn a_press_marks_the_answers_for_a_while_and_is_heard_once() {
    let mut world = near_a_radar();
    let mut sensors = fitted(&world, Mode::Altitude);
    let mut identifying =
        |sensors: &mut Sensors, millis| says(&mut world, sensors, millis).identifying.known();
    assert_eq!(identifying(&mut sensors, 1_000), Some(false));
    // Another question before the step does not take the press back, and one after it does not
    // press again.
    assert_eq!(sensors.squawk(&press()), Ok(()));
    assert_eq!(sensors.squawk(&Squawk::nothing(FIRST)), Ok(()));
    assert_eq!(identifying(&mut sensors, 1_100), Some(true));
    assert_eq!(sensors.squawk(&Squawk::nothing(FIRST)), Ok(()));
    assert_eq!(identifying(&mut sensors, 19_000), Some(true));
    assert_eq!(identifying(&mut sensors, 19_200), Some(false));
}

#[test]
fn a_press_while_it_is_silent_is_lost() {
    let mut world = near_a_radar();
    let mut sensors = fitted(&world, Mode::Standby);
    assert_eq!(sensors.squawk(&press()), Ok(()));
    let said = says(&mut world, &mut sensors, 1_000);
    assert_eq!(said.identifying.known(), Some(false));
    let awake = Squawk {
        mode: Some(Mode::Altitude),
        ..Squawk::nothing(FIRST)
    };
    assert_eq!(sensors.squawk(&awake), Ok(()));
    let said = says(&mut world, &mut sensors, 1_100);
    assert_eq!(said.identifying.known(), Some(false));
    // One that is asked to answer and pressed at once hears both.
    let mut other = fitted(&world, Mode::Standby);
    let both = Squawk {
        ident: true,
        ..awake
    };
    assert_eq!(other.squawk(&both), Ok(()));
    let said = says(&mut world, &mut other, 1_100);
    assert_eq!(said.identifying.known(), Some(true));
}

#[test]
fn whether_it_replies_is_unknown_while_the_ground_cannot_be_read() {
    let mut world = near_a_radar();
    world.ground = &Unread;
    let mut sensors = fitted(&world, Mode::Altitude);
    let unread = replies(&mut world, &mut sensors, 1_000);
    let first = unread.iter().position(Option::is_none).expect("no way");
    let since = unread.iter().skip(first);
    assert!(since.clone().all(Option::is_none), "also between the beams");
    let said = says(&mut world, &mut sensors, 11_000);
    assert_eq!(said.code.known(), Some(code([4, 5, 2, 1])));
    assert_eq!(said.working.known(), Some(Working::Altitude));

    // One that is silent by itself replies to nobody, whatever the ground is.
    let mut silent = sensors.clone();
    let standby = Squawk {
        mode: Some(Mode::Standby),
        ..Squawk::nothing(FIRST)
    };
    assert_eq!(silent.squawk(&standby), Ok(()));
    let said = says(&mut world, &mut silent, 11_100);
    assert_eq!(said.replying.known(), Some(false));

    world.ground = &OpenSea;
    let read = replies(&mut world, &mut sensors, 11_100);
    let first = read.iter().position(Option::is_some).expect("an answer");
    assert_eq!(read.get(first), Some(&Some(true)), "an answer ends it");
    assert!(read.iter().skip(first).all(Option::is_some));
    assert!(read.contains(&Some(false)));
}

#[test]
fn a_rewind_leaves_the_settings_and_forgets_the_rest() {
    let mut world = near_a_radar();
    let start = fitted(&world, Mode::Altitude);
    let mut events = Events::new();
    let mut first = start.clone();
    let once = replies(&mut world, &mut first, 1_000);

    let mut again = start;
    replies(&mut world, &mut again, 30_000);
    assert_eq!(again.squawk(&press()), Ok(()));
    says(&mut world, &mut again, 40_000);
    // This press waits still when the simulator goes back.
    assert_eq!(again.squawk(&press()), Ok(()));
    again.hear(&events.happen(ours(1_000), Of::Deck, Happening::Rewind));
    let twice = replies(&mut world, &mut again, 1_000);
    assert_eq!(twice, once);
    assert_eq!(again, first);
    let said = says(&mut world, &mut again, 40_100);
    assert_eq!(said.code.known(), Some(code([4, 5, 2, 1])));
    assert_eq!(said.identifying.known(), Some(false));
}
