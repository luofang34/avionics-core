// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the receivers hear of the stations on the ground.
//!
//! X-Plane tells where a station lies and not on which radial the aircraft is. The radial here is
//! the other way round of that bearing. Whether X-Plane counts it from the north of the station or
//! from the magnetic north where the aircraft is, was not measured.
//!
//! The deflection by a localizer is worked out of an angle, that between the bearing and the
//! course, as X-Plane's needle goes no further than its stop. That by a glideslope is told only by
//! the needle.
//!
//! X-Plane has a flag that a course leads neither to a station nor from it, but it goes by the
//! course that is selected in X-Plane. So [`NavSignal::is_ambiguous`] has no data here.

use core::time::Duration;

use avionics_base::earth::{wrap_180, wrap_360};
use avionics_base::memory::Ident;
use avionics_base::readings::{
    Adf, Bearing, Deflection, Dme, Fact, Failure, FullScales, Heard, Kilohertz, Markers, NavSignal,
    Quantity, Range, Reading,
};
use avionics_base::time::Time;
use avionics_base::tuning::ADF_KHZ;

use super::{Standing, reading};
use crate::datarefs::receivers::{
    ADF_FAILS, Adf as AdfPart, DME_FAILS, Dme as DmePart, LETTERS, LOCALIZER_FAILS, MARKERS,
    MARKERS_FAIL, SLOPE_FAILS, Signal,
};
use crate::datarefs::{Part, RADIOS, Radio};
use crate::installation::{DmeTuning, Ranges};
use crate::record::Record;

/// The kinds of station that X-Plane adds up.
const VOR: u32 = 4;
const LOCALIZER: u32 = 8 | 16;
const SLOPE: u32 = 32;
/// At so many dots the needle of the glideslope stands at its stop, which is the full scale.
const DOTS: f64 = 2.5;
/// How near to it counts as there: more than four bytes lose, and less than anybody sees.
const NEAR: f64 = 1e-3;
/// X-Plane's needles travel for so long to another station.
const TRAVEL: Duration = Duration::from_secs(2);
/// It goes on telling of the station before for some seconds. If the same letters are still there
/// after this long, the station on the new frequency has them too.
const SAME_STATION: Duration = Duration::from_secs(10);
/// No station answers from so far away, nautical miles, and nobody is so fast, knots.
const FARTHEST_NM: f64 = 1_000.0;
const FASTEST_KT: f64 = 10_000.0;

/// What is remembered of the receivers from one record to the next.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Receivers {
    /// Whether the letters of the stations are read.
    has_letters: bool,
    navs: [Station; RADIOS],
    dme: Station,
    adf: Station,
}

/// The station that a receiver is told to hear.
#[derive(Debug, Clone, PartialEq, Default)]
struct Station {
    khz: Option<f64>,
    letters: Option<Ident>,
    /// When it was tuned to another one, and the letters of that before, while it is awaited.
    tuned: Option<(Time, Option<Ident>)>,
}

impl Station {
    /// Whether what X-Plane tells at `at` is of the station on `khz`, and not of the one before.
    /// Where the letters are not `read` it can be that one for as long as with the same letters.
    fn has_come(
        &mut self,
        khz: Option<f64>,
        (read, letters): (bool, Option<Ident>),
        at: Time,
    ) -> bool {
        if self.khz.is_some() && self.khz != khz {
            self.tuned = Some((at, self.letters));
        }
        self.khz = khz;
        self.letters = letters;
        let Some((since, before)) = self.tuned else {
            return true;
        };
        let is_same = !read || (before.is_some() && before == letters);
        let patience = if is_same { SAME_STATION } else { TRAVEL };
        let waits = at.since(since).is_some_and(|waited| waited < patience);
        if !waits {
            self.tuned = None;
        }
        !waits
    }
}

impl Receivers {
    pub(super) fn new(has_letters: bool) -> Self {
        Self {
            has_letters,
            navs: Default::default(),
            dme: Station::default(),
            adf: Station::default(),
        }
    }

    /// What radio `index`, which is `standing` so, hears on the frequency `khz` that it says.
    pub(super) fn signal(
        &mut self,
        record: &Record,
        at: Time,
        (index, standing, khz): (usize, Standing, Reading<Kilohertz>),
        ranges: &Ranges,
    ) -> NavSignal {
        let letters = letters(record, |letter| Signal::Letter(letter).of(index));
        let tuned = record.number(&Radio::Nav.of(Part::Active, index));
        let tuned = tuned.map(|value| value * Radio::Nav.khz());
        let has_letters = self.has_letters;
        let station = self.navs.get_mut(index);
        let has_come =
            station.is_some_and(|station| station.has_come(tuned, (has_letters, letters), at));
        let on = NavSignal {
            khz,
            is_on: Reading::told(true),
            ..NavSignal::default()
        };
        match standing {
            Standing::Off => NavSignal {
                is_on: Reading::told(false),
                ..NavSignal::default()
            },
            Standing::Failed => failed(khz),
            Standing::Works if has_come => {
                let letters = told(letters);
                received(record, index, NavSignal { letters, ..on }, ranges.bearing)
            }
            Standing::Works => on,
        }
    }

    /// What the unit hears that measures distances and is tuned by `tuning`.
    pub(super) fn distance(
        &mut self,
        record: &Record,
        at: Time,
        (tuning, is_fed): (DmeTuning, bool),
        range: Range<Kilohertz>,
    ) -> Dme {
        let number = |part: DmePart| record.number(&part.of(tuning));
        let letters = letters(record, |letter| DmePart::Letter(letter).of(tuning));
        let khz = number(DmePart::Frequency).filter(|khz| *khz != 0.0);
        let khz = khz.map(|khz| khz * Radio::Nav.khz());
        let has_come = (self.dme).has_come(khz, (self.has_letters, letters), at);
        if !is_fed || number(DmePart::Power) == Some(0.0) {
            return Dme {
                is_on: Reading::told(false),
                ..Dme::default()
            };
        }
        let has_failed = record.has_failed(DME_FAILS);
        let on = Dme {
            khz: reading(false, khz, range),
            is_on: Reading::told(true),
            ..Dme::default()
        };
        if has_failed {
            return Dme {
                is_heard: Reading::failed(Failure::Told),
                letters: Reading::failed(Failure::Told),
                distance: Reading::failed(Failure::Told),
                closing: Reading::failed(Failure::Told),
                ..on
            };
        }
        let is_heard = number(DmePart::IsHeard).filter(|_| has_come && khz.is_some());
        let is_heard = is_heard.map(|heard| heard != 0.0);
        let on = Dme {
            is_heard: told(is_heard),
            ..on
        };
        if is_heard != Some(true) {
            return on;
        }
        let value = |part: DmePart| record.value(&part.of(tuning));
        Dme {
            letters: told(letters),
            distance: within(value(DmePart::Distance), 0.0, FARTHEST_NM),
            closing: within(value(DmePart::Closing), -FASTEST_KT, FASTEST_KT),
            ..on
        }
    }

    /// What the first automatic direction finder hears.
    pub(super) fn adf(
        &mut self,
        record: &Record,
        at: Time,
        is_fed: bool,
        bearing_range: Range<Bearing>,
    ) -> Adf {
        let number = |part: AdfPart| record.number(&part.of());
        let letters = letters(record, |letter| AdfPart::Letter(letter).of());
        let khz = number(AdfPart::Frequency).filter(|khz| *khz != 0.0);
        let has_come = (self.adf).has_come(khz, (self.has_letters, letters), at);
        if !is_fed || number(AdfPart::Power) == Some(0.0) {
            return Adf {
                is_on: Reading::told(false),
                ..Adf::default()
            };
        }
        let [least, most] = ADF_KHZ.map(f64::from);
        let on = Adf {
            khz: within(khz, least, most),
            is_on: Reading::told(true),
            ..Adf::default()
        };
        if record.has_failed(ADF_FAILS) {
            return Adf {
                is_heard: Reading::failed(Failure::Told),
                letters: Reading::failed(Failure::Told),
                relative_bearing: Reading::failed(Failure::Told),
                ..on
            };
        }
        // X-Plane parks the needle when no beacon answers and gives no separate signal flag.
        let is_heard = (self.has_letters && has_come && khz.is_some()).then_some(letters.is_some());
        let on = Adf {
            is_heard: told(is_heard),
            ..on
        };
        if is_heard != Some(true) {
            return on;
        }
        let bearing = record.value(&AdfPart::Bearing.of()).map(wrap_360);
        Adf {
            letters: told(letters),
            relative_bearing: reading(false, bearing, bearing_range),
            ..on
        }
    }
}

/// What a marker receiver hears.
pub(super) fn markers(record: &Record, is_fed: bool) -> Markers {
    if !is_fed {
        return Markers {
            is_on: Reading::told(false),
            ..Markers::default()
        };
    }
    let has_failed = record.has_failed(MARKERS_FAIL);
    let [outer, middle, inner] = MARKERS.map(|path| {
        if has_failed {
            return Reading::failed(Failure::Told);
        }
        told(record.number(path).map(|over| over != 0.0))
    });
    Markers {
        is_on: Reading::told(true),
        outer,
        middle,
        inner,
    }
}

/// `on` with what X-Plane tells of the station that radio `index` is tuned to.
fn received(record: &Record, index: usize, on: NavSignal, range: Range<Bearing>) -> NavSignal {
    let value = |part: Signal| record.value(&part.of(index));
    let Some(kind) = record.number(&Signal::Kind.of(index)) else {
        return NavSignal {
            letters: Reading::no_data(),
            ..on
        };
    };
    // Small whole numbers.
    let is = |kinds: u32| kind as u32 & kinds != 0;
    let on = with_slope(record, index, is(SLOPE), on);
    if is(VOR) {
        let radial = value(Signal::Bearing).map(|bearing| wrap_360(bearing + 180.0));
        return NavSignal {
            heard: Reading::told(Heard::Vor),
            radial: reading(false, radial, range),
            ..on
        };
    }
    if record.has_failed(LOCALIZER_FAILS) && on.khz.valid().is_some_and(is_of_a_localizer) {
        return NavSignal {
            heard: Reading::failed(Failure::Told),
            letters: Reading::failed(Failure::Told),
            inbound: Reading::failed(Failure::Told),
            beam: Deflection {
                by: Reading::failed(Failure::Told),
                is_least: false,
            },
            ..on
        };
    }
    if !is(LOCALIZER) {
        return NavSignal {
            heard: Reading::told(Heard::Nothing),
            letters: if is(SLOPE) {
                on.letters
            } else {
                Reading::no_data()
            },
            ..on
        };
    }
    let course = value(Signal::Course);
    let beam = value(Signal::Bearing).zip(course);
    let beam = beam.map(|(bearing, course)| beam_deg(bearing, course));
    NavSignal {
        heard: Reading::told(Heard::Localizer),
        inbound: reading(false, course.map(wrap_360), range),
        beam: Deflection {
            by: scales(beam.map(|beam| beam / NavSignal::NOMINAL_BEAM_FULL.0)),
            is_least: false,
        },
        ..on
    }
}

fn with_slope(record: &Record, index: usize, is_there: bool, on: NavSignal) -> NavSignal {
    if record.has_failed(SLOPE_FAILS) {
        return NavSignal {
            hears_slope: Reading::failed(Failure::Told),
            slope: Deflection {
                by: Reading::failed(Failure::Told),
                is_least: false,
            },
            ..on
        };
    }
    let is_heard = is_there && !record.flag(&Signal::SlopeFlag.of(index));
    let down = record.value(&Signal::SlopeDots.of(index));
    let down = down.filter(|_| is_heard);
    NavSignal {
        hears_slope: Reading::told(is_heard),
        slope: Deflection {
            by: scales(down.map(|down| -down / DOTS)),
            is_least: down.is_some_and(|down| down.abs() >= DOTS - NEAR),
        },
        ..on
    }
}

/// How many degrees the beam of a localizer lies to the right, for one that faces along its
/// `course`, when the station is at `bearing`. Behind the station the beam keeps its side.
fn beam_deg(bearing: f64, course: f64) -> f64 {
    let right = wrap_180(bearing - course);
    if right > 90.0 {
        180.0 - right
    } else if right < -90.0 {
        -180.0 - right
    } else {
        right
    }
}

/// Whether a localizer can be on this frequency: below 112 MHz, on the odd tenths.
fn is_of_a_localizer(khz: Kilohertz) -> bool {
    let tenths = (khz.0 / 100.0).floor();
    khz.0 < 112_000.0 && tenths.rem_euclid(2.0) == 1.0
}

/// A radio on `khz` that has failed.
fn failed(khz: Reading<Kilohertz>) -> NavSignal {
    let deflection = Deflection {
        by: Reading::failed(Failure::Told),
        is_least: false,
    };
    NavSignal {
        khz,
        is_on: Reading::told(true),
        heard: Reading::failed(Failure::Told),
        letters: Reading::failed(Failure::Told),
        radial: Reading::failed(Failure::Told),
        inbound: Reading::failed(Failure::Told),
        beam: deflection,
        is_ambiguous: Reading::failed(Failure::Told),
        hears_slope: Reading::failed(Failure::Told),
        slope: deflection,
    }
}

/// The letters of a station, up to the first that is none.
fn letters(record: &Record, path: impl Fn(usize) -> String) -> Option<Ident> {
    let letters = (0..LETTERS).map_while(|letter| record.number(&path(letter)));
    let letters = letters.map(|code| char::from(code as u8));
    let letters: String = letters.take_while(char::is_ascii_graphic).collect();
    let letters = Some(letters).filter(|letters| !letters.is_empty());
    letters.and_then(|letters| Ident::new(&letters).ok())
}

fn told<T: Fact>(fact: Option<T>) -> Reading<T> {
    fact.map_or_else(Reading::no_data, Reading::told)
}

fn scales(by: Option<f64>) -> Reading<FullScales> {
    within(by, -100.0, 100.0)
}

/// A value whose nature sets its ends.
fn within<Q: Quantity>(value: Option<f64>, least: f64, greatest: f64) -> Reading<Q> {
    let range = Range::new(least, greatest);
    range.map_or_else(Reading::no_data, |range| reading(false, value, range))
}
