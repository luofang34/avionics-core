// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the receivers hear of the stations on the ground.

use super::*;
use crate::memory::Ident;

fn khz(value: f64) -> Reading<Kilohertz> {
    Reading::measured(value, range((108_000.0, 118_000.0)))
}

fn letters(text: &str) -> Reading<Ident> {
    Reading::told(Ident::new(text).expect("short letters"))
}

fn deflection() -> Deflection {
    Deflection {
        by: whole(),
        is_least: true,
    }
}

/// All that can be there at once, which no station sends.
fn signal() -> NavSignal {
    NavSignal {
        khz: khz(110_300.0),
        is_on: Reading::told(true),
        heard: Reading::told(Heard::Localizer),
        letters: letters("ITST"),
        radial: whole(),
        inbound: whole(),
        beam: deflection(),
        is_ambiguous: Reading::told(false),
        hears_slope: Reading::told(true),
        slope: deflection(),
    }
}

fn dme() -> Dme {
    Dme {
        khz: khz(110_300.0),
        is_on: Reading::told(true),
        is_heard: Reading::told(true),
        letters: letters("ITST"),
        distance: whole(),
        closing: whole(),
    }
}

fn adf() -> Adf {
    Adf {
        khz: Reading::measured(350.0, range((190.0, 1_750.0))),
        is_on: Reading::told(true),
        is_heard: Reading::told(true),
        letters: letters("NDB"),
        relative_bearing: whole(),
    }
}

#[test]
fn every_reading_of_a_signal_grows_old() {
    grows_old(signal(), |told| {
        [
            told.khz.state(),
            told.is_on.state(),
            told.heard.state(),
            told.letters.state(),
            told.radial.state(),
            told.inbound.state(),
            told.beam.by.state(),
            told.is_ambiguous.state(),
            told.hears_slope.state(),
            told.slope.by.state(),
        ]
    });
    grows_old(dme(), |told| {
        [
            told.khz.state(),
            told.is_on.state(),
            told.is_heard.state(),
            told.letters.state(),
            told.distance.state(),
            told.closing.state(),
        ]
    });
    grows_old(adf(), |told| {
        [
            told.khz.state(),
            told.is_on.state(),
            told.is_heard.state(),
            told.letters.state(),
            told.relative_bearing.state(),
        ]
    });
    let markers = Markers {
        is_on: Reading::told(true),
        outer: Reading::told(true),
        middle: Reading::told(false),
        inner: Reading::told(false),
    };
    grows_old(markers, |told| {
        let (middle, inner) = (told.middle.state(), told.inner.state());
        [told.is_on.state(), told.outer.state(), middle, inner]
    });
}

#[test]
fn a_signal_belongs_to_the_frequency_it_was_heard_on() {
    let (heard, distance) = (signal(), dme());
    for (tuned, is_of) in [
        (khz(110_300.0), true),
        (khz(110_300.000_01), true),
        (khz(110_350.0), false),
        (khz(110_250.0), false),
        (Reading::no_data(), false),
        (Reading::failed(Failure::Told), false),
        (khz(f64::NAN), false),
    ] {
        assert_eq!(heard.is_of(tuned), is_of, "{tuned:?}");
        assert_eq!(distance.is_of(tuned), is_of, "{tuned:?}");
    }
    let unknown = NavSignal::default();
    assert!(!unknown.is_of(khz(110_300.0)));
    assert!(!unknown.is_of(Reading::no_data()), "neither is known");
    assert!(!Dme::default().is_of(Reading::no_data()));
    let adf_khz = |value| Reading::measured(value, range((190.0, 1_750.0)));
    assert!(adf().is_of(adf_khz(350.0)));
    assert!(!adf().is_of(adf_khz(351.0)));
    assert!(!Adf::default().is_of(adf_khz(350.0)));
    assert!(!Adf::default().is_of(Reading::no_data()));
}

/// No station, a failed receiver, one that nobody speaks of and one without power.
#[test]
fn the_reasons_for_no_signal_stay_apart() {
    let nothing = NavSignal {
        is_on: Reading::told(true),
        heard: Reading::told(Heard::Nothing),
        hears_slope: Reading::told(false),
        ..NavSignal::default()
    };
    let failed = NavSignal {
        is_on: Reading::told(true),
        heard: Reading::failed(Failure::Told),
        ..NavSignal::default()
    };
    let off = NavSignal {
        is_on: Reading::told(false),
        ..NavSignal::default()
    };
    let all = [nothing, failed, NavSignal::default(), off].map(|signal| {
        let read = message(signal).read_at(AT);
        (read.is_on.known(), read.heard.state(), read.heard.known())
    });
    let expected = [
        (Some(true), State::Valid, Some(Heard::Nothing)),
        (Some(true), State::Failed(Failure::Told), None),
        (None, State::NoData, None),
        (Some(false), State::NoData, None),
    ];
    assert_eq!(all, expected);
    let silent = message(nothing).read_at(after(Duration::from_secs(2)));
    assert_eq!(silent.heard.state(), State::Failed(Failure::Silent));
}

/// Two frequencies at one receiver, and a glideslope without a localizer.
#[test]
fn a_receiver_can_tell_of_two_frequencies() {
    let slope_alone = NavSignal {
        heard: Reading::told(Heard::Nothing),
        inbound: Reading::no_data(),
        beam: Deflection::default(),
        ..signal()
    };
    let standby = NavSignal {
        khz: khz(113_950.0),
        heard: Reading::told(Heard::Vor),
        letters: Reading::no_data(),
        ..NavSignal::default()
    };
    let one = |body| Message::measured(AT, UnitKind::Nav, 1, body);
    let signals = [one(slope_alone), one(standby)];
    let readings = Readings {
        signals: &signals,
        ..Readings::NONE
    };
    let on = |tuned| {
        let mut read = readings.signals.iter().map(|signal| signal.read_at(AT));
        read.find(|signal| signal.is_of(khz(tuned)))
    };
    let active = on(110_300.0).expect("the one in use");
    assert_eq!(active.heard.known(), Some(Heard::Nothing));
    assert_eq!(active.slope.by.state(), State::Valid);
    let standby = on(113_950.0).expect("the one waiting");
    assert_eq!(standby.heard.known(), Some(Heard::Vor));
    assert_eq!(standby.letters.known(), None, "heard and not identified");
    assert_eq!(on(108_000.0), None);
}

/// A needle beyond its scale is told so, and its degrees are nominal ones.
#[test]
fn a_deflection_is_not_cut_off_and_its_degrees_are_nominal() {
    let by = |value| Deflection {
        by: Reading::measured(value, range((-100.0, 100.0))),
        is_least: false,
    };
    let signal = NavSignal {
        beam: by(-4.0),
        slope: by(0.5),
        ..signal()
    };
    assert_eq!(signal.beam.by.valid(), Some(FullScales(-4.0)));
    assert_eq!(signal.nominal_beam().valid(), Some(Degrees(-10.0)));
    assert_eq!(signal.nominal_slope().valid(), Some(Degrees(0.35)));
    let failed = NavSignal {
        beam: by(f64::NAN),
        slope: Deflection::default(),
        ..signal
    };
    let state = failed.nominal_beam().state();
    assert_eq!(state, State::Failed(Failure::NotFinite));
    assert_eq!(failed.nominal_slope().state(), State::NoData);
}
