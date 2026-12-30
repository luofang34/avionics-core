// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! From how the aircraft lies and how it is to lie to what the ailerons and the elevator do.

use core::time::Duration;

use avionics_base::earth::wrap_180;
use avionics_base::readings::{AirData, Airframe, Attitude, Kind, Message};
use avionics_base::step::{Rate, Tick};
use avionics_base::time::Time;

use crate::gains::Gains;

/// What the servos go by in one step of the clock. The deck has chosen among units that measure the
/// same, as it has for the autopilot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    /// The instant of the step, by which a message is too old.
    pub now: Time,
    /// How the aircraft lies. Without the pitch or the bank the servos let go.
    pub attitude: Option<Message<Attitude>>,
    /// What the air says. Without the airspeed the servos work as at the one that their
    /// [`Gains`] are for.
    pub air: Option<Message<AirData>>,
    /// The wheels. While nothing is known of them the aircraft counts as flying, as it does for the
    /// autopilot.
    pub airframe: Option<Message<Airframe>>,
}

/// How the aircraft lies.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lie {
    said: Message<Attitude>,
    /// The bank and the pitch.
    is: [f64; 2],
}

impl Seen {
    /// How the aircraft lies, if both the bank and the pitch are known.
    pub(crate) fn lies(&self) -> Option<Lie> {
        let said = self.attitude?;
        let attitude = said.read_at(self.now);
        let is = [attitude.bank.valid()?.0, attitude.pitch.valid()?.0];
        Some(Lie { said, is })
    }

    /// The aircraft is known to be on its wheels.
    pub(crate) fn is_on_ground(&self) -> bool {
        let wheels = self.airframe.map(|airframe| airframe.read_at(self.now));
        wheels.and_then(|wheels| wheels.on_ground.known()) == Some(true)
    }

    fn airspeed_kt(&self) -> Option<f64> {
        let air = self.air?.read_at(self.now);
        air.airspeed.valid().map(|airspeed| airspeed.0)
    }
}

/// How long it is since the step before. Nothing has moved over a gap so long that nobody could know
/// how the aircraft lay in it.
pub(crate) fn passed(tick: &Tick) -> Duration {
    let longest = Kind::Attitude.limits().no_data_after;
    let passed = tick.since_last().filter(|passed| *passed <= longest);
    passed.unwrap_or_default()
}

/// What the two servos remember of a turn that they fly.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Turning {
    /// How fast the bank and the pitch change.
    rates: [Rate; 2],
    /// What has added up of the ailerons and the elevator with time.
    held: [f64; 2],
}

impl Turning {
    /// It begins where the ailerons and the elevator stand.
    pub(crate) const fn from(held: [f64; 2]) -> Self {
        Self {
            rates: [Rate::of_angle(), Rate::new()],
            held,
        }
    }

    /// What the ailerons and the elevator need in this step to turn the aircraft from its `lie` `to`
    /// a bank and a pitch, neither beyond its part of `most`. Where it is to go nowhere it stays.
    pub(crate) fn toward(
        &mut self,
        to: [Option<f64>; 2],
        (lie, seen, tick): (&Lie, &Seen, &Tick),
        gains: &Gains,
        most: [f64; 2],
    ) -> [f64; 2] {
        let [bank, pitch] = &mut self.rates;
        let turns = [
            bank.step(tick, &lie.said, |says| Some(says.bank.valid()?.0)),
            pitch.step(tick, &lie.said, |says| Some(says.pitch.valid()?.0)),
        ];
        // More of the control is needed where the air is slower.
        let slower = gains.at_kt / seen.airspeed_kt().unwrap_or(gains.at_kt).max(1.0);
        let [least, greatest] = gains.by_speed;
        let share = (slower * slower).clamp(least, greatest);
        let works = [
            (gains.roll_rate, gains.roll),
            (gains.pitch_rate, gains.pitch),
        ];
        let passed_s = passed(tick).as_secs_f64();
        let mut put = [0.0; 2];
        let axes = lie.is.into_iter().zip(turns).zip(to).zip(works);
        let servos = self.held.iter_mut().zip(&mut put).zip(most);
        for ((((is, turns), to), works), ((held, put), most)) in axes.zip(servos) {
            let ([per_s, fastest], [at_once, with_time]) = works;
            // On its back the aircraft takes the shorter way round. A pitch has no other way.
            let way = wrap_180(to.unwrap_or(is) - is);
            let wanted = (way * per_s).clamp(-fastest, fastest);
            let off = wanted - turns.unwrap_or(0.0);
            // While nobody knows how fast it turns already, nothing adds up.
            let adds = turns.map_or(0.0, |_| share * with_time * off * passed_s);
            *held = (*held + adds).clamp(-most, most);
            *put = (*held + share * at_once * off).clamp(-most, most);
        }
        put
    }
}
