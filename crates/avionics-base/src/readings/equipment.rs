// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the equipment of the aircraft says of itself.

use serde::{Deserialize, Serialize};

use super::{Amperes, Degrees, Fact, Kilohertz, Kind, Percent, Reading, Share, State, Told, Volts};
use crate::cause::FaultKind;
use crate::transponder::{Code, Mode, Working};

/// The contacts of a trim switch. It has two halves: one arms the trim, the other says which
/// way. So a half that sticks can be told from a switch that is let go. A switch with a single
/// contact each way closes the arming one together with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TrimSwitch {
    /// The half that arms the trim is held.
    pub arm: bool,
    /// The other half is held for nose up.
    pub up: bool,
    /// The other half is held for nose down.
    pub down: bool,
}

/// Which way the pitch trim is to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TrimWay {
    /// The nose goes up.
    NoseUp,
    /// The nose goes down.
    NoseDown,
}

impl TrimSwitch {
    /// What it asks for: nothing unless both halves are held, and nothing when it is held both
    /// ways at once.
    #[must_use]
    pub const fn asks(self) -> Option<TrimWay> {
        match (self.arm, self.up, self.down) {
            (true, true, false) => Some(TrimWay::NoseUp),
            (true, false, true) => Some(TrimWay::NoseDown),
            _ => None,
        }
    }
}

/// What a display reports of its screen. Whoever has no report does not know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Picture {
    /// It shows a picture.
    Shown,
    /// It shows nothing.
    Dark,
}

impl Fact for TrimSwitch {}
impl Fact for Picture {}
impl Fact for FaultKind {}

/// What the airframe says of itself.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Airframe {
    /// The aircraft stands or rolls on its wheels.
    pub on_ground: Reading<bool>,
    /// Every leg of the landing gear is down and locked.
    pub gear_down: Reading<bool>,
    /// How far the flaps are down.
    pub flaps: Reading<Degrees>,
    /// Where the pitch trim stands, as a share of its way. Above zero it trims the nose up.
    pub pitch_trim: Reading<Share>,
}

/// What a servo says. Which axis it moves is in the kind of its unit.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Servo {
    /// It has power, has tested itself and can engage.
    pub is_ready: Reading<bool>,
    /// Its steady effort, as a share of the greatest it can give. Above zero it pulls the nose
    /// up (pitch and pitch trim), banks to the right (roll) or turns the nose to the right (yaw).
    pub effort: Reading<Share>,
}

/// The buttons on the yoke that the servos and the autopilot hear.
///
/// A press is two messages, one with the button held and one with it let go, however short it was. So
/// none is lost between two looks, and all of them are in a record.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Yoke {
    /// The button that takes the servos away is held.
    ///
    /// That there is no data is not that it is not held. A deck names whether its aircraft has this
    /// button, and what an autopilot does when one that is fitted gives no data has to stand in its
    /// requirements.
    pub disconnect: Reading<bool>,
    /// The button is held with which the pilot flies by hand while the autopilot stays engaged.
    /// It is not known where there is none.
    pub steering: Reading<bool>,
    /// The button for a go-around is held.
    pub go_around: Reading<bool>,
    /// The switch of the pitch trim.
    pub trim: Reading<TrimSwitch>,
}

/// What is known of a display. Another one takes over its part when it reports that it is dark,
/// when it is known to have lost its supply, or when the crew wants it. Of one that is only
/// silent nothing is known, and that is no reason.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Display {
    /// What it reports of its screen.
    pub picture: Reading<Picture>,
    /// The voltage of its supply.
    pub supply: Reading<Volts>,
}

/// What a radio says it is tuned to and doing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Radio {
    /// What it receives.
    pub active: Reading<Kilohertz>,
    /// What it changes to next.
    pub standby: Reading<Kilohertz>,
    /// It is selected for transmitting.
    pub selected_to_transmit: Reading<bool>,
    /// It is transmitting now.
    pub transmitting: Reading<bool>,
    /// It is receiving now.
    pub receiving: Reading<bool>,
    /// Automatic squelch is off.
    pub squelch_off: Reading<bool>,
    /// Identifier audio is on for this radio.
    pub ident_audio: Reading<bool>,
    /// Volume in percent.
    pub volume: Reading<Percent>,
}

/// What a transponder says of itself. One that has failed gives failed readings, and a line that is
/// broken is no failure of it: no message comes then. Not every aircraft tells all of this.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Transponder {
    /// The code that it answers with.
    pub code: Reading<Code>,
    /// The mode that the crew has chosen.
    pub mode: Reading<Mode>,
    /// What it does now.
    pub working: Reading<Working>,
    /// It is answering a radar now. How long a sign of that stays is up to whoever shows it.
    pub replying: Reading<bool>,
    /// It marks its answers now, so that the controller sees which aircraft it is.
    pub identifying: Reading<bool>,
    /// It is switched on (false when powered and turned off).
    pub is_on: Reading<bool>,
    /// It is running a self-test.
    pub testing: Reading<bool>,
}

/// What a bus of the electric system gives.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bus {
    /// Its voltage.
    pub volts: Reading<Volts>,
    /// The current drawn from it.
    pub load: Reading<Amperes>,
}

impl Told for Airframe {
    const KIND: Kind = Kind::Controls;

    fn outdated(self, state: State) -> Self {
        Self {
            on_ground: self.on_ground.outdated(state),
            gear_down: self.gear_down.outdated(state),
            flaps: self.flaps.outdated(state),
            pitch_trim: self.pitch_trim.outdated(state),
        }
    }
}

impl Told for Servo {
    const KIND: Kind = Kind::Controls;

    fn outdated(self, state: State) -> Self {
        Self {
            is_ready: self.is_ready.outdated(state),
            effort: self.effort.outdated(state),
        }
    }
}

impl Told for Yoke {
    const KIND: Kind = Kind::Controls;

    fn outdated(self, state: State) -> Self {
        Self {
            disconnect: self.disconnect.outdated(state),
            steering: self.steering.outdated(state),
            go_around: self.go_around.outdated(state),
            trim: self.trim.outdated(state),
        }
    }
}

impl Told for Display {
    const KIND: Kind = Kind::Display;

    fn outdated(self, state: State) -> Self {
        Self {
            picture: self.picture.outdated(state),
            supply: self.supply.outdated(state),
        }
    }
}

impl Told for Radio {
    const KIND: Kind = Kind::Equipment;

    fn outdated(self, state: State) -> Self {
        Self {
            active: self.active.outdated(state),
            standby: self.standby.outdated(state),
            selected_to_transmit: self.selected_to_transmit.outdated(state),
            transmitting: self.transmitting.outdated(state),
            receiving: self.receiving.outdated(state),
            squelch_off: self.squelch_off.outdated(state),
            ident_audio: self.ident_audio.outdated(state),
            volume: self.volume.outdated(state),
        }
    }
}

impl Told for Transponder {
    const KIND: Kind = Kind::Equipment;

    fn outdated(self, state: State) -> Self {
        Self {
            code: self.code.outdated(state),
            mode: self.mode.outdated(state),
            working: self.working.outdated(state),
            replying: self.replying.outdated(state),
            identifying: self.identifying.outdated(state),
            is_on: self.is_on.outdated(state),
            testing: self.testing.outdated(state),
        }
    }
}

impl Told for Bus {
    const KIND: Kind = Kind::Equipment;

    fn outdated(self, state: State) -> Self {
        Self {
            volts: self.volts.outdated(state),
            load: self.load.outdated(state),
        }
    }
}

/// One fault that a unit reports of itself; one with several gives a message for each. That
/// nothing is heard of a unit is no report: the age of its messages says so.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Report {
    /// What is wrong with it. A failed engine interface reports [`FaultKind::Hardware`]; the
    /// buses keep their volts then, on which the supply of other units hangs.
    pub fault: Reading<FaultKind>,
}

impl Told for Report {
    const KIND: Kind = Kind::Equipment;

    fn outdated(self, state: State) -> Self {
        Self {
            fault: self.fault.outdated(state),
        }
    }
}
