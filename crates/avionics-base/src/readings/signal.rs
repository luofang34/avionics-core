// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the receivers hear of the stations on the ground.
//!
//! Four things about a receiver that a display must not take for one another:
//!
//! | What | How it is told |
//! |---|---|
//! | It works and hears no station | a valid reading says so: [`Heard::Nothing`] or `false` |
//! | It has failed | the readings have failed |
//! | Nobody says | the readings have no data; or no message comes, and the last one grows old |
//! | It has no power, or is off | `is_on` is `false`, where somebody can say so |
//!
//! A station that is heard is not one that is known. Its letters come later, or never: see
//! [`NavSignal::letters`].
//!
//! Everything is as it was received, neither smoothed nor cut off at the end of a needle's scale.
//! A signal that jumps, jumps here too.

use super::{
    Bearing, Degrees, Fact, FullScales, Kilohertz, Kind, Knots, NauticalMiles, Range, Reading,
    State, Told,
};
use crate::memory::Ident;

/// The letters of a station.
impl Fact for Ident {}

/// What a radio to navigate by hears beside the glideslope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Heard {
    /// No station, or none that can be used.
    Nothing,
    /// An omnidirectional range, which gives a [`radial`](NavSignal::radial).
    Vor,
    /// A localizer, which gives a course [`inbound`](NavSignal::inbound) and a
    /// [`beam`](NavSignal::beam).
    Localizer,
}

impl Fact for Heard {}

/// How far a needle is moved to a side, which is what a receiver measures. It does not measure an
/// angle: the beams of two stations are not equally wide, and the receiver does not know how wide
/// one is.
///
/// Some adapters work this out of an angle that their simulator tells, others are told only a
/// part of the beam's width. No reading says which it was, so nobody takes it for a true angle.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Deflection {
    /// In parts of the standard full scale, at which a needle stands at the end of its scale. It
    /// is not cut off there: beyond, it is above one, or below minus one. What the sign means
    /// stands where the deflection is used.
    pub by: Reading<FullScales>,
    /// It is at least as much, to this side: what measures it goes no further, as a needle that
    /// stands at its stop. Nothing then says how far it is, nor whether it changes.
    pub is_least: bool,
}

/// What a radio to navigate by hears on one frequency. One that listens on two gives a message
/// for each, and [`khz`](Self::khz) tells which it is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NavSignal {
    /// The frequency on which all of this was heard. After tuning, that is for a while not the
    /// one that the radio says it is tuned to: see [`is_of`](Self::is_of).
    pub khz: Reading<Kilohertz>,
    /// It has power and is switched on.
    pub is_on: Reading<bool>,
    /// What it hears beside the glideslope.
    pub heard: Reading<Heard>,
    /// The letters that the station sends, once they are decoded; those of a localizer with their
    /// I. While there is no data here the station is heard and not identified.
    pub letters: Reading<Ident>,
    /// The radial of the range on which the aircraft is, as the station sends it. Its zero is the
    /// north to which the station was set, which may differ from the magnetic north of today. An
    /// adapter whose simulator works it out in another way says so.
    pub radial: Reading<Bearing>,
    /// The course published for flying in along the localizer, magnetic.
    pub inbound: Reading<Bearing>,
    /// The deflection by the localizer. **Above zero the beam lies to the right of the
    /// aircraft**, below zero to its left, for one that faces along the course inbound. That is
    /// the same whichever way the aircraft flies, and also behind the station, where one that
    /// flies in on the back course has the beam on the other side.
    pub beam: Deflection,
    /// The receiver itself finds neither that the course leads to the station nor from it,
    /// whatever course is selected, as over the station. An adapter whose simulator says so for
    /// another reason, such as a course that was selected there, leaves this without data.
    pub is_ambiguous: Reading<bool>,
    /// It hears a glideslope, with or without a localizer.
    pub hears_slope: Reading<bool>,
    /// The deflection by the glideslope. **Above zero the glideslope lies above the aircraft**,
    /// below zero below it.
    pub slope: Deflection,
}

/// What a unit that measures distances hears.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Dme {
    /// The frequency for navigation to which its channel belongs. It is its own: the unit may
    /// follow either radio, or hold the station it had before.
    pub khz: Reading<Kilohertz>,
    /// It has power and is switched on.
    pub is_on: Reading<bool>,
    /// A station answers.
    pub is_heard: Reading<bool>,
    /// The letters that this station sends, once they are decoded.
    pub letters: Reading<Ident>,
    /// The distance to it, on the straight line and not over the ground.
    pub distance: Reading<NauticalMiles>,
    /// How fast that becomes less. It is below zero for an aircraft that flies away.
    pub closing: Reading<Knots>,
}

/// What an automatic direction finder hears.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Adf {
    /// The frequency to which the receiver is tuned, kilohertz.
    pub khz: Reading<Kilohertz>,
    /// It has power and is switched on.
    pub is_on: Reading<bool>,
    /// A beacon answers.
    pub is_heard: Reading<bool>,
    /// The letters that this beacon sends, once they are decoded.
    pub letters: Reading<Ident>,
    /// Direction to the beacon clockwise from the nose of the aircraft, degrees.
    pub relative_bearing: Reading<Bearing>,
}

/// What a marker receiver hears. None of it blinks: that is for whoever shows it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Markers {
    /// It has power and is switched on.
    pub is_on: Reading<bool>,
    /// The outer marker is heard.
    pub outer: Reading<bool>,
    /// The middle marker is heard.
    pub middle: Reading<bool>,
    /// The inner marker is heard.
    pub inner: Reading<bool>,
}

impl NavSignal {
    /// The angle that counts as the standard full scale of a localizer, whatever the beam really
    /// is.
    pub const NOMINAL_BEAM_FULL: Degrees = Degrees(2.5);

    /// The same for a glideslope.
    pub const NOMINAL_SLOPE_FULL: Degrees = Degrees(0.7);

    /// The deflection by the localizer in **nominal** degrees, as if every beam were as wide as
    /// [`NOMINAL_BEAM_FULL`](Self::NOMINAL_BEAM_FULL) says. It is not the true angle.
    #[must_use]
    pub fn nominal_beam(&self) -> Reading<Degrees> {
        self.beam.nominal(Self::NOMINAL_BEAM_FULL)
    }

    /// The deflection by the glideslope in **nominal** degrees, by
    /// [`NOMINAL_SLOPE_FULL`](Self::NOMINAL_SLOPE_FULL). It is not the true angle.
    #[must_use]
    pub fn nominal_slope(&self) -> Reading<Degrees> {
        self.slope.nominal(Self::NOMINAL_SLOPE_FULL)
    }

    /// Whether it was heard on `tuned`, which the radio says that it is tuned to. It is not when
    /// either of the two is not known.
    #[must_use]
    pub fn is_of(&self, tuned: Reading<Kilohertz>) -> bool {
        is_same(self.khz, tuned)
    }
}

impl Dme {
    /// Whether it measures the distance to the station that belongs to the frequency `tuned`. It
    /// does not when either of the two is not known.
    #[must_use]
    pub fn is_of(&self, tuned: Reading<Kilohertz>) -> bool {
        is_same(self.khz, tuned)
    }
}

impl Adf {
    /// Whether it listens on the frequency `tuned`. It does not when either of the two is not
    /// known.
    #[must_use]
    pub fn is_of(&self, tuned: Reading<Kilohertz>) -> bool {
        is_same(self.khz, tuned)
    }
}

/// Two channels are 50 kHz apart.
fn is_same(heard: Reading<Kilohertz>, tuned: Reading<Kilohertz>) -> bool {
    let both = heard.valid().zip(tuned.valid());
    both.is_some_and(|(heard, tuned)| (heard.0 - tuned.0).abs() < 1.0)
}

impl Deflection {
    fn nominal(self, full: Degrees) -> Reading<Degrees> {
        Range::new(-f64::MAX, f64::MAX)
            .map_or_else(Reading::no_data, |any| self.by.map(any, |by| by.0 * full.0))
    }

    fn outdated(self, state: State) -> Self {
        Self {
            by: self.by.outdated(state),
            ..self
        }
    }
}

impl Told for NavSignal {
    const KIND: Kind = Kind::Signal;

    fn outdated(self, state: State) -> Self {
        Self {
            khz: self.khz.outdated(state),
            is_on: self.is_on.outdated(state),
            heard: self.heard.outdated(state),
            letters: self.letters.outdated(state),
            radial: self.radial.outdated(state),
            inbound: self.inbound.outdated(state),
            beam: self.beam.outdated(state),
            is_ambiguous: self.is_ambiguous.outdated(state),
            hears_slope: self.hears_slope.outdated(state),
            slope: self.slope.outdated(state),
        }
    }
}

impl Told for Dme {
    const KIND: Kind = Kind::Signal;

    fn outdated(self, state: State) -> Self {
        Self {
            khz: self.khz.outdated(state),
            is_on: self.is_on.outdated(state),
            is_heard: self.is_heard.outdated(state),
            letters: self.letters.outdated(state),
            distance: self.distance.outdated(state),
            closing: self.closing.outdated(state),
        }
    }
}

impl Told for Adf {
    const KIND: Kind = Kind::Signal;

    fn outdated(self, state: State) -> Self {
        Self {
            khz: self.khz.outdated(state),
            is_on: self.is_on.outdated(state),
            is_heard: self.is_heard.outdated(state),
            letters: self.letters.outdated(state),
            relative_bearing: self.relative_bearing.outdated(state),
        }
    }
}

impl Told for Markers {
    const KIND: Kind = Kind::Signal;

    fn outdated(self, state: State) -> Self {
        Self {
            is_on: self.is_on.outdated(state),
            outer: self.outer.outdated(state),
            middle: self.middle.outdated(state),
            inner: self.inner.outdated(state),
        }
    }
}
