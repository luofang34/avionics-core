// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the airspeed does to the way up and down: 190-02177-03_b, sections 7.4 and 7.6.

use super::flight::Flight;
use super::given;
use crate::installation::Installation;
use crate::installation::tests::decks::FIRST;
use crate::keys::Key;
use crate::modes::Vertical;

/// The aircraft flies level in these tests, at this altitude and with the nose so high.
const LEVEL_FT: f64 = 3_000.0;
const NOSE_DEG: f64 = 2.0;

fn flies_at(flight: &mut Flight, airspeed_kt: f64) {
    given::airs(&mut flight.inputs, [LEVEL_FT, 0.0], airspeed_kt);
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
