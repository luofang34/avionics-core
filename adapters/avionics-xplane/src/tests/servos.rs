// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The servos of the autopilot, in an X-Plane that is a stand-in.

mod flown;
mod let_go;
mod power;
mod told;
mod trim;

use std::time::{Duration, Instant};

use avionics_afcs::demand::{Commands, EnvelopePush, Push, ServoDemand, TrimDemand};
use avionics_base::readings::{Reading, TrimWay, Yoke};
use avionics_base::time::{STEP, Time};
use avionics_servos::Seen;

use super::with_servos;
use crate::{FlyError, Installation, Sensed, Sensors, Simulation, StandIn, Turn, XPlane};

const POWER: &str = "sim/cockpit2/autopilot/autopilot_has_power";
const OVERRIDE: &str = "sim/operation/override/override_autopilot";
const ROLL: &str = "sim/joystick/servo_roll_ratio";
const PITCH: &str = "sim/joystick/servo_pitch_ratio";
const TRIM: &str = "sim/cockpit2/controls/elevator_trim";

const NO_HANDS: Yoke = Yoke {
    disconnect: Reading::no_data(),
    steering: Reading::no_data(),
    go_around: Reading::no_data(),
    trim: Reading::no_data(),
};

/// The autopilot flies this bank and this pitch, and trims.
fn follow(roll_deg: f64, pitch_deg: f64) -> ServoDemand {
    ServoDemand {
        power: true,
        follow: Some(Commands {
            roll_deg,
            pitch_deg,
        }),
        trim: TrimDemand::Automatic,
        ..ServoDemand::default()
    }
}

/// The protection pushes the bank back to `toward_deg`.
fn push(toward_deg: f64, strength: f64) -> ServoDemand {
    ServoDemand {
        power: true,
        push: EnvelopePush {
            roll: Some(Push {
                toward_deg,
                strength,
            }),
            pitch: None,
        },
        ..ServoDemand::default()
    }
}

/// The crew runs the motor of the trim, which moves it by 0.06 a second.
fn by_hand(way: TrimWay) -> ServoDemand {
    ServoDemand {
        power: true,
        trim: TrimDemand::ByHand { way, rate: 1.0 },
        ..ServoDemand::default()
    }
}

/// What a deck has of X-Plane, on a clock that goes as the test says.
struct Deck {
    stand_in: StandIn,
    xplane: XPlane,
    sensors: Sensors,
    sensed: Sensed,
    /// The step of the avionics.
    at: Time,
    now: Instant,
}

impl Deck {
    /// X-Plane is heard, and nothing has been asked of it.
    fn flying() -> Self {
        Self::with(with_servos())
    }

    fn with(fitted: Installation) -> Self {
        let stand_in = StandIn::start().unwrap();
        let xplane = XPlane::open(stand_in.address(), fitted).unwrap();
        let mut deck = Self {
            stand_in,
            xplane,
            sensors: Sensors::new(fitted),
            sensed: Sensed::default(),
            at: Time::from_micros(5_000_000),
            now: Instant::now(),
        };
        for _ in 0..400 {
            if deck.frame().simulation == Simulation::Flies {
                return deck;
            }
        }
        panic!("it was never heard: {:?}", deck.stand_in)
    }

    /// X-Plane flies on for a step and sends what it has.
    fn frame(&mut self) -> Turn {
        self.stand_in.fly(STEP.as_secs_f64());
        self.say()
    }

    /// It sends what it has.
    fn say(&mut self) -> Turn {
        self.stand_in.take().unwrap();
        self.stand_in.send().unwrap();
        self.wait(STEP)
    }

    /// So much time passes, and the deck listens.
    fn wait(&mut self, passed: Duration) -> Turn {
        self.now += passed;
        self.at = self.at.after(passed);
        let turn = self.xplane.turn_blocking(self.now).unwrap();
        if let Some(record) = &turn.record {
            self.sensed = self.sensors.sense_at(record, self.at);
        }
        turn
    }

    fn seen(&self) -> Seen {
        let readings = self.sensed.readings();
        Seen {
            now: self.at,
            attitude: readings.attitude.first().copied(),
            air: readings.air.first().copied(),
            airframe: readings.airframe,
        }
    }

    /// The step of the autopilot.
    fn fly(&mut self, asked: &ServoDemand) -> Result<(), FlyError> {
        self.fly_with(asked, &NO_HANDS)
    }

    fn fly_with(&mut self, asked: &ServoDemand, yoke: &Yoke) -> Result<(), FlyError> {
        self.xplane.fly(asked, yoke, &self.seen(), self.now)
    }

    /// Frames for `seconds`, each with its step.
    fn fly_for(&mut self, asked: &ServoDemand, seconds: f64) -> Result<(), FlyError> {
        let steps = (seconds / STEP.as_secs_f64()).round() as u32;
        (0..steps).try_for_each(|_| {
            self.frame();
            self.fly(asked)
        })
    }

    /// What has been written since this was asked last.
    fn written(&mut self) -> Vec<(String, f32)> {
        self.stand_in.take().unwrap();
        std::mem::take(&mut self.stand_in.written)
    }

    /// The datarefs of it alone.
    fn paths(&mut self) -> Vec<String> {
        let written = self.written();
        written.into_iter().map(|(path, _)| path).collect()
    }
}

/// What is written when the servos are let go of.
fn release() -> [(String, f32); 3] {
    [OVERRIDE, ROLL, PITCH].map(|path| (path.to_owned(), 0.0))
}
