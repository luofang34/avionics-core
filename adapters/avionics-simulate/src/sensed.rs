// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the units said last.

use avionics_base::readings::{
    AirData, Airframe, Attitude, Heading, Message, Position, Readings, Satellite, Servo, Track,
    Transponder, Utc, Variation,
};

use crate::powerplant::Heard;
use crate::radios::Said;

/// What the units said last. Each message keeps the instant it is of, so that of a unit which
/// gives nothing any more only gets older, and a reading that is new has a new instant.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sensed {
    pub(crate) attitude: Vec<Message<Attitude>>,
    pub(crate) heading: Vec<Message<Heading>>,
    pub(crate) air: Vec<Message<AirData>>,
    pub(crate) position: Vec<Message<Position>>,
    pub(crate) track: Vec<Message<Track>>,
    pub(crate) utc: Vec<Message<Utc>>,
    pub(crate) satellites: Vec<Message<Satellite>>,
    pub(crate) variation: Option<Message<Variation>>,
    pub(crate) airframe: Option<Message<Airframe>>,
    pub(crate) servos: Vec<Message<Servo>>,
    pub(crate) transponder: Option<Message<Transponder>>,
    pub(crate) received: Said,
    pub(crate) powerplant: Heard,
}

impl Sensed {
    /// The same for the avionics. What a deck knows by itself it adds to them.
    #[must_use]
    pub fn readings(&self) -> Readings<'_> {
        Readings {
            attitude: &self.attitude,
            heading: &self.heading,
            air: &self.air,
            position: &self.position,
            track: &self.track,
            utc: &self.utc,
            satellites: &self.satellites,
            variation: self.variation,
            airframe: self.airframe,
            servos: &self.servos,
            radios: &self.received.radios,
            signals: &self.received.signals,
            dmes: &self.received.dmes,
            adfs: &self.received.adfs,
            markers: self.received.markers.as_slice(),
            transponders: self.transponder.as_slice(),
            engines: &self.powerplant.engines,
            cylinders: &self.powerplant.cylinders,
            tanks: &self.powerplant.tanks,
            ..Readings::NONE
        }
    }
}

/// Puts `message` in the place of the last one of its unit. The units stand in the order of
/// their numbers.
pub(crate) fn keep<T>(kept: &mut Vec<Message<T>>, message: Message<T>) {
    if let Some(last) = kept.iter_mut().find(|last| last.from() == message.from()) {
        *last = message;
        return;
    }
    let number = message.from().unit().number;
    let place = kept.partition_point(|other| other.from().unit().number <= number);
    kept.insert(place, message);
}

/// Puts `messages`, all that unit `number` tells of now, in the place of all it told of before.
/// What it leaves out is gone and does not grow old. The units stand in the order of their
/// numbers.
pub(crate) fn keep_all<T>(
    kept: &mut Vec<Message<T>>,
    number: u8,
    messages: impl Iterator<Item = Message<T>>,
) {
    kept.retain(|other| other.from().unit().number != number);
    let place = kept.partition_point(|other| other.from().unit().number < number);
    drop(kept.splice(place..place, messages));
}
