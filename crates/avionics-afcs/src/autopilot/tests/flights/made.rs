// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What an autopilot makes of a row of a recording: its modes and signs in words, and its numbers.
//!
//! How long a sign has flashed is not in it, only when it begins.

use core::fmt::{self, Write as _};
use core::time::Duration;
use std::format;
use std::string::String;

use crate::demand::{Push, ServoDemand, TrimDemand};
use crate::keys::Refusal;
use crate::shown::{Director, Disconnected, Lost, ServoTest, Shown, SpeedLimit, TrimShown};

/// What stands for "none" in a sum: bits that no calculation gives.
const NONE: u64 = u64::MAX;

/// What an autopilot has come to after a step, a key or an event.
pub(super) struct Made {
    /// The first is the autopilot and the yaw damper where they fly, then come the modes of the
    /// bank and of the pitch with those that wait behind a `+`, or `off`, and then what else holds.
    pub(super) words: String,
    /// What the mode of the pitch keeps, the bank that is kept, the attitude that is asked for,
    /// where the bank and the pitch are pushed to and how hard, and the turn that is left.
    numbers: [Option<f64>; 9],
}

/// A sum over rows (FNV-1a, 64 bits).
pub(super) struct Sum(pub(super) u64);

impl Sum {
    pub(super) const fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub(super) fn add(&mut self, made: &Made) {
        let bits = made.bits().flat_map(u64::to_le_bytes);
        for byte in made.words.bytes().chain(bits) {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

/// The words, and the bits of the numbers.
impl fmt::Display for Made {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.words)?;
        let mut bits = self.bits();
        bits.try_for_each(|bits| write!(out, "|{bits:x}"))
    }
}

fn begins(alert: Option<Disconnected>) -> bool {
    alert.is_some_and(|alert| !alert.by_itself && alert.since == Duration::ZERO)
}

fn stands(alert: Option<Disconnected>) -> bool {
    alert.is_some_and(|alert| alert.by_itself)
}

/// The mode that has just been lost.
fn lost<M: Copy>(lost: Option<Lost<M>>) -> Option<M> {
    let begins = lost.filter(|lost| lost.since == Duration::ZERO);
    begins.map(|lost| lost.mode)
}

/// Its modes, each with those that wait.
fn modes(director: &Director) -> String {
    let mut modes = format!("{:?}", director.lateral);
    let armed = director.vertical_armed;
    if let Some(mode) = director.lateral_armed {
        write!(modes, "+{mode:?}").unwrap();
    }
    write!(modes, " {:?}", director.vertical).unwrap();
    for mode in [armed.altitude, armed.path].into_iter().flatten() {
        write!(modes, "+{mode:?}").unwrap();
    }
    if armed.descent {
        modes.push_str("+Descent");
    }
    modes
}

impl Made {
    fn bits(&self) -> impl Iterator<Item = u64> {
        let numbers = self.numbers.into_iter();
        numbers.map(|number| number.map_or(NONE, f64::to_bits))
    }

    /// What `shown` and `demand` say, after a step that gave the turn that is left, or a key that
    /// was `refused`.
    pub(super) fn of(
        shown: &Shown,
        demand: &ServoDemand,
        turn_deg: Option<f64>,
        refused: Option<Refusal>,
    ) -> Self {
        let mut words = String::new();
        let mut say = |word: &str| {
            words.push_str(if words.is_empty() { "" } else { " " });
            words.push_str(word);
        };
        let (servos, protection) = (&shown.servos, &shown.protection);
        let mut say_where = |all: &[(&str, bool)]| {
            for (word, _) in all.iter().filter(|word| word.1) {
                say(word);
            }
        };
        say_where(&[("AP", shown.is_engaged), ("YD", shown.is_yaw_damped)]);
        let director = shown.director.as_ref();
        let modes = director.map_or_else(|| "off".into(), modes);
        say_where(&[
            (&modes, true),
            ("trims", demand.trim == TrimDemand::Automatic),
            ("watches", protection.watches),
            ("unprotected", !protection.is_on),
            ("pushes-bank", demand.push.roll.is_some()),
            ("pushes-pitch", demand.push.pitch.is_some()),
            ("too-slow", shown.speed.beyond == Some(SpeedLimit::Slowest)),
            ("too-fast", shown.speed.beyond == Some(SpeedLimit::Fastest)),
            ("waits", shown.waits_for_lower_altitude),
            ("tests", servos.test == ServoTest::Runs),
            ("no-servos", !servos.are_ready),
            ("no-trim", servos.trim == TrimShown::Failed),
            ("no-attitude", !shown.has_attitude),
            ("let-go", stands(shown.disconnected)),
            ("yaw-let-go", stands(shown.yaw_undamped)),
            ("disconnected", begins(shown.disconnected)),
            ("undamped", begins(shown.yaw_undamped)),
        ]);
        let flashing = director.map(|on| on.flashing).unwrap_or_default();
        if let Some(mode) = lost(flashing.lost_lateral) {
            say_where(&[(&format!("lost:{mode:?}"), true)]);
        }
        if let Some(mode) = lost(flashing.lost_vertical) {
            say_where(&[(&format!("lost:{mode:?}"), true)]);
        }
        if let Some(why) = refused {
            say_where(&[(&format!("refused:{}", name(why)), true)]);
        }
        let asked = director.and_then(|on| on.commands);
        let toward = |push: Option<Push>| push.map(|push| push.toward_deg);
        let strength = |push: Option<Push>| push.map(|push| push.strength);
        let push = &demand.push;
        let numbers = [
            director
                .and_then(|on| on.reference)
                .map(|kept| kept.number()),
            director.and_then(|on| on.kept_bank_deg),
            asked.map(|asked| asked.roll_deg),
            asked.map(|asked| asked.pitch_deg),
            toward(push.roll),
            strength(push.roll),
            toward(push.pitch),
            strength(push.pitch),
            turn_deg,
        ];
        Self { words, numbers }
    }
}

/// The name of a refusal, without what it says of the cause.
fn name(why: Refusal) -> String {
    let name = format!("{why:?}");
    name.split('(').next().unwrap().into()
}
