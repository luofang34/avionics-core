// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use super::*;

const NOON: f32 = 20_000.0;
const DUSK: f32 = 30.0;
const NIGHT: f32 = 0.01;

#[test]
fn a_unit_is_dimmed_with_the_light_on_the_panel_but_stays_readable() {
    let [noon, dusk, night] = [NOON, DUSK, NIGHT].map(by_photocell);
    assert_eq!((noon, night), (1.0, DIMMEST));
    assert!((0.3..0.5).contains(&dusk), "{dusk}");
    for unknown in [f32::NAN, f32::NEG_INFINITY] {
        assert_eq!(by_photocell(unknown), DIMMEST);
    }
}

/// What follows the photocell looks the same to the crew at every hour, though it gives off a
/// twentieth of its light at night.
#[test]
fn the_eye_gets_used_to_the_dark_as_the_photocell_does() {
    for lux in [NOON, DUSK, NIGHT] {
        assert_eq!(seen(by_photocell(lux), Some(lux)), 1.0, "{lux} lx");
    }
}

/// A backlight that was turned down by hand for the night cannot be read by day.
#[test]
fn a_light_set_by_hand_looks_darker_the_lighter_the_cockpit_is() {
    let looks = |lux| seen(0.1, Some(lux));
    assert_eq!(looks(NOON), 0.1);
    assert!((0.1..1.0).contains(&looks(DUSK)));
    assert_eq!(looks(NIGHT), 1.0);
    assert_eq!(seen(0.1, None), 0.1, "nobody tells of it");
    assert_eq!(seen(0.0, Some(NIGHT)), 0.0, "it is off");
}

/// Set to a line of 28 volts or to one of 14.
#[test]
fn a_unit_follows_the_dimmer_of_the_cockpit_by_the_volts_of_its_line() {
    for full in [28.0, 14.0] {
        let at = |share: f64| by_dimmer(Volts(share * full), Volts(full));
        assert_eq!([0.0, 0.25, 0.5, 1.0].map(at), [0.0, 0.25, 0.5, 1.0]);
        assert_eq!(at(1.02), 1.0, "a generator gives more than the battery");
    }
}

#[test]
fn what_is_no_voltage_gives_no_light() {
    let full = Volts(28.0);
    for line in [f64::NAN, f64::INFINITY, -1.0] {
        assert_eq!(by_dimmer(Volts(line), full), 0.0, "{line}");
    }
    for full in [0.0, -28.0, f64::NAN] {
        assert_eq!(by_dimmer(Volts(-28.0), Volts(full)), 0.0, "{full}");
        assert_eq!(by_dimmer(Volts(28.0), Volts(full)), 0.0, "{full}");
    }
}
