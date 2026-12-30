// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The pitch and roll servos and the motor of the pitch trim.

use avionics_afcs::demand::{ServoDemand, TrimDemand};
use avionics_base::readings::{AirData, Airframe, Attitude, Message, TrimWay, Yoke};
use avionics_base::time::Time;

/// What the servos go by. The deck has chosen among units that measure the same, as it has for the
/// autopilot.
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

/// Where the controls stand, as shares of their travel: right and nose up are positive.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Controls {
    /// The ailerons.
    pub roll: f64,
    /// The elevator.
    pub pitch: f64,
    /// The elevator trim.
    pub trim: f64,
}

/// How strongly the servos work. All of it belongs to the aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gains {
    /// The airspeed they are for, knots: the controls work with the square of the speed.
    pub at_kt: f64,
    /// Rate of roll per degree off the bank asked for, and the fastest, degrees per second.
    pub roll_rate: [f64; 2],
    /// The same in pitch.
    pub pitch_rate: [f64; 2],
    /// Share of the ailerons' travel for each degree per second off that rate, and for each
    /// degree that adds up to.
    pub roll: [f64; 2],
    /// The same for the elevator.
    pub pitch: [f64; 2],
    /// The most the servos hold of either control.
    pub most: f64,
    /// The most that the strongest push of the envelope protection has of either control. A weaker
    /// one has less.
    pub greatest_push: f64,
    /// What the elevator holds on average starts the trim motor above the first share and
    /// stops it below the second.
    pub trim_between: [f64; 2],
    /// The speed of the trim motor while it goes by the elevator, full travels per second.
    pub trim_per_s: f64,
    /// Its fastest speed while the crew holds the switch.
    pub switch_per_s: f64,
}

/// The trim motor goes by what the elevator holds on average over this long, seconds.
const EFFORT_OVER_S: f64 = 1.5;

/// The bank and the pitch in a step of the servos.
pub(crate) struct Step {
    pub(crate) is: [f64; 2],
    before: [f64; 2],
    /// More of the control is needed where the air is slower.
    share: f64,
    dt_s: f64,
}

impl Step {
    /// A step of `dt_s` that began at `before`, or in no turn if that is not known. There is
    /// none without an attitude or in no time.
    pub(crate) fn of(
        seen: &Seen,
        before: Option<[f64; 2]>,
        gains: &Gains,
        dt_s: f64,
    ) -> Option<Self> {
        let attitude = seen.attitude.filter(|_| dt_s > 0.0)?.read_at(seen.now);
        let is = [attitude.bank.valid()?.0, attitude.pitch.valid()?.0];
        let air = seen.air.map(|air| air.read_at(seen.now));
        let airspeed = air.and_then(|air| air.airspeed.valid());
        let ias_kt = airspeed.map_or(gains.at_kt, |airspeed| airspeed.0);
        let slower = gains.at_kt / ias_kt.max(1.0);
        Some(Self {
            is,
            before: before.unwrap_or(is),
            share: (slower * slower).clamp(0.4, 2.5),
            dt_s,
        })
    }

    /// What the ailerons and the elevator need to turn the aircraft `to` a bank and a pitch,
    /// neither beyond its part of `most`. What adds up with time is kept in `held`.
    pub(crate) fn toward(
        &self,
        to: [f64; 2],
        gains: &Gains,
        held: &mut [f64; 2],
        most: [f64; 2],
    ) -> [f64; 2] {
        let mut put = [0.0; 2];
        let turns = self.is.into_iter().zip(self.before).zip(to);
        let works = [
            (gains.roll_rate, gains.roll),
            (gains.pitch_rate, gains.pitch),
        ];
        let servos = held.iter_mut().zip(&mut put).zip(most);
        for ((((is, before), to), works), ((held, put), most)) in turns.zip(works).zip(servos) {
            let ([per_s, fastest], [at_once, with_time]) = works;
            let wanted = ((to - is) * per_s).clamp(-fastest, fastest);
            let off = wanted - (is - before) / self.dt_s;
            *held = (*held + self.share * with_time * off * self.dt_s).clamp(-most, most);
            *put = (*held + self.share * at_once * off).clamp(-most, most);
        }
        put
    }
}

/// The pitch and roll servos and the motor of the pitch trim.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Servos {
    gains: Gains,
    /// What the servos hold of the ailerons and the elevator, while they are engaged.
    held: Option<[f64; 2]>,
    /// The bank and the pitch a step ago.
    before: [f64; 2],
    effort: f64,
    trimming: bool,
}

impl Servos {
    /// Servos that hold nothing yet.
    #[must_use]
    pub const fn new(gains: Gains) -> Self {
        Self {
            gains,
            held: None,
            before: [0.0; 2],
            effort: 0.0,
            trimming: false,
        }
    }

    /// Moves the `controls` for `dt_s` as the autopilot has `asked` by what is `seen`. While
    /// neither the servos nor the trim motor move any there is nothing to send, and the pilot has
    /// them.
    ///
    /// The disconnect button on the `yoke` takes the power from both for as long as it is held,
    /// whatever is asked. While nothing is known of it, it counts as let go.
    pub fn drive(
        &mut self,
        asked: &ServoDemand,
        yoke: &Yoke,
        (seen, controls): (&Seen, Controls),
        dt_s: f64,
    ) -> Option<Controls> {
        let gains = self.gains;
        if !asked.power || yoke.disconnect.known() == Some(true) {
            *self = Self::new(gains);
            return None;
        }
        let mut moved = controls;
        let switched = match asked.trim {
            TrimDemand::ByHand { way, rate } => Some(match way {
                TrimWay::NoseUp => rate,
                TrimWay::NoseDown => -rate,
            }),
            TrimDemand::Off | TrimDemand::Automatic => None,
        };
        if let Some(rate) = switched {
            let trim = moved.trim + rate * gains.switch_per_s * dt_s;
            moved.trim = trim.clamp(-1.0, 1.0);
        }
        // They take the controls over where the pilot has them.
        let before = self.held.map(|_| self.before);
        let step = Step::of(seen, before, &gains, dt_s);
        let Some((step, follow)) = step.zip(asked.follow) else {
            *self = Self::new(gains);
            return switched.map(|_| moved);
        };
        let mut held = self.held.unwrap_or([controls.roll, controls.pitch]);
        let to = [follow.roll_deg, follow.pitch_deg];
        [moved.roll, moved.pitch] = step.toward(to, &gains, &mut held, [gains.most; 2]);
        self.held = Some(held);
        self.before = step.is;
        moved.trim = self.trim(moved, asked.trim == TrimDemand::Automatic, dt_s);
        Some(moved)
    }

    /// Runs the trim motor until the elevator servo holds nothing. While it must not run by itself
    /// that servo goes on holding, and what it holds is still told.
    fn trim(&mut self, moved: Controls, is_automatic: bool, dt_s: f64) -> f64 {
        self.effort += (moved.pitch - self.effort) * (dt_s / EFFORT_OVER_S).min(1.0);
        let [from, until] = self.gains.trim_between;
        let bears = if self.trimming { until } else { from };
        self.trimming = is_automatic && self.effort.abs() > bears;
        let run = if self.trimming {
            self.effort.signum() * self.gains.trim_per_s * dt_s
        } else {
            0.0
        };
        (moved.trim + run).clamp(-1.0, 1.0)
    }

    /// What the elevator servo holds on average, as a share of the most that it can: nose up is
    /// positive.
    #[must_use]
    pub fn pitch_effort(&self) -> f64 {
        self.effort / self.gains.most
    }
}
