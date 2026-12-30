// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! X-Plane as a host of avionics has it: its records, its state and how the time goes on.

use std::net::SocketAddr;
use std::num::NonZeroU64;
use std::time::{Duration, Instant};

use avionics_afcs::demand::ServoDemand;
use avionics_base::readings::Yoke;
use avionics_base::step::{Event, Events, Pacer, Steps};
use avionics_base::transponder::Squawk;
use avionics_base::tuning::{Listen, Tune};
use avionics_servos::Seen;

use crate::dials::{Change, Dials};
use crate::error::{FlyError, LinkError, ListenError, SquawkError, TuneError};
use crate::installation::Installation;
use crate::link::Link;
use crate::moments::{Moments, Went};
use crate::record::Record;
use crate::servos::Servos;
use crate::{hearing, squawk, tuning};

/// X-Plane's time goes on with its frames alone. While it draws none, as when it loads scenery
/// or the computer is busy, the simulation stands still, and no sensor has failed. This is how
/// long a silence is taken for that.
pub const STANDS_STILL: Duration = Duration::from_secs(5);
/// A silence as short as this is only a late frame.
pub const LATE: Duration = Duration::from_millis(700);

/// What the simulation does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Simulation {
    /// It goes on. A record that is late by [`LATE`] at most changes nothing.
    Flies,
    /// It is paused, as X-Plane itself says.
    Paused,
    /// It shows what is past again. That is not read.
    Replays,
    /// It says nothing new for longer than [`LATE`], and is taken for standing still.
    StandsStill,
    /// It has said nothing new for [`STANDS_STILL`], or never. From then on time passes without
    /// it, and what the units said gets old.
    Silent,
}

/// What a turn brought.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    /// What the simulation does.
    pub simulation: Simulation,
    /// A record of a new moment, for [`Sensors`](crate::Sensors). In a pause they go on reading
    /// the same moment.
    pub record: Option<Record>,
    /// Another flight begins: the clock went back, or another X-Plane speaks. What the deck
    /// remembers of the one before is worth nothing.
    pub is_new_flight: bool,
    /// What the crew turned in X-Plane.
    pub changes: Vec<Change>,
    /// How far the time of the avionics goes on.
    passed: Duration,
    /// What X-Plane's clock shows, in microseconds, when that does not follow from before.
    clock: Option<u64>,
}

impl Turn {
    /// Moves the time of the avionics on by what this turn took, and sets X-Plane's clock where
    /// it does not follow from before: at the first record, in a new flight, and after a
    /// silence through which the time went on without X-Plane. Call it before the record is
    /// read. It gives the steps to take, and the event of a clock that was set.
    ///
    /// The time stands still in a pause, in a replay and while X-Plane is taken for standing
    /// still, and never goes back.
    pub fn go_on(&self, pacer: &mut Pacer, events: &mut Events) -> (Steps, Option<Event>) {
        let steps = pacer.frame(self.passed);
        let set = self.clock.map(|micros| pacer.set_clock(micros, events));
        (steps, set)
    }
}

/// An X-Plane on this computer.
#[derive(Debug)]
pub struct XPlane {
    link: Link,
    /// None where the deck moves none.
    servos: Option<Servos>,
    dials: Dials,
    moments: Moments,
    /// What the last record of use told, and when it came.
    told: Option<(Simulation, Instant)>,
    /// When the last turn was.
    turned: Option<Instant>,
    /// Whether the time of the avionics goes by X-Plane's clock.
    is_set: bool,
}

impl XPlane {
    /// Begins to listen for the X-Plane at `address`, which may be started later. It is asked
    /// only for what is `fitted`.
    ///
    /// # Errors
    ///
    /// When the address is not on this computer, there is no way to it, or more is fitted than
    /// X-Plane tells at once.
    pub fn open(address: SocketAddr, fitted: Installation) -> Result<Self, LinkError> {
        Ok(Self {
            link: Link::open(address, fitted)?,
            servos: (fitted.servos).map(|gains| Servos::new(gains, fitted.supplies.servos)),
            dials: Dials::default(),
            moments: Moments::default(),
            told: None,
            turned: None,
            is_set: false,
        })
    }

    /// The number of the run of X-Plane that was heard last, if a plugin tells it.
    #[must_use]
    pub const fn run(&self) -> Option<NonZeroU64> {
        self.moments.run()
    }

    /// Waits for the next record, for [`PATIENCE`](crate::PATIENCE) at most. It is `now` as
    /// this begins.
    ///
    /// It lets go of the servos unless X-Plane flies, when another flight begins, and when they have not
    /// been [flown](Self::fly) for longer than [`LATE`].
    ///
    /// # Errors
    ///
    /// When nothing can be received any more.
    pub fn turn_blocking(&mut self, now: Instant) -> Result<Turn, LinkError> {
        let record = self.link.next_blocking(now)?;
        let mut turn = Turn {
            simulation: Simulation::Silent,
            record: None,
            is_new_flight: false,
            changes: Vec::new(),
            passed: Duration::ZERO,
            clock: None,
        };
        if let Some(record) = record {
            self.take(record, now, &mut turn);
        }
        turn.simulation = self.simulation(now);
        if turn.simulation == Simulation::Silent {
            turn.passed = self.silent_for(now);
            self.is_set = false;
        }
        self.turned = Some(now);
        if let Some(servos) = &mut self.servos {
            let goes_on = turn.simulation == Simulation::Flies && !turn.is_new_flight;
            if !goes_on || servos.are_forgotten(now) {
                servos.let_go(&mut self.link);
            }
        }
        Ok(turn)
    }

    /// Moves the servos of the autopilot and the trim of the elevator, once, as an autopilot has
    /// `asked` by what is `seen`, and lets go of them where it asks for nothing. It is `now` as this
    /// begins. To be called at every step, also with a demand that asks for nothing: with its first
    /// demand the servos take the controls over where they stand.
    ///
    /// The servos move the ailerons and the elevator beside the pilot, who can overcome a push of the
    /// envelope protection. They have the ailerons and the elevator only while an attitude is flown or
    /// a push is felt. The trim is written only while its motor runs.
    ///
    /// They are let go of without a call too, by [`turn_blocking`](Self::turn_blocking) and when this is
    /// dropped, so also when a program ends by an error. One that is killed cannot do it, nor one that
    /// aborts when it panics: X-Plane goes on holding the servos then, until another program flies them
    /// or hears of the disconnect button.
    ///
    /// # Errors
    ///
    /// When there are no servos, X-Plane does not fly, what they [hang on](crate::Supplies::servos) has no
    /// power, or X-Plane does not tell where they stand or does not take what is written. The servos have
    /// been let go of then.
    pub fn fly(
        &mut self,
        asked: &ServoDemand,
        yoke: &Yoke,
        seen: &Seen,
        now: Instant,
    ) -> Result<(), FlyError> {
        let flies = self.simulation(now) == Simulation::Flies;
        let servos = self.servos.as_mut().ok_or(FlyError::NoServos)?;
        if !flies {
            servos.let_go(&mut self.link);
            return Err(FlyError::NoFlight);
        }
        servos.fly(asked, yoke, seen, (now, &mut self.link))
    }

    /// Writes the frequencies that `tune` asks for, once, to one of the radios that are
    /// fitted. It is `now` as this begins. Whether X-Plane has taken them the next records tell.
    ///
    /// # Errors
    ///
    /// When X-Plane neither flies nor is paused, or there is no such radio or no such frequency.
    /// Nothing is written then, and nothing of it later either.
    pub fn tune(&mut self, tune: &Tune, now: Instant) -> Result<(), TuneError> {
        if !self.is_heard_live(now) {
            return Err(TuneError::NoFlight);
        }
        self.link
            .write(&tuning::datagrams(tune, self.link.fitted())?);
        Ok(())
    }

    /// Has the pilot listen to one of the radios that are fitted as `listen` asks, once. It is `now` as this
    /// begins. Whether X-Plane has taken it the next records tell.
    ///
    /// X-Plane has one switch for listening to a radio to navigate by and none for the letters of its station
    /// alone: whoever does not want the letters does not hear the radio at all.
    ///
    /// # Errors
    ///
    /// When X-Plane neither flies nor is paused, the [audio panel](Installation::audio) is not read, or there is
    /// no such radio, switch or volume. Nothing is written then, and nothing of it later either: one part that is
    /// refused has all of it refused.
    pub fn listen(&mut self, listen: &Listen, now: Instant) -> Result<(), ListenError> {
        if !self.is_heard_live(now) {
            return Err(ListenError::NoFlight);
        }
        self.link
            .write(&hearing::datagrams(listen, self.link.fitted())?);
        Ok(())
    }

    /// Asks the transponder for what `squawk` says, once: its code and its mode are written, and
    /// for the identification a command is run. It is `now` as this begins. Whether X-Plane has
    /// taken it the next records tell. An identification that was asked for is not to be asked
    /// for again because it does not show at once: it may begin anew then.
    ///
    /// # Errors
    ///
    /// When X-Plane neither flies nor is paused, or there is no such transponder. Nothing is
    /// written then, and nothing of it later either.
    pub fn squawk(&mut self, squawk: &Squawk, now: Instant) -> Result<(), SquawkError> {
        if !self.is_heard_live(now) {
            return Err(SquawkError::NoFlight);
        }
        self.link
            .write(&squawk::datagrams(squawk, self.link.fitted())?);
        Ok(())
    }

    /// Whether what is written now is for the flight that the deck sees.
    fn is_heard_live(&self, now: Instant) -> bool {
        matches!(self.simulation(now), Simulation::Flies | Simulation::Paused)
    }

    fn take(&mut self, record: Record, now: Instant, turn: &mut Turn) {
        // Without a clock nobody knows what moment it is of.
        let Some(clock) = record.clock() else {
            return;
        };
        if record.is_replay() {
            self.told = Some((Simulation::Replays, now));
            return;
        }
        turn.changes = self.dials.turned(&record);
        let went = self.moments.hear(&record, clock);
        turn.is_new_flight = went == Went::Anew;
        let simulation = if record.is_paused() {
            Simulation::Paused
        } else if went == Went::On(Duration::ZERO) {
            // No time has gone by that can be told. It comes with the next record.
            return;
        } else {
            Simulation::Flies
        };
        match went {
            Went::On(passed) if self.is_set => turn.passed = passed,
            _ => turn.clock = Some(clock),
        }
        self.is_set = true;
        if let Some(servos) = &mut self.servos {
            servos.hear(&record, now, &mut self.link);
        }
        self.told = Some((simulation, now));
        turn.record = Some(record);
    }

    fn simulation(&self, now: Instant) -> Simulation {
        let Some((told, at)) = self.told else {
            return Simulation::Silent;
        };
        let silence = now.saturating_duration_since(at);
        if silence <= LATE {
            told
        } else if silence < STANDS_STILL {
            Simulation::StandsStill
        } else {
            Simulation::Silent
        }
    }

    /// How long X-Plane has been silent since the last turn. The time in which it was taken for
    /// standing still is not counted.
    fn silent_for(&self, now: Instant) -> Duration {
        let silent = self.told.map(|(_, at)| at + STANDS_STILL);
        let from = self.turned.max(silent).unwrap_or(now);
        now.saturating_duration_since(from)
    }
}

/// X-Plane would hold the servos where they are for as long as it flies.
impl Drop for XPlane {
    fn drop(&mut self) {
        if let Some(servos) = &mut self.servos {
            servos.leave(&mut self.link);
        }
    }
}
