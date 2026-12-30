// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Why a datagram is no record, and why there is no connection.

use std::net::SocketAddr;

/// Why a datagram from X-Plane is no record.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RecordError {
    /// It is something else that X-Plane sends, or not from X-Plane.
    #[error("the datagram of {length} bytes has no datarefs")]
    Foreign {
        /// Its length.
        length: usize,
    },
    /// Not everything that was asked for is in it: X-Plane has not taken every request yet, or
    /// one was lost.
    #[error("{} of the datarefs asked for are missing", missing.len())]
    Incomplete {
        /// The numbers of those that are missing, by which they were asked for.
        missing: Vec<usize>,
    },
}

/// Why a radio is not tuned. Nothing was written then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TuneError {
    /// X-Plane tells nothing now, or shows what is past again.
    #[error("X-Plane does not fly")]
    NoFlight,
    /// The aircraft has no such radio.
    #[error("no such radio is fitted")]
    NoRadio,
    /// The radio cannot be tuned to it.
    #[error("the radio has no such frequency")]
    NoFrequency,
}

/// Why nothing is changed of how a radio is listened to. Nothing was written then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ListenError {
    /// X-Plane tells nothing now, or shows what is past again.
    #[error("X-Plane does not fly")]
    NoFlight,
    /// The audio panel is not read, so nobody could tell what came of it.
    #[error("the audio panel is not read")]
    NoPanel,
    /// The aircraft has no such radio.
    #[error("no such radio is fitted")]
    NoRadio,
    /// X-Plane has no switch for that: none for the squelch of any radio, and none for the letters of a station
    /// on a radio to talk with.
    #[error("the radio has no such switch")]
    NoSwitch,
    /// It is no volume from none to all.
    #[error("the volume is not between 0 and 100 percent")]
    NoVolume,
}

/// Why nothing is asked of the transponder. Nothing was written then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SquawkError {
    /// X-Plane tells nothing now, or shows what is past again.
    #[error("X-Plane does not fly")]
    NoFlight,
    /// The aircraft has no such transponder.
    #[error("no such transponder is fitted")]
    NoTransponder,
}

/// Why the servos are not flown. They have been let go of then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FlyError {
    /// X-Plane tells nothing now, is paused, or shows what is past again.
    #[error("X-Plane does not fly")]
    NoFlight,
    /// The aircraft has no servos that a deck moves.
    #[error("no servos are fitted")]
    NoServos,
    /// What the servos hang on has no power, or X-Plane does not tell of it, as one before version 12 of
    /// the power of its own autopilot.
    #[error("the servos have no power that X-Plane tells of")]
    NoPower,
    /// X-Plane tells no number for where the servos or the trim stand.
    #[error("X-Plane does not tell where the servos stand")]
    NotKnown,
    /// X-Plane goes on telling that it does not have what was written: it lacks one of the datarefs, or
    /// somebody else moves the servos. The deck has its autopilot disconnect. It is tried again after
    /// nothing was asked for.
    #[error("X-Plane does not take what is written to its servos")]
    NotTaken,
}

/// Why X-Plane cannot be heard.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    /// X-Plane is to be on this computer: nothing here listens to the network.
    #[error("{address} is not on this computer")]
    Elsewhere {
        /// Where it was to be.
        address: SocketAddr,
    },
    /// More is fitted than X-Plane tells in one datagram, and so of one moment.
    #[error("{asked} datarefs are asked for, and X-Plane sends {most} together")]
    TooMuch {
        /// How many.
        asked: usize,
        /// The most that it sends together.
        most: usize,
    },
    /// There is no way to X-Plane.
    #[error("cannot speak to X-Plane at {address}")]
    Connect {
        /// Where it was to be.
        address: SocketAddr,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// Receiving X-Plane's datarefs failed.
    #[error("receiving X-Plane's datarefs failed")]
    Receive(#[source] std::io::Error),
}
