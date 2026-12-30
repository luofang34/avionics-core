// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What is said at once, by one unit and at one time.

use serde::{Deserialize, Serialize};

use super::{Kind, Reading, State};
use crate::time::Time;

/// The kinds of units that measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitKind {
    /// Gyroscopes and accelerometers.
    Attitude,
    /// Pitot, static pressure and temperature.
    AirData,
    /// A satellite receiver.
    SatelliteReceiver,
    /// The standby instrument, which measures by itself.
    Standby,
    /// A display, whatever it shows.
    Display,
    /// What the heading rests on.
    Magnetometer,
    /// What hears the sensors of the engine and the airframe.
    EngineInterface,
    /// What moves the controls about one axis.
    Servo(Axis),
    /// A radio to talk with.
    Com,
    /// A radio to navigate by.
    Nav,
    /// What measures the distance to a station.
    Dme,
    /// An automatic direction finder, which finds non-directional beacons.
    Adf,
    /// What hears the marker beacons.
    MarkerReceiver,
    /// What answers the radar.
    Transponder,
    /// What the crew hears and speaks through.
    AudioPanel,
    /// A navigator beside the displays.
    Navigator,
    /// A bus of the electric system.
    Bus,
    /// The switches on the wheels and the flaps.
    Airframe,
    /// The yoke of a pilot, the left one first.
    Yoke,
}

/// What a servo moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Axis {
    /// The ailerons.
    Roll,
    /// The elevator.
    Pitch,
    /// The rudder.
    Yaw,
    /// The trim of the elevator.
    PitchTrim,
}

/// A unit of the aircraft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Unit {
    /// What it measures.
    pub kind: UnitKind,
    /// Which of its kind it is, from one.
    pub number: u8,
}

/// The parts of the avionics that work something out of messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// The choice among units that measure the same.
    Sources,
    /// The model of the magnetic field of the Earth.
    FieldModel,
    /// What works the altitude that the crew reads, the true airspeed and the change of the
    /// airspeed out of the air data.
    AirData,
    /// The heights of the ground, which stand in a database.
    Terrain,
}

/// Who says it. A rate is taken only between two messages of the same source: two units that
/// measure the same differ by a little, which is no change. One unit can tell of several engines,
/// cylinders, tanks or batteries, so there it takes the same source and the same number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// A unit of the aircraft.
    Unit(Unit),
    /// A part of the avionics.
    Part {
        /// The part.
        part: Part,
        /// The unit that what it says rests on.
        unit: Unit,
    },
}

impl Source {
    /// The unit that says it, or on which what is said rests.
    #[must_use]
    pub const fn unit(self) -> Unit {
        match self {
            Self::Unit(unit) | Self::Part { unit, .. } => unit,
        }
    }
}

/// What is said at once. [`Message::read_at`] is the only way to it, so nobody takes a value
/// without asking how old it is.
///
/// ```
/// # use avionics_base::{readings::{Heading, Message}, time::Time};
/// fn heading(message: Message<Heading>, now: Time) -> Heading {
///     message.read_at(now)
/// }
/// ```
///
/// This does not compile:
///
/// ```compile_fail,E0616
/// # use avionics_base::{readings::{Heading, Message}, time::Time};
/// fn heading(message: Message<Heading>, now: Time) -> Heading {
///     message.body
/// }
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Message<T> {
    at: Time,
    from: Source,
    body: T,
}

impl<T> Message<T> {
    /// What unit `number` of its `kind` says, measured `at`.
    #[must_use]
    pub const fn measured(at: Time, kind: UnitKind, number: u8, body: T) -> Self {
        let from = Source::Unit(Unit { kind, number });
        Self { at, from, body }
    }

    /// What `part` has worked out of measurements of the instants `first` and `others`. It is
    /// as old as the oldest of them, never as new as the step in which it was worked out. It
    /// rests on `unit`: of units that measure the same the one that was chosen.
    #[must_use]
    pub fn worked_out<const N: usize>(
        part: Part,
        unit: Unit,
        first: Time,
        others: [Time; N],
        body: T,
    ) -> Self {
        Self {
            at: others.into_iter().fold(first, Time::min),
            from: Source::Part { part, unit },
            body,
        }
    }

    /// When it was measured.
    #[must_use]
    pub const fn at(&self) -> Time {
        self.at
    }

    /// Who says it.
    #[must_use]
    pub const fn from(&self) -> Source {
        self.from
    }
}

/// The body of a message.
pub trait Told: Copy {
    /// How old it may be. For what is worked out it is a kind that lasts longer than each of
    /// its measurements takes to come anew, or it would be old in between.
    const KIND: Kind;

    /// The same with every reading brought to `state` by [`Reading::outdated`], and every
    /// state of its own by [`State::outdated`].
    #[must_use]
    fn outdated(self, state: State) -> Self;
}

impl State {
    /// What is left when the age of its message makes it `age`. One that has failed stays
    /// failed, for the same cause, until its unit says something new.
    #[must_use]
    pub const fn outdated(self, age: Self) -> Self {
        match (self, age) {
            (Self::Failed(why), _) | (_, Self::Failed(why)) => Self::Failed(why),
            (_, Self::NoData) => Self::NoData,
            (own, Self::Valid | Self::Test) => own,
        }
    }
}

impl<Q: Copy> Reading<Q> {
    /// What is left when the age of its message makes it `age`.
    #[must_use]
    pub const fn outdated(self, age: State) -> Self {
        match self.state().outdated(age) {
            State::Failed(why) => Self::failed(why),
            State::NoData => Self::no_data(),
            State::Valid | State::Test => self,
        }
    }
}

impl<T: Told> Message<T> {
    /// What is said, as it is to be read at `now`: its readings have no data when the message
    /// is old, and have failed when it is older still.
    #[must_use]
    pub fn read_at(self, now: Time) -> T {
        self.body.outdated(T::KIND.limits().state(self.at, now))
    }
}
