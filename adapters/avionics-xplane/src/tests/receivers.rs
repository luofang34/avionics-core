// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the receivers hear of the stations on the ground.

use avionics_base::readings::{
    Adf, Dme, Failure, Heard, Markers, NavSignal, State, UnitKind, Volts,
};
use avionics_base::time::Time;

use super::{Datarefs, close, installation};
use crate::datarefs::all;
use crate::record::MOST;
use crate::{DmeTuning, Installation, Sensors, Supplies, Supply};

const FREQUENCY: &str = "sim/cockpit2/radios/actuators/nav1_frequency_hz";
const POWER: &str = "sim/cockpit2/radios/actuators/nav1_power";
const COURSE: &str = "sim/cockpit2/radios/actuators/nav1_course_deg_mag_pilot";
const KIND: &str = "sim/cockpit2/radios/indicators/nav1_type";
const BEARING: &str = "sim/cockpit2/radios/indicators/nav1_bearing_deg_mag";
const DOTS: &str = "sim/cockpit2/radios/indicators/nav1_vdef_dots_pilot";
const FLAG: &str = "sim/cockpit2/radios/indicators/nav1_flag_glideslope_mech";
const HAS_DME: &str = "sim/cockpit2/radios/indicators/nav1_has_dme";
const FAR: &str = "sim/cockpit2/radios/indicators/nav1_dme_distance_nm";
const CLOSES: &str = "sim/cockpit2/radios/indicators/nav1_dme_speed_kts";
const OUTER: &str = "sim/cockpit2/radios/indicators/over_outer_marker";
const MIDDLE: &str = "sim/cockpit2/radios/indicators/over_middle_marker";
const INNER: &str = "sim/cockpit2/radios/indicators/over_inner_marker";

const TOLD: State = State::Failed(Failure::Told);
const VOR: f32 = 4.0;
const LOCALIZER: f32 = 8.0;
const WITH_SLOPE: f32 = 48.0;
const SLOPE: f32 = 32.0;

const fn at(millis: u64) -> Time {
    Time::from_micros(millis * 1_000)
}

/// X-Plane with these datarefs `set`.
fn xplane(set: &[(&str, f32)]) -> Datarefs {
    let mut datarefs = Datarefs::flying();
    for (path, value) in set {
        datarefs.set(path, *value);
    }
    datarefs
}

fn letters(datarefs: &mut Datarefs, text: &str) {
    for ident in ["nav1_nav_id", "nav1_dme_id", "dme_nav_id"] {
        for place in 0..4 {
            let path = format!("sim/cockpit2/radios/indicators/{ident}[{place}]");
            let letter = text.as_bytes().get(place).copied().unwrap_or_default();
            datarefs.set(&path, f32::from(letter));
        }
    }
}

/// What the first radio and the unit for distances hear at `millis`, and the markers.
fn hear(sensors: &mut Sensors, datarefs: &Datarefs, millis: u64) -> (NavSignal, Dme, Markers) {
    let sensed = sensors.sense_at(&datarefs.record(), at(millis));
    let readings = sensed.readings();
    let [signal, _] = readings.signals else {
        panic!("two radios");
    };
    let ([dme], [markers]) = (readings.dmes, readings.markers) else {
        panic!("both are fitted");
    };
    let units = [signal.from(), dme.from(), markers.from()].map(|from| from.unit());
    let kinds = [UnitKind::Nav, UnitKind::Dme, UnitKind::MarkerReceiver];
    assert_eq!(units.map(|unit| unit.kind), kinds);
    assert_eq!(units.map(|unit| unit.number), [1; 3]);
    let now = at(millis);
    (signal.read_at(now), dme.read_at(now), markers.read_at(now))
}

fn once(datarefs: &Datarefs) -> (NavSignal, Dme, Markers) {
    hear(&mut Sensors::new(datarefs.1), datarefs, 5_000)
}

fn signal(set: &[(&str, f32)]) -> NavSignal {
    once(&xplane(set)).0
}

/// On the inbound course 40 of a localizer, with the station at `bearing`.
fn localizer(bearing: f32) -> NavSignal {
    signal(&[
        (FREQUENCY, 11_030.0),
        (KIND, LOCALIZER),
        (COURSE, 40.0),
        (BEARING, bearing),
        (FLAG, 1.0),
    ])
}

#[test]
fn a_range_gives_the_radial_on_which_the_aircraft_is() {
    for (bearing, radial) in [(30.0, 210.0), (180.0, 0.0), (270.5, 90.5)] {
        let mut datarefs = xplane(&[(KIND, VOR), (BEARING, bearing), (FLAG, 1.0)]);
        letters(&mut datarefs, "ENO");
        let (signal, ..) = once(&datarefs);
        assert_eq!(signal.is_on.known(), Some(true));
        close(signal.khz, 113_950.0);
        assert_eq!(signal.heard.known(), Some(Heard::Vor));
        close(signal.radial, radial);
        assert_eq!(signal.letters.known().as_deref(), Some("ENO"));
        assert_eq!(signal.hears_slope.known(), Some(false));
        assert_eq!(signal.is_ambiguous.state(), State::NoData);
        assert_eq!(signal.beam.by.state(), State::NoData);
    }
}

/// The station lies to the right of the course where the beam does, and that is above zero. It goes
/// on far beyond the end of a scale, at two and a half degrees.
#[test]
fn the_beam_to_the_right_is_above_zero_and_not_cut_off() {
    for (bearing, scales) in [
        (41.0, 0.4),
        (39.0, -0.4),
        (42.5, 1.0),
        (65.0, 10.0),
        (15.0, -10.0),
    ] {
        let signal = localizer(bearing);
        assert_eq!(signal.heard.known(), Some(Heard::Localizer));
        close(signal.inbound, 40.0);
        close(signal.beam.by, scales);
        assert!(!signal.beam.is_least);
        assert_eq!(signal.radial.state(), State::NoData);
    }
}

/// Behind the station it lies the other way, and the beam keeps its side.
#[test]
fn behind_the_station_the_beam_keeps_its_side() {
    for (bearing, scales) in [(220.0, 0.0), (221.0, -0.4), (219.0, 0.4), (245.0, -10.0)] {
        close(localizer(bearing).beam.by, scales);
    }
}

#[test]
fn a_course_across_north_is_no_edge() {
    let across = |bearing| signal(&[(KIND, LOCALIZER), (COURSE, 359.0), (BEARING, bearing)]);
    close(across(1.5).beam.by, 1.0);
    close(across(356.5).beam.by, -1.0);
}

/// X-Plane's needle is above zero for down, and the glideslope above the aircraft is above zero.
#[test]
fn a_glideslope_above_is_above_zero_and_stops_at_the_end() {
    for (dots, scales, is_least) in [
        (-1.0, 0.4, false),
        (1.0, -0.4, false),
        (-2.4, 0.96, false),
        (-2.5, 1.0, true),
        (2.5, -1.0, true),
    ] {
        let signal = signal(&[(KIND, LOCALIZER + WITH_SLOPE), (DOTS, dots)]);
        assert_eq!(signal.hears_slope.known(), Some(true));
        close(signal.slope.by, scales);
        assert_eq!(signal.slope.is_least, is_least, "{dots}");
    }
}

#[test]
fn a_glideslope_can_be_there_alone_or_not_at_all() {
    let alone = signal(&[(KIND, SLOPE), (DOTS, -1.0)]);
    assert_eq!(alone.heard.known(), Some(Heard::Nothing));
    close(alone.slope.by, 0.4);
    let flagged = signal(&[(KIND, LOCALIZER + WITH_SLOPE), (DOTS, -1.0), (FLAG, 1.0)]);
    let without = signal(&[(KIND, LOCALIZER), (DOTS, -1.0)]);
    for none in [flagged, without] {
        assert_eq!(none.heard.known(), Some(Heard::Localizer));
        assert_eq!(none.hears_slope.known(), Some(false));
        assert_eq!(none.slope.by.state(), State::NoData);
    }
}

#[test]
fn no_station_a_failure_and_no_power_stay_apart() {
    let mut datarefs = xplane(&[(KIND, 0.0), (BEARING, 90.0), (FLAG, 1.0)]);
    letters(&mut datarefs, "ENO");
    let (nothing, ..) = once(&datarefs);
    assert_eq!(nothing.heard.known(), Some(Heard::Nothing));
    assert_eq!(nothing.letters.state(), State::NoData);
    let odd = signal(&[(KIND, f32::NAN)]);
    assert_eq!(odd.heard.state(), State::NoData);
    for fails in ["rel_nav1", "rel_navcom1"] {
        let path = format!("sim/operation/failures/{fails}");
        let failed = signal(&[(KIND, VOR), (&path, 6.0)]);
        assert_eq!(failed.is_on.known(), Some(true));
        for state in [
            failed.khz.state(),
            failed.heard.state(),
            failed.letters.state(),
            failed.radial.state(),
            failed.inbound.state(),
            failed.beam.by.state(),
            failed.hears_slope.state(),
            failed.slope.by.state(),
        ] {
            assert_eq!(state, TOLD, "{fails}");
        }
    }
    let off = signal(&[(KIND, VOR), (POWER, 0.0)]);
    assert_eq!(off.is_on.known(), Some(false));
    assert_eq!(
        (off.khz.state(), off.heard.state()),
        (State::NoData, State::NoData)
    );
}

/// A receiver for localizers that has failed takes nothing from a range, and one for glideslopes
/// nothing from a localizer.
#[test]
fn a_part_that_has_failed_takes_its_own_alone() {
    let localizer = ("sim/operation/failures/rel_loc", 6.0);
    let slope = ("sim/operation/failures/rel_gls", 6.0);
    let on_ils = [(FREQUENCY, 11_030.0), (COURSE, 40.0), (BEARING, 41.0)];
    let with = |set: &[(&str, f32)]| signal(&[&on_ils, set].concat());
    for kind in [LOCALIZER, 0.0] {
        let failed = with(&[(KIND, kind), localizer]);
        assert_eq!((failed.heard.state(), failed.beam.by.state()), (TOLD, TOLD));
        assert_eq!(failed.inbound.state(), TOLD);
    }
    let range = signal(&[(KIND, VOR), (BEARING, 90.0), localizer]);
    assert_eq!(range.heard.known(), Some(Heard::Vor));
    let nothing = signal(&[(KIND, 0.0), localizer]);
    assert_eq!(
        nothing.heard.known(),
        Some(Heard::Nothing),
        "a range's frequency"
    );
    let failed = with(&[(KIND, LOCALIZER + WITH_SLOPE), slope]);
    assert_eq!(
        (failed.hears_slope.state(), failed.slope.by.state()),
        (TOLD, TOLD)
    );
    close(failed.beam.by, 0.4);
}

/// X-Plane tells of the station before for some time after tuning.
#[test]
fn after_tuning_nothing_is_told_until_the_new_station_has_come() {
    let mut datarefs = xplane(&[(KIND, VOR), (BEARING, 30.0), (HAS_DME, 1.0)]);
    letters(&mut datarefs, "ENO");
    let mut sensors = Sensors::new(datarefs.1);
    let mut heard = |datarefs: &Datarefs, millis| {
        let (signal, dme, _) = hear(&mut sensors, datarefs, millis);
        assert_eq!(signal.is_on.known(), Some(true), "{millis}");
        assert_eq!(
            signal.heard.known().is_some(),
            dme.is_heard.known().is_some()
        );
        (signal.khz.valid().map(|khz| khz.0), signal.heard.known())
    };
    let (old, new) = (Some(113_950.0), Some(111_400.0));
    assert_eq!(heard(&datarefs, 1_000), (old, Some(Heard::Vor)), "at once");
    datarefs.set(FREQUENCY, 11_140.0);
    for millis in [1_020, 3_500, 11_019] {
        assert_eq!(heard(&datarefs, millis), (new, None), "{millis}");
    }
    assert_eq!(
        heard(&datarefs, 11_020),
        (new, Some(Heard::Vor)),
        "the same letters"
    );
    datarefs.set(FREQUENCY, 11_395.0);
    assert_eq!(heard(&datarefs, 12_000), (old, None));
    letters(&mut datarefs, "MXE");
    assert_eq!(heard(&datarefs, 13_999), (old, None), "the needles travel");
    assert_eq!(heard(&datarefs, 14_000), (old, Some(Heard::Vor)));
}

/// Without the letters nobody sees that the station before is still there.
#[test]
fn without_letters_the_new_station_is_awaited_for_longer() {
    let mut datarefs = xplane(&[(KIND, VOR), (HAS_DME, 1.0)]);
    letters(&mut datarefs, "ENO");
    datarefs.1.letters = false;
    let mut sensors = Sensors::new(datarefs.1);
    let mut heard = |datarefs: &Datarefs, millis| {
        let (signal, dme, _) = hear(&mut sensors, datarefs, millis);
        assert_eq!(signal.letters.state(), State::NoData);
        assert_eq!(dme.letters.state(), State::NoData);
        (signal.heard.known(), dme.is_heard.known())
    };
    let there = (Some(Heard::Vor), Some(true));
    assert_eq!(heard(&datarefs, 1_000), there);
    datarefs.set(FREQUENCY, 11_140.0);
    for millis in [2_000, 11_999] {
        assert_eq!(heard(&datarefs, millis), (None, None), "{millis}");
    }
    assert_eq!(heard(&datarefs, 12_000), there);
}

#[test]
fn a_distance_comes_with_its_letters_and_its_speed() {
    let mut datarefs = xplane(&[(HAS_DME, 1.0), (FAR, 12.5), (CLOSES, 118.0)]);
    letters(&mut datarefs, "ENO");
    let (_, dme, _) = once(&datarefs);
    close(dme.khz, 113_950.0);
    assert_eq!(dme.is_heard.known(), Some(true));
    assert_eq!(dme.letters.known().as_deref(), Some("ENO"));
    close(dme.distance, 12.5);
    close(dme.closing, 118.0);
    datarefs.set(HAS_DME, 0.0);
    let (_, none, _) = once(&datarefs);
    assert_eq!(none.is_heard.known(), Some(false));
    assert_eq!(
        (none.distance.state(), none.letters.state()),
        (State::NoData, State::NoData)
    );
    datarefs.set("sim/operation/failures/rel_dme", 6.0);
    let (_, failed, _) = once(&datarefs);
    assert_eq!(
        (failed.is_heard.state(), failed.distance.state()),
        (TOLD, TOLD)
    );
    datarefs.set(POWER, 0.0);
    let (_, off, _) = once(&datarefs);
    assert_eq!(
        (off.is_on.known(), off.is_heard.state()),
        (Some(false), State::NoData)
    );
}

/// One with a frequency of its own holds its station while the radio is tuned to another.
#[test]
fn a_unit_for_distances_can_have_its_own_frequency() {
    let own = Installation {
        dme: Some(DmeTuning::Own),
        ..installation()
    };
    let shown = "sim/cockpit2/radios/indicators";
    let mut datarefs = xplane(&[
        ("sim/cockpit2/radios/actuators/dme_frequency_hz", 11_140.0),
        ("sim/cockpit2/radios/actuators/dme_power", 1.0),
        (&format!("{shown}/dme_has_dme"), 1.0),
        (&format!("{shown}/dme_dme_distance_nm"), 7.0),
    ]);
    datarefs.1 = own;
    let (signal, dme, _) = once(&datarefs);
    close(dme.khz, 111_400.0);
    close(dme.distance, 7.0);
    assert!(!dme.is_of(signal.khz));
}

#[test]
fn each_marker_is_told_for_itself() {
    let told = |set: &[(&str, f32)]| {
        let (.., markers) = once(&xplane(set));
        [markers.outer, markers.middle, markers.inner].map(|marker| marker.known())
    };
    assert_eq!(told(&[]), [Some(false); 3]);
    assert_eq!(
        told(&[(OUTER, 1.0)]),
        [Some(true), Some(false), Some(false)]
    );
    assert_eq!(
        told(&[(MIDDLE, 1.0)]),
        [Some(false), Some(true), Some(false)]
    );
    assert_eq!(
        told(&[(INNER, 1.0)]),
        [Some(false), Some(false), Some(true)]
    );
    let (.., failed) = once(&xplane(&[("sim/operation/failures/rel_marker", 6.0)]));
    assert_eq!(
        [failed.outer, failed.middle, failed.inner].map(|m| m.state()),
        [TOLD; 3]
    );
}

#[test]
fn what_has_no_power_says_so() {
    let least = Volts(9.0);
    let supply = Some(Supply { buses: &[2], least });
    let mut datarefs = xplane(&[(KIND, VOR), (HAS_DME, 1.0), (OUTER, 1.0)]);
    datarefs.1.supplies = Supplies {
        navs: [supply; 2],
        dme: supply,
        markers: supply,
        ..Supplies::UNSAID
    };
    for (volts, is_on) in [(8.9, false), (9.0, true)] {
        datarefs.set("sim/cockpit2/electrical/bus_volts[1]", volts);
        let (signal, dme, markers) = once(&datarefs);
        let on = [signal.is_on, dme.is_on, markers.is_on].map(|is_on| is_on.known());
        assert_eq!(on, [Some(is_on); 3], "{volts}");
        let heard = [
            signal.heard.state(),
            dme.is_heard.state(),
            markers.outer.state(),
        ];
        assert!(heard.iter().all(|heard| (*heard == State::Valid) == is_on));
    }
}

/// What the receivers add to what one datagram has to hold.
#[test]
fn receivers_that_are_not_fitted_are_not_asked_for() {
    let without = Installation {
        navs: 0,
        dme: None,
        markers: false,
        ..installation()
    };
    let (some, more) = (all(&without).len(), all(&installation()).len());
    assert_eq!(more - some, 2 * 9 + 2 + 7 + 1 + 3 + 1);
    let without_letters = Installation {
        letters: false,
        ..installation()
    };
    assert_eq!(more - all(&without_letters).len(), 3 * 4);
    let own = Installation {
        dme: Some(DmeTuning::Own),
        ..installation()
    };
    assert_eq!(all(&own).len(), more + 2);
    assert!(all(&own).len() <= MOST);
    let mut datarefs = Datarefs::flying();
    datarefs.1 = without;
    let sensed = Sensors::new(without).sense_at(&datarefs.record(), at(1_000));
    let readings = sensed.readings();
    assert!(readings.signals.is_empty() && readings.dmes.is_empty());
    assert!(readings.markers.is_empty() && readings.adfs.is_empty());
}

#[test]
fn an_adf_tells_what_it_hears_and_adds_its_datarefs() {
    let base = all(&installation()).len();
    let with_adf = Installation {
        adf: true,
        ..installation()
    };
    let with_adf_no_letters = Installation {
        adf: true,
        letters: false,
        ..installation()
    };
    let no_letters = Installation {
        letters: false,
        ..installation()
    };
    assert_eq!(all(&with_adf).len() - base, 8);
    assert_eq!(all(&with_adf_no_letters).len() - all(&no_letters).len(), 4);

    let mut datarefs = Datarefs::flying();
    datarefs.1 = with_adf;
    datarefs.set("sim/cockpit2/radios/actuators/adf1_frequency_hz", 350.0);
    datarefs.set("sim/cockpit2/radios/actuators/adf1_power", 1.0);
    datarefs.set(
        "sim/cockpit2/radios/indicators/adf1_relative_bearing_deg",
        -45.0,
    );
    for (place, byte) in b"NDB\0".iter().enumerate() {
        let path = format!("sim/cockpit2/radios/indicators/adf1_nav_id[{place}]");
        datarefs.set(&path, f32::from(*byte));
    }
    let read = |fitted: Installation, d: &Datarefs| -> Adf {
        let sensed = Sensors::new(fitted).sense_at(&d.record(), at(1_000));
        let [msg] = sensed.readings().adfs else {
            panic!("one adf message");
        };
        assert_eq!(msg.from().unit().kind, UnitKind::Adf);
        msg.read_at(at(1_000))
    };
    let heard = read(with_adf, &datarefs);
    assert_eq!(heard.is_on.known(), Some(true));
    assert_eq!(heard.is_heard.known(), Some(true));
    close(heard.khz, 350.0);
    assert_eq!(heard.letters.known().as_deref(), Some("NDB"));
    close(heard.relative_bearing, 315.0);

    // Without letters there is no signal flag, so neither heard nor bearing is trusted.
    let blind = read(with_adf_no_letters, &datarefs);
    assert_eq!(blind.is_heard.state(), State::NoData);
    assert_eq!(blind.relative_bearing.state(), State::NoData);

    // Empty identifier means no beacon answers.
    for place in 0..4 {
        let path = format!("sim/cockpit2/radios/indicators/adf1_nav_id[{place}]");
        datarefs.set(&path, 0.0);
    }
    let silent = read(with_adf, &datarefs);
    assert_eq!(silent.is_heard.known(), Some(false));
    assert_eq!(silent.relative_bearing.state(), State::NoData);

    // Power off and failure.
    datarefs.set("sim/cockpit2/radios/actuators/adf1_power", 0.0);
    assert_eq!(read(with_adf, &datarefs).is_on.known(), Some(false));
    datarefs.set("sim/cockpit2/radios/actuators/adf1_power", 1.0);
    datarefs.set("sim/operation/failures/rel_adf1", 6.0);
    let failed = read(with_adf, &datarefs);
    assert_eq!(failed.is_heard.state(), TOLD);
    assert_eq!(failed.relative_bearing.state(), TOLD);
}
