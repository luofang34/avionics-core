// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Everything that the units say at one step.

use super::{
    Adf, AirData, Airframe, Attitude, Axis, Battery, Bus, Cylinder, Display, Dme, Engine, Heading,
    Markers, Message, NavSignal, Position, Radio, Report, Satellite, Servo, Tank, Track,
    Transponder, UnitKind, Utc, Variation, Yoke,
};

/// What the units say at one step, a message for each unit, or for each thing that it tells of.
/// The standby instrument is among those that measure the same as it; [`Message::from`] tells
/// which it is. Where there is no message nothing has been heard yet; which units are fitted
/// stands in the installation.
///
/// ```
/// # use avionics_base::readings::Readings;
/// // A list that is added later is empty here, and this line stays as it is.
/// let readings = Readings { buses: &[], ..Readings::NONE };
/// assert!(readings.air.is_empty());
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Readings<'a> {
    /// How the aircraft lies and turns.
    pub attitude: &'a [Message<Attitude>],
    /// Where the nose points.
    pub heading: &'a [Message<Heading>],
    /// What the air says.
    pub air: &'a [Message<AirData>],
    /// Where the aircraft is.
    pub position: &'a [Message<Position>],
    /// How the magnetic field lies there.
    pub variation: Option<Message<Variation>>,
    /// Where it goes over the ground.
    pub track: &'a [Message<Track>],
    /// The time and the date, a message for each satellite receiver.
    pub utc: &'a [Message<Utc>],
    /// The satellites that should be over the horizon, a message for each from each receiver.
    /// One that a receiver leaves out has set. No message of it is left to grow old.
    pub satellites: &'a [Message<Satellite>],
    /// Wheels and flaps.
    pub airframe: Option<Message<Airframe>>,
    /// The servos of the autopilot.
    pub servos: &'a [Message<Servo>],
    /// The buttons on the yokes.
    pub yokes: &'a [Message<Yoke>],
    /// The displays.
    pub displays: &'a [Message<Display>],
    /// The radios to talk with and to navigate by.
    pub radios: &'a [Message<Radio>],
    /// What the radios to navigate by hear, a message for each frequency that one listens on.
    pub signals: &'a [Message<NavSignal>],
    /// The units that measure distances to stations.
    pub dmes: &'a [Message<Dme>],
    /// The automatic direction finders.
    pub adfs: &'a [Message<Adf>],
    /// The marker receivers.
    pub markers: &'a [Message<Markers>],
    /// The transponders.
    pub transponders: &'a [Message<Transponder>],
    /// The buses of the electric system.
    pub buses: &'a [Message<Bus>],
    /// The engines.
    pub engines: &'a [Message<Engine>],
    /// The cylinders of all engines that have some.
    pub cylinders: &'a [Message<Cylinder>],
    /// The fuel tanks.
    pub tanks: &'a [Message<Tank>],
    /// The batteries.
    pub batteries: &'a [Message<Battery>],
    /// The faults that units report of themselves.
    pub faults: &'a [Message<Report>],
}

impl Readings<'_> {
    /// No unit says anything.
    pub const NONE: Self = Self {
        attitude: &[],
        heading: &[],
        air: &[],
        position: &[],
        variation: None,
        track: &[],
        utc: &[],
        satellites: &[],
        airframe: None,
        servos: &[],
        yokes: &[],
        displays: &[],
        radios: &[],
        signals: &[],
        dmes: &[],
        adfs: &[],
        markers: &[],
        transponders: &[],
        buses: &[],
        engines: &[],
        cylinders: &[],
        tanks: &[],
        batteries: &[],
        faults: &[],
    };

    /// The first servo of `axis` that has been heard.
    #[must_use]
    pub fn servo(&self, axis: Axis) -> Option<Message<Servo>> {
        let of_axis = |servo: &&Message<Servo>| servo.from().unit().kind == UnitKind::Servo(axis);
        self.servos.iter().find(of_axis).copied()
    }
}

impl Default for Readings<'_> {
    fn default() -> Self {
        Self::NONE
    }
}
