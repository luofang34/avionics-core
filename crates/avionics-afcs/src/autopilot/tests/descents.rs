// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! When a descent of the plan is met again, and what ends it.

use core::time::Duration;

use avionics_base::time::STEP;

use super::flight::Flight;
use super::given;
use crate::inputs::{DescentBar, DescentPath, Displays};
use crate::installation::tests::decks::FIRST;
use crate::installation::{DescentMet, Installation};
use crate::keys::{Key, Refusal};
use crate::modes::Vertical;

/// How the guide 190-02177-03_b has it in section 7.4.
const AFTER_TIME: DescentMet = DescentMet {
    after: Some(Duration::from_secs(10)),
    beyond_ft: 250.0,
    within_ft: 200.0,
};

/// An aircraft on a descent along its plan, with the selected altitude below the end of that.
fn descending(of: Installation) -> Flight {
    let mut flight = Flight::of(of);
    flight.inputs = given::with_descent(given::along_plan(0.0), Some(0.0), 1_500.0);
    flight.press(Key::Navigation).unwrap();
    flight.press(Key::Descent).unwrap();
    flight.step();
    assert_eq!(vertical(&flight), (Vertical::Descent, false));
    flight
}

/// What the director flies up and down, and whether a descent is armed.
fn vertical(flight: &Flight) -> (Vertical, bool) {
    let director = flight.shown().director.unwrap();
    (director.vertical, director.vertical_armed.descent)
}

/// Changes what is told of the path, and flies on by a step.
fn lead(flight: &mut Flight, change: impl FnOnce(&mut DescentPath)) {
    let descent = flight.inputs.descent.as_mut().unwrap();
    change(descent.path.as_mut().unwrap());
    flight.step();
}

/// The aircraft is so far above the path from now on.
fn fly_above(flight: &mut Flight, feet: f64) {
    lead(flight, |path| path.above_ft = Some(feet));
}

fn fly_for(flight: &mut Flight, time: Duration) {
    let steps = time.as_micros() / STEP.as_micros();
    for _ in 0..steps {
        flight.step();
    }
}

#[test]
fn an_interrupted_descent_is_met_again_after_its_time_and_from_far_enough() {
    let mut of: Installation = FIRST;
    for (after, farthest_ft, seconds, is_met) in [
        (None, 260.0, 0, true),
        (None, 240.0, 12, false),
        (AFTER_TIME.after, 260.0, 9, false),
        (AFTER_TIME.after, 260.0, 10, true),
        (AFTER_TIME.after, -260.0, 10, true),
        (AFTER_TIME.after, 240.0, 12, false),
    ] {
        of.rules.descent.met_again = DescentMet {
            after,
            ..AFTER_TIME
        };
        let mut flight = descending(of);
        flight.press(Key::VerticalSpeed).unwrap();
        fly_above(&mut flight, farthest_ft);
        fly_for(&mut flight, Duration::from_secs(seconds));
        fly_above(&mut flight, 201.0);
        assert_eq!(vertical(&flight), (Vertical::VerticalSpeed, true));
        fly_above(&mut flight, 199.0);
        let met = (Vertical::Descent, false);
        let expected = if is_met {
            met
        } else {
            (Vertical::VerticalSpeed, true)
        };
        let case = (after, farthest_ft, seconds);
        assert_eq!(vertical(&flight), expected, "{case:?}");
        // The key pressed twice does not wait.
        if !is_met {
            flight.press(Key::Descent).unwrap();
            flight.press(Key::Descent).unwrap();
            flight.step();
            assert_eq!(vertical(&flight), met, "{case:?}");
        }
    }
}

/// The same section: a descent is lost by a jump of its deviation that is over 200 ft and leaves it
/// over 200 ft. One that leads the aircraft across the path ends nearer than that.
#[test]
fn a_descent_is_lost_when_its_path_jumps_away() {
    let mut of: Installation = FIRST;
    for (jump_ft, before_ft, now_ft, is_lost) in [
        (Some(200.0), 0.0, 201.0, true),
        (Some(200.0), 0.0, -201.0, true),
        (Some(200.0), 0.0, 199.0, false),
        (Some(200.0), 190.0, -20.0, false),
        (Some(200.0), 150.0, 340.0, false),
        (None, 0.0, 450.0, false),
    ] {
        of.rules.descent.jump_ft = jump_ft;
        let mut flight = descending(of);
        if before_ft != 0.0 {
            fly_above(&mut flight, before_ft);
        }
        fly_above(&mut flight, now_ft);
        let case = (jump_ft, before_ft, now_ft);
        let flown = (Vertical::Descent, false);
        let lost = (Vertical::Pitch, true);
        let expected = if is_lost { lost } else { flown };
        assert_eq!(vertical(&flight), expected, "{case:?}");
        // The path comes back, and the aircraft meets it.
        fly_above(&mut flight, 40.0);
        assert_eq!(vertical(&flight), flown, "{case:?}");
    }
}

/// The same section: a display that goes to reversion ends a descent, though not one that leads to
/// an altitude which the crew has chosen to descend to at once. That it is met again like one that
/// was interrupted is assumed.
#[test]
fn a_descent_ends_with_a_display_and_waits_like_one_that_was_interrupted() {
    let mut of: Installation = FIRST;
    of.rules.descent.met_again = AFTER_TIME;
    for ends_with_display in [true, false] {
        of.rules.descent.ends_with_display = ends_with_display;
        for (flight_is_dark, is_direct) in [(true, false), (false, false), (true, true)] {
            let mut flight = descending(of);
            lead(&mut flight, |path| path.is_direct = is_direct);
            flight.inputs.units.displays = Displays::Shared { flight_is_dark };
            flight.step();
            let case = (ends_with_display, flight_is_dark, is_direct);
            if !ends_with_display || is_direct {
                assert_eq!(vertical(&flight), (Vertical::Descent, false), "{case:?}");
                continue;
            }
            assert_eq!(vertical(&flight), (Vertical::Pitch, true), "{case:?}");
            // It is still on its path, and does not take it up again.
            fly_for(&mut flight, Duration::from_secs(11));
            assert_eq!(vertical(&flight), (Vertical::Pitch, true), "{case:?}");
            fly_above(&mut flight, 251.0);
            fly_above(&mut flight, 199.0);
            assert_eq!(vertical(&flight), (Vertical::Descent, false), "{case:?}");
            // The other one goes dark as well while the first one comes back.
            flight.inputs.units.displays = Displays::Shared {
                flight_is_dark: !flight_is_dark,
            };
            flight.step();
            assert_eq!(vertical(&flight), (Vertical::Pitch, true), "{case:?}");
            flight.inputs.units.displays = Displays::Own;
            flight.press(Key::Descent).unwrap();
            flight.press(Key::Descent).unwrap();
            flight.step();
            assert_eq!(vertical(&flight), (Vertical::Descent, false), "{case:?}");
        }
    }
}

/// The same section: nothing is armed again where the vertical guidance is turned off, whatever
/// has ended the descent.
#[test]
fn nothing_is_armed_again_once_the_guidance_is_turned_off() {
    let mut of: Installation = FIRST;
    of.rules.descent.ends_with_display = true;
    let is_off = |flight: &mut Flight| {
        flight.inputs.descent.as_mut().unwrap().barred = Some(DescentBar::TurnedOff);
        flight.step();
        assert_eq!(vertical(flight), (Vertical::Pitch, false));
    };
    let goes_dark = |flight: &mut Flight| {
        flight.inputs.units.displays = Displays::Shared {
            flight_is_dark: false,
        };
    };
    // By itself, together with a display, and after one.
    is_off(&mut descending(of));
    let mut flight = descending(of);
    goes_dark(&mut flight);
    is_off(&mut flight);
    let mut flight = descending(of);
    goes_dark(&mut flight);
    flight.step();
    assert_eq!(vertical(&flight), (Vertical::Pitch, true));
    is_off(&mut flight);
}

/// An aircraft that begins to capture the altitude of 2,000 ft at the end of its descent, 130 ft
/// above that. Behind it the plan `goes_on` to another one or does not.
fn capturing(of: Installation, goes_on: bool) -> Flight {
    let mut flight = descending(of);
    lead(&mut flight, |path| path.goes_on = goes_on);
    given::climbs(&mut flight.inputs, 2_130.0, -800.0);
    flight.step();
    let is_armed = goes_on && of.rules.descent.arms_next;
    assert_eq!(vertical(&flight), (Vertical::DescentCapture, is_armed));
    assert_eq!(armed_altitude(&flight), Some(Vertical::Altitude));
    flight
}

fn armed_altitude(flight: &Flight) -> Option<Vertical> {
    flight.shown().director.unwrap().vertical_armed.altitude
}

/// The guide 190-02177-03_b, section 7.4, on changing the target altitude: pitch hold follows, and
/// the descent and the capture of the next altitude on the way down are armed.
#[test]
fn an_altitude_that_is_changed_while_it_is_captured_ends_its_capture() {
    let mut of: Installation = FIRST;
    // Whether the next descent is armed meanwhile, and whether the crew has taken that off.
    for (ends_when_changed, arms_next, takes_off) in [
        (true, false, false),
        (true, true, false),
        (true, true, true),
        (false, false, false),
        (false, true, false),
    ] {
        of.rules.descent.ends_when_changed = ends_when_changed;
        of.rules.descent.arms_next = arms_next;
        // By how much, whether the path leads to another end, and how far the aircraft is above it.
        for (change_ft, end, above_ft, changed) in [
            (-400.0, 3, None, Some((Vertical::Pitch, true))),
            (-400.0, 3, Some(300.0), Some((Vertical::Descent, false))),
            (0.5, 3, None, None),
            (-1_000.0, 4, None, None),
        ] {
            let mut flight = capturing(of, true);
            if takes_off {
                flight.press(Key::Descent).unwrap();
            }
            lead(&mut flight, |path| {
                path.target_ft += change_ft;
                (path.end, path.above_ft) = (end, above_ft);
            });
            let goes_on = (Vertical::DescentCapture, arms_next && !takes_off);
            let expected = changed.filter(|_| ends_when_changed).unwrap_or(goes_on);
            if changed.is_some_and(|(mode, _)| mode == Vertical::Descent) {
                flight.step();
            }
            assert_eq!(
                vertical(&flight),
                expected,
                "{ends_when_changed} {arms_next} {takes_off} {change_ft} {end}"
            );
            if expected != goes_on {
                assert_eq!(armed_altitude(&flight), Some(Vertical::DescentCapture));
            }
        }
    }
}

/// The same section, by its figure 7-18: with the capture of the altitude where one descent ends the
/// next one is armed by itself, beside the hold of that altitude. That it is not met before the hold
/// begins is assumed, and so is that nothing is armed where the plan has no other.
#[test]
fn the_next_descent_is_armed_while_the_end_of_one_is_captured() {
    let mut of: Installation = FIRST;
    for (arms_next, goes_on, is_armed) in [
        (true, true, true),
        (true, false, false),
        (false, true, false),
    ] {
        of.rules.descent.arms_next = arms_next;
        // The path leads to the next end before the hold begins, or a second after that.
        for is_early in [true, false] {
            let mut flight = capturing(of, goes_on);
            let case = (arms_next, goes_on, is_early);
            let next = |path: &mut DescentPath| {
                (path.end, path.target_ft) = (4, 1_600.0);
                path.above_ft = Some(5.0);
            };
            if is_early {
                lead(&mut flight, next);
            }
            flight.step();
            let captures = (Vertical::DescentCapture, is_armed);
            assert_eq!(vertical(&flight), captures, "{case:?}");
            given::climbs(&mut flight.inputs, 2_045.0, -200.0);
            flight.step();
            let holds = (Vertical::Altitude, is_armed);
            assert_eq!(vertical(&flight), holds, "{case:?}");
            if is_early {
                flight.step();
            } else {
                // The aircraft is still on the path that it has come down.
                fly_above(&mut flight, 10.0);
                fly_for(&mut flight, Duration::from_secs(1));
                assert_eq!(vertical(&flight), holds, "{case:?}");
                lead(&mut flight, next);
            }
            let begun = if is_armed {
                (Vertical::Descent, false)
            } else {
                holds
            };
            assert_eq!(vertical(&flight), begun, "{case:?}");
        }
    }
}

/// The key takes the next descent off while the altitude is captured, and arms it again. The capture
/// goes on. The guide does not say what the key does there.
#[test]
fn the_key_takes_the_next_descent_off_while_the_end_of_one_is_captured() {
    let mut of: Installation = FIRST;
    of.rules.descent.arms_next = true;
    // Whether the plan has a next descent, what the key answers, and what is armed then.
    for (goes_on, answers, is_armed) in [
        (true, [Ok(())].as_slice(), false),
        (true, &[Ok(()), Ok(())], true),
        (false, &[Err(Refusal::NoDescent)], false),
    ] {
        let mut flight = capturing(of, goes_on);
        let case = (goes_on, answers);
        for answer in answers {
            assert_eq!(flight.press(Key::Descent), *answer, "{case:?}");
        }
        fly_above(&mut flight, 10.0);
        fly_for(&mut flight, Duration::from_secs(1));
        let captures = (Vertical::DescentCapture, is_armed);
        assert_eq!(vertical(&flight), captures, "{case:?}");
        assert_eq!(armed_altitude(&flight), Some(Vertical::Altitude));
        given::climbs(&mut flight.inputs, 2_045.0, -200.0);
        fly_for(&mut flight, Duration::from_secs(1));
        let holds = (Vertical::Altitude, is_armed);
        assert_eq!(vertical(&flight), holds, "{case:?}");
    }
}

/// While the next descent is still to come, the end of the last one is no altitude ahead.
#[test]
fn the_altitude_of_the_last_descent_is_not_captured_again() {
    let mut of: Installation = FIRST;
    of.rules.descent.arms_next = true;
    let mut flight = capturing(of, true);
    given::climbs(&mut flight.inputs, 2_045.0, -200.0);
    flight.step();
    assert_eq!(vertical(&flight), (Vertical::Altitude, true));
    flight.press(Key::VerticalSpeed).unwrap();
    given::climbs(&mut flight.inputs, 2_300.0, 0.0);
    fly_above(&mut flight, 300.0);
    assert_eq!(vertical(&flight), (Vertical::VerticalSpeed, true));
    assert_eq!(armed_altitude(&flight), Some(Vertical::SelectedCapture));
    // With the next one there is an altitude ahead again.
    lead(&mut flight, |path| {
        (path.end, path.target_ft) = (4, 1_600.0);
        path.above_ft = None;
    });
    assert_eq!(armed_altitude(&flight), Some(Vertical::DescentCapture));
    // The key takes it off, as it does any that is armed.
    flight.press(Key::Descent).unwrap();
    assert_eq!(vertical(&flight), (Vertical::VerticalSpeed, false));
}

/// The crew climbs away from the end of a descent, by either key, and flies the same one again. The
/// guide does not have the case.
#[test]
fn a_descent_is_met_again_after_a_climb_away_from_its_end() {
    let mut of: Installation = FIRST;
    of.rules.descent.arms_next = true;
    for key in [Key::VerticalSpeed, Key::Airspeed] {
        let climbs = || {
            let mut flight = capturing(of, true);
            given::climbs(&mut flight.inputs, 2_045.0, -200.0);
            flight.step();
            flight.press(key).unwrap();
            given::climbs(&mut flight.inputs, 4_000.0, 0.0);
            lead(&mut flight, |path| path.above_ft = None);
            let director = flight.shown().director.unwrap();
            assert_ne!(director.vertical, Vertical::Altitude);
            assert!(director.vertical_armed.descent);
            flight
        };
        let captures = (Vertical::DescentCapture, true);
        // Along its path.
        let mut flight = climbs();
        fly_above(&mut flight, 0.0);
        assert_eq!(vertical(&flight), (Vertical::Descent, false), "{key:?}");
        given::climbs(&mut flight.inputs, 2_130.0, -800.0);
        flight.step();
        assert_eq!(vertical(&flight), captures, "{key:?}");
        // Beside its path, down to its altitude, which lies above the one that is selected.
        let mut flight = climbs();
        given::climbs(&mut flight.inputs, 2_130.0, -800.0);
        flight.step();
        assert_eq!(vertical(&flight), captures, "{key:?}");
    }
}

/// The path that the aircraft has come down is told until its end is passed. What is near the end of
/// it is no new descent.
#[test]
fn a_descent_is_not_met_again_about_its_end() {
    let mut of: Installation = FIRST;
    of.rules.descent.arms_next = true;
    let mut flight = descending(of);
    // A capture out of a steep descent begins far above the altitude.
    given::climbs(&mut flight.inputs, 2_630.0, -3_900.0);
    lead(&mut flight, |path| path.goes_on = true);
    assert_eq!(vertical(&flight), (Vertical::DescentCapture, true));
    given::climbs(&mut flight.inputs, 2_620.0, -3_900.0);
    fly_for(&mut flight, Duration::from_secs(1));
    assert_eq!(vertical(&flight), (Vertical::DescentCapture, true));
    // The hold of the altitude, with the aircraft carried away from it and back.
    for altitude_ft in [2_045.0, 2_600.0, 2_000.0] {
        given::climbs(&mut flight.inputs, altitude_ft, 0.0);
        fly_for(&mut flight, Duration::from_secs(1));
        assert_eq!(
            vertical(&flight),
            (Vertical::Altitude, true),
            "{altitude_ft}"
        );
    }
    // Another mode, as long as the aircraft is about there.
    flight.press(Key::VerticalSpeed).unwrap();
    for (altitude_ft, expected) in [
        (2_100.0, (Vertical::VerticalSpeed, true)),
        (2_490.0, (Vertical::VerticalSpeed, true)),
        (2_510.0, (Vertical::Descent, false)),
    ] {
        given::climbs(&mut flight.inputs, altitude_ft, 0.0);
        fly_for(&mut flight, Duration::from_secs(1));
        assert_eq!(vertical(&flight), expected, "{altitude_ft}");
    }
}

/// 190-02177-03_b, section 7.4: the crew can arm a descent at any time. It is met once nothing bars
/// it any more.
#[test]
fn a_descent_is_armed_while_it_is_barred_where_the_installation_says_so() {
    let mut of: Installation = FIRST;
    for (arms, bar, has_path, is_armed) in [
        (false, DescentBar::EndsAbove, true, false),
        (true, DescentBar::EndsAbove, true, true),
        (true, DescentBar::EndsAbove, false, true),
        (true, DescentBar::TooSteep, true, true),
        // These do not pass by themselves.
        (true, DescentBar::ParallelTrack, true, false),
        (true, DescentBar::TurnedOff, true, false),
    ] {
        let case = (arms, bar, has_path);
        of.rules.descent.is_armed_while_barred = arms;
        let mut flight = Flight::of(of);
        flight.inputs = given::with_descent(given::along_plan(0.0), Some(0.0), 1_500.0);
        flight.press(Key::Navigation).unwrap();
        let free = flight.inputs.descent;
        let descent = flight.inputs.descent.as_mut().unwrap();
        descent.barred = Some(bar);
        if !has_path {
            descent.path = None;
        }
        let pressed = flight.press(Key::Descent);
        flight.step();
        assert_eq!(vertical(&flight), (Vertical::Pitch, is_armed), "{case:?}");
        if !is_armed {
            assert_eq!(pressed, Err(Refusal::Descent(bar)), "{case:?}");
            continue;
        }
        fly_for(&mut flight, Duration::from_secs(5));
        assert_eq!(vertical(&flight), (Vertical::Pitch, true), "{case:?}");
        flight.inputs.descent = free;
        flight.step();
        assert_eq!(vertical(&flight), (Vertical::Descent, false), "{case:?}");
    }
}
