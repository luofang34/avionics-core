// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The servos of the autopilot at the controls of X-Plane's aircraft, and the push of the envelope
//! protection.
//!
//! X-Plane holds a servo where it was put last, for as long as it flies. So whoever has moved one has
//! to let go of it, whatever happens.
//!
//! Not here yet: a servo of the rudder. What an autopilot asks of the yaw is left alone.

use std::time::Instant;

use avionics_afcs::demand::{ServoDemand, TrimDemand};
use avionics_base::readings::Yoke;
use avionics_servos::{CheckedGains, Controls, Protection, Seen, Servos as Law};

use crate::datarefs::PITCH_TRIM;
use crate::datarefs::servos::{OVERRIDE, PLACES};
use crate::error::FlyError;
use crate::installation::ServoSupply;
use crate::link::Link;
use crate::power::{ServoPower, of_servos};
use crate::record::Record;
use crate::wire;
use crate::xplane::LATE;

/// While its motor runs the trim is reckoned from what was sent last, since X-Plane tells of it a
/// frame or two later; unless it is farther from that than this, and was put elsewhere.
const TRIM_APART: f64 = 0.02;
/// A servo that was sent less than this is not missed where X-Plane tells that it stands at zero.
const LEAST_SEEN: f64 = 0.001;
/// So many records may say that X-Plane still has the servos held after they were let go of. Each is
/// answered by letting go again, for a datagram can be lost. Whoever holds them longer is somebody else.
const RECORDS: u8 = 10;

/// The servos of an aircraft with some.
#[derive(Debug, Clone)]
pub(crate) struct Servos {
    gains: CheckedGains,
    /// What they hang on.
    supply: Option<ServoSupply>,
    law: Law,
    protection: Protection,
    /// What the last record said of them.
    stand: Option<Stand>,
    /// Where the trim was sent last, while its motor runs.
    trim: Option<f64>,
    /// When something was asked of them last, until they let go.
    asked: Option<Instant>,
    hold: Hold,
    /// Since when every record has said that X-Plane does not have what was sent.
    untaken: Option<Instant>,
    /// It has not taken it for too long. They are left alone until nobody asks for them.
    is_refused: bool,
}

/// Where a record says that the servos and the trim stand.
#[derive(Debug, Clone, Copy)]
struct Stand {
    has_power: bool,
    is_held: bool,
    places: [Option<f64>; 2],
    trim: Option<f64>,
}

impl Stand {
    fn of(record: &Record, supply: Option<ServoSupply>) -> Self {
        let is_held = record.flag(OVERRIDE);
        // While nobody holds them they have no part in the controls, wherever X-Plane says they are.
        let place = |path| {
            if is_held {
                record.number(path)
            } else {
                Some(0.0)
            }
        };
        Self {
            has_power: of_servos(record, supply) == ServoPower::On,
            is_held,
            places: PLACES.map(place),
            trim: record.number(PITCH_TRIM),
        }
    }

    /// None where one of them is not known.
    fn controls(&self, trim_sent: Option<f64>) -> Option<Controls> {
        let [roll, pitch] = self.places;
        let trim = self.trim?;
        let sent = trim_sent.filter(|sent| (sent - trim).abs() <= TRIM_APART);
        Some(Controls {
            roll: roll?,
            pitch: pitch?,
            trim: sent.unwrap_or(trim),
        })
    }

    /// Whether the servos are held and none stands at zero that was `sent` elsewhere. A dataref that
    /// X-Plane lacks it sends as zero.
    fn has_taken(&self, sent: [f64; 2]) -> bool {
        let mut places = self.places.into_iter().zip(sent);
        let stands =
            |(place, sent): (Option<f64>, f64)| place != Some(0.0) || sent.abs() < LEAST_SEEN;
        self.is_held && places.all(stands)
    }
}

/// Who has the ailerons and the elevator.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    /// The pilot alone.
    Pilot,
    /// The servos beside the pilot.
    Servos {
        /// Where they were sent last.
        sent: [f64; 2],
    },
    /// The servos have let go, and X-Plane has not said so yet, in so many records more at most.
    LetGo { left: u8 },
}

impl Servos {
    pub(crate) const fn new(gains: CheckedGains, supply: Option<ServoSupply>) -> Self {
        Self {
            gains,
            supply,
            law: Law::new(gains),
            protection: Protection::new(gains),
            stand: None,
            trim: None,
            asked: None,
            hold: Hold::Pilot,
            untaken: None,
            is_refused: false,
        }
    }

    /// Hears `now` what a record says of them.
    pub(crate) fn hear(&mut self, record: &Record, now: Instant, link: &mut Link) {
        let stand = Stand::of(record, self.supply);
        self.stand = Some(stand);
        // A motor that runs is at zero for a moment at most.
        let mut is_taken = self.trim.is_none() || stand.trim != Some(0.0);
        match &mut self.hold {
            Hold::Pilot => {}
            Hold::Servos { sent } => is_taken &= stand.has_taken(*sent),
            Hold::LetGo { left } => match left.checked_sub(1).filter(|_| stand.is_held) {
                Some(fewer) => {
                    *left = fewer;
                    link.write(&release());
                }
                None => self.hold = Hold::Pilot,
            },
        }
        self.untaken = self.untaken.or(Some(now)).filter(|_| !is_taken);
    }

    /// Moves them once as the autopilot has `asked`, or lets go of them.
    pub(crate) fn fly(
        &mut self,
        asked: &ServoDemand,
        yoke: &Yoke,
        seen: &Seen,
        (now, link): (Instant, &mut Link),
    ) -> Result<(), FlyError> {
        if !asks(asked, yoke) {
            self.is_refused = false;
            self.let_go(link);
            // They may be held since a program was killed. The pilot has no other way to get rid of them.
            let is_held = self.stand.is_some_and(|stand| stand.is_held);
            if is_held && self.hold == Hold::Pilot && is_disconnected(yoke) {
                self.give_back(link);
            }
            return Ok(());
        }
        let stand = match self.may_move(now) {
            Ok(stand) => stand,
            Err(why) => {
                self.let_go(link);
                return Err(why);
            }
        };
        self.asked = Some(now);
        let moved = self.law.drive(asked, yoke, seen, stand);
        let push = self.protection.push(asked, yoke, seen);
        let flown = moved.filter(|_| self.law.are_engaged());
        match flown.map(|moved| [moved.roll, moved.pitch]).or(push) {
            Some(places) => self.hold(places, link),
            None => self.release(link),
        }
        // It is sent only while the motor runs, so that the pilot can turn the wheel. What was sent counts
        // until the motor stands: at the end of its way the trim stays, and X-Plane tells of it from before.
        let runs = moved.filter(|_| self.law.is_trimming());
        let goes_on = |moved: &Controls| self.trim.is_some() || moved.trim != stand.trim;
        self.trim = runs.filter(goes_on).map(|moved| moved.trim);
        if let Some(trim) = self.trim {
            link.write(&[wire::write(PITCH_TRIM, trim as f32)]);
        }
        Ok(())
    }

    /// Where the controls stand that are to be moved, or why they are left alone.
    fn may_move(&mut self, now: Instant) -> Result<Controls, FlyError> {
        let since = |untaken: Instant| now.saturating_duration_since(untaken);
        self.is_refused |= self.untaken.is_some_and(|untaken| since(untaken) > LATE);
        if self.is_refused {
            return Err(FlyError::NotTaken);
        }
        let stand = self.stand.filter(|stand| stand.has_power);
        let mut stand = stand.ok_or(FlyError::NoPower)?;
        if matches!(self.hold, Hold::LetGo { .. }) {
            // The record may be from before that.
            stand.places = [Some(0.0); 2];
        }
        stand.controls(self.trim).ok_or(FlyError::NotKnown)
    }

    /// Nobody has asked for them for so long that the deck may have forgotten them.
    pub(crate) fn are_forgotten(&self, now: Instant) -> bool {
        let since = |asked: Instant| now.saturating_duration_since(asked);
        self.asked.is_some_and(|asked| since(asked) > LATE)
    }

    /// Their places come before they are held, so that none they had before is flown.
    fn hold(&mut self, sent: [f64; 2], link: &mut Link) {
        let [roll, pitch] = PLACES;
        let [to_roll, to_pitch] = sent.map(|share| share as f32);
        link.write(&[
            wire::write(roll, to_roll),
            wire::write(pitch, to_pitch),
            wire::write(OVERRIDE, 1.0),
        ]);
        self.hold = Hold::Servos { sent };
    }

    /// Gives the ailerons and the elevator back to the pilot. The trim stays where it is.
    fn release(&mut self, link: &mut Link) {
        if matches!(self.hold, Hold::Servos { .. }) {
            self.give_back(link);
        }
    }

    fn give_back(&mut self, link: &mut Link) {
        link.write(&release());
        self.hold = Hold::LetGo { left: RECORDS };
    }

    /// Lets go of everything, and begins anew when it is asked for again.
    pub(crate) fn let_go(&mut self, link: &mut Link) {
        self.release(link);
        self.law = Law::new(self.gains);
        self.protection = Protection::new(self.gains);
        (self.trim, self.asked, self.untaken) = (None, None, None);
    }

    /// Lets go for good. No record will say whether X-Plane has heard it.
    pub(crate) fn leave(&mut self, link: &mut Link) {
        if self.hold != Hold::Pilot {
            link.write(&release());
            self.hold = Hold::Pilot;
        }
    }
}

/// The disconnect button is held. While nothing is known of it, it counts as let go.
fn is_disconnected(yoke: &Yoke) -> bool {
    yoke.disconnect.known() == Some(true)
}

/// Something is asked of the servos or of the motor, and they may have power.
fn asks(asked: &ServoDemand, yoke: &Yoke) -> bool {
    let has_power = asked.power && !is_disconnected(yoke);
    let runs = matches!(asked.trim, TrimDemand::ByHand { .. });
    let pushes = asked.push.roll.is_some() || asked.push.pitch.is_some();
    has_power && (asked.follow.is_some() || pushes || runs)
}

/// The datagrams that let go. First nobody holds the servos any more, so that the places behind it are
/// not flown.
fn release() -> [Vec<u8>; 3] {
    let [roll, pitch] = PLACES;
    [
        wire::write(OVERRIDE, 0.0),
        wire::write(roll, 0.0),
        wire::write(pitch, 0.0),
    ]
}
