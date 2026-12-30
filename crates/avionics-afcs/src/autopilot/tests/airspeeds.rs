// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the airspeed does to the way up and down: 190-02177-03_b, sections 7.4 and 7.6.

use core::time::Duration;

use avionics_base::cause::{AutopilotCause, What};

use super::flight::Flight;
use super::given;
use crate::installation::Installation;
use crate::installation::tests::decks::FIRST;
use crate::keys::Key;
use crate::modes::{Lateral, Vertical, VerticalModes};
use crate::shown::{SetBack, SpeedLimit, SpeedShown};

/// The aircraft flies level in these tests, at this altitude and with the nose so high.
const LEVEL_FT: f64 = 3_000.0;
const NOSE_DEG: f64 = 2.0;

fn flies_at(flight: &mut Flight, airspeed_kt: f64) {
    given::airs(&mut flight.inputs, [LEVEL_FT, 0.0], [airspeed_kt, 0.0]);
}

/// How much higher than now the nose is to be in the end.
fn asked_up_deg(flight: &mut Flight) -> f64 {
    for _ in 0..500 {
        flight.step();
    }
    let director = flight.shown().director.unwrap();
    director.commands.unwrap().pitch_deg - NOSE_DEG
}

/// Section 7.4, "Flight Level Change Mode": the aircraft keeps the altitude until the power or the
/// airspeed that is kept is changed, and neither climbs nor descends away from the selected one.
#[test]
fn an_airspeed_leads_away_from_the_selected_altitude_only_where_the_installation_says_so() {
    let mut of: Installation = FIRST;
    for (to_go_ft, faster_kt, leads_away) in [
        (Some(1_000.0), -10.0, true),
        (Some(1_000.0), 10.0, false),
        (Some(-1_000.0), -10.0, false),
        (Some(-1_000.0), 10.0, true),
        (Some(25.0), 10.0, false),
        (Some(-25.0), -10.0, false),
        (Some(0.0), -10.0, true),
        (Some(0.0), 10.0, true),
        (None, -10.0, false),
        (None, 10.0, false),
    ] {
        for never_away in [false, true] {
            of.rules.airspeed_never_leads_away = never_away;
            let mut flight = Flight::of(of);
            flies_at(&mut flight, 100.0);
            flight.inputs.selected.altitude_ft = to_go_ft.map(|to_go| LEVEL_FT + to_go);
            flight.press(Key::Airspeed).unwrap();
            flies_at(&mut flight, 100.0 + faster_kt);
            let up_deg = asked_up_deg(&mut flight);
            let case = (to_go_ft, faster_kt, never_away, up_deg);
            let vertical = flight.shown().director.unwrap().vertical;
            assert_eq!(vertical, Vertical::Airspeed, "{case:?}");
            if leads_away && never_away {
                assert!(up_deg.abs() < 1e-9, "{case:?}");
            } else {
                assert!(up_deg * faster_kt > 5.0, "{case:?}");
            }
        }
    }
}

/// What is shown while the nose goes up or down for the airspeed.
fn acts(limit: SpeedLimit) -> SpeedShown {
    SpeedShown {
        beyond: Some(limit),
        acts: true,
        ..SpeedShown::default()
    }
}

/// Section 7.6, "Overspeed Protection": it is for some of the modes, and the director shows it to a
/// pilot who flies by hand too.
#[test]
fn the_nose_goes_up_for_the_fastest_airspeed_in_the_modes_of_the_installation() {
    let mut of: Installation = FIRST;
    let both = VerticalModes::NONE
        .and(Vertical::Pitch)
        .and(Vertical::VerticalSpeed);
    for (modes, by_hand) in [
        (VerticalModes::ALL, false),
        (both, false),
        (VerticalModes::ALL, true),
        (both, true),
    ] {
        of.speeds.fast.modes = modes;
        of.speeds.fast.by_hand = by_hand;
        for engages in [false, true] {
            let mut flight = Flight::of(of);
            flies_at(&mut flight, 160.0);
            let key = if engages {
                Key::Autopilot
            } else {
                Key::Director
            };
            flight.press(key).unwrap();
            for (key, mode) in [
                (None, Vertical::Pitch),
                (Some(Key::VerticalSpeed), Vertical::VerticalSpeed),
                (Some(Key::Altitude), Vertical::Altitude),
            ] {
                if let Some(key) = key {
                    flight.press(key).unwrap();
                }
                let up_deg = asked_up_deg(&mut flight);
                let shown = flight.shown();
                assert_eq!(shown.director.unwrap().vertical, mode);
                let is_kept_slow = modes.has(mode) && (engages || by_hand);
                let case = (mode, by_hand, engages, up_deg);
                if is_kept_slow {
                    assert_eq!(shown.speed, acts(SpeedLimit::Fastest), "{case:?}");
                    assert!(up_deg > 0.5, "{case:?}");
                } else {
                    assert_eq!(shown.speed, SpeedShown::default(), "{case:?}");
                    assert!(up_deg.abs() < 0.5, "{case:?}");
                }
            }
        }
    }
}

/// Section 7.6, "Underspeed Protection": the crew is told when the trend of the airspeed comes to
/// the slowest one, and once more when the airspeed does. A small swing takes neither back.
#[test]
fn the_crew_is_told_of_a_low_airspeed_before_the_nose_goes_down() {
    let mut of: Installation = FIRST;
    let slow = of.speeds.slow.as_mut().unwrap();
    slow.rule.told_at_kt = 62.0;
    slow.rule.told_ahead = Some(Duration::from_secs(6));
    let nears = SpeedShown {
        nears_slowest: true,
        ..SpeedShown::default()
    };
    let is_slow = SpeedShown {
        beyond: Some(SpeedLimit::Slowest),
        ..SpeedShown::default()
    };
    let nothing = SpeedShown::default();
    let slows = acts(SpeedLimit::Slowest);
    for engages in [true, false] {
        let mut flight = Flight::of(of);
        let key = if engages {
            Key::Autopilot
        } else {
            Key::Director
        };
        flight.press(key).unwrap();
        for (airspeed_kt, change_kt_s, expected) in [
            (70.0, -1.2, nothing),
            (70.0, -1.4, nears),
            (70.0, -1.2, nears),
            (70.0, -1.1, nothing),
            (62.5, 0.0, nothing),
            (62.0, 0.0, is_slow),
            (62.5, 0.0, is_slow),
            (63.0, 0.0, nothing),
            (63.0, -0.5, nears),
            (60.0, -0.5, slows),
            (65.5, 1.0, slows),
            (66.0, 1.0, nothing),
        ] {
            let level = [LEVEL_FT, 0.0];
            given::airs(&mut flight.inputs, level, [airspeed_kt, change_kt_s]);
            flight.step();
            let expected = if engages { expected } else { nothing };
            let case = (airspeed_kt, change_kt_s);
            assert_eq!(flight.shown().speed, expected, "{case:?}");
            let told = |cause| {
                let causes = flight.causes();
                let mut causes = causes.iter();
                causes.any(|held| held.what() == What::Autopilot(cause))
            };
            let causes = [AutopilotCause::NearsSlowest, AutopilotCause::TooSlow].map(told);
            let is_slow = expected.beyond.is_some();
            assert_eq!(causes, [expected.nears_slowest, is_slow], "{case:?}");
        }
    }
}

/// Section 7.6, "Underspeed Protection": the modes go back to armed while the nose is down, the
/// wings level where both do, and all goes on when the aircraft is fast enough.
#[test]
fn a_low_airspeed_sets_the_modes_back_until_it_has_ended() {
    let mut of: Installation = FIRST;
    for sets_back in [None, Some(SetBack::Vertical), Some(SetBack::Both)] {
        of.speeds.slow.as_mut().unwrap().rule.sets_back = sets_back;
        let mut flight = Flight::of(of);
        flight.press(Key::Autopilot).unwrap();
        flight.press(Key::Heading).unwrap();
        flight.press(Key::VerticalSpeed).unwrap();
        given::heads_to(&mut flight.inputs, given::MAGNETIC_EAST_DEG - 30.0);
        for (airspeed_kt, is_slow) in [(80.0, false), (60.0, true), (65.0, true), (66.0, false)] {
            flies_at(&mut flight, airspeed_kt);
            let up_deg = asked_up_deg(&mut flight);
            let director = flight.shown().director.unwrap();
            let case = (sets_back, airspeed_kt);
            let modes = (director.lateral, director.vertical);
            assert_eq!(modes, (Lateral::Heading, Vertical::VerticalSpeed));
            assert_eq!(director.set_back, sets_back.filter(|_| is_slow), "{case:?}");
            let roll_deg = director.commands.unwrap().roll_deg;
            let is_level = is_slow && sets_back == Some(SetBack::Both);
            assert_eq!(roll_deg == 0.0, is_level, "{case:?}: {roll_deg}");
            assert_eq!(up_deg < -0.1, airspeed_kt == 60.0, "{case:?}: {up_deg}");
        }
    }
}

/// What was found out of a localizer until then is right afterwards too: the wings were level, so
/// that the aircraft did not come nearer says nothing of the wind.
#[test]
fn a_low_airspeed_does_not_change_what_is_known_of_a_localizer() {
    let mut of: Installation = FIRST;
    of.speeds.slow.as_mut().unwrap().rule.sets_back = Some(SetBack::Both);
    let asked_deg = [0, 3_000].map(|slow_steps| {
        let mut flight = Flight::of(of);
        flight.inputs = given::by_localizer(0.02, 0.0);
        flight.press(Key::Autopilot).unwrap();
        flight.press(Key::Approach).unwrap();
        for (airspeed_kt, steps) in [(90.0, 200), (55.0, slow_steps), (90.0, 200)] {
            flies_at(&mut flight, airspeed_kt);
            for _ in 0..steps {
                flight.step();
            }
        }
        let director = flight.shown().director.unwrap();
        assert_eq!(director.lateral, Lateral::Localizer);
        director.commands.unwrap().roll_deg
    });
    let [straight_deg, after_deg] = asked_deg;
    assert!(straight_deg.abs() > 0.1, "{straight_deg}");
    assert!((straight_deg - after_deg).abs() < 0.01, "{asked_deg:?}");
}
