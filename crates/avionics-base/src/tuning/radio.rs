// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A radio as the crew tunes it.

use core::time::Duration;

use super::{Channels, Tune};
use crate::readings::{Kilohertz, Radio, Unit};
use crate::time::Time;

/// A radio that does not have after this long what it was asked for will not get it. Basis: assumed.
pub const PATIENCE: Duration = Duration::from_secs(1);
/// What a radio says so soon after it was asked may still be from before. Basis: assumed.
pub const ON_ITS_WAY: Duration = Duration::from_millis(200);

/// What a radio is tuned to, in kilohertz as the channel is named: 118.005 is 118005.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Frequencies {
    /// The one it works on.
    pub active: u32,
    /// The one that a transfer puts in its place.
    pub standby: u32,
}

impl Frequencies {
    /// What `radio` says that it has. None unless both can be trusted.
    #[must_use]
    pub fn of(radio: &Radio) -> Option<Self> {
        Some(Self {
            active: whole(radio.active.valid()?),
            standby: whole(radio.standby.valid()?),
        })
    }
}

/// A frequency for each place of a radio, where there is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Places {
    active: Option<u32>,
    standby: Option<u32>,
}

impl Places {
    /// These, and where there is none that of `old`.
    fn over(self, old: Self) -> Self {
        Self {
            active: self.active.or(old.active),
            standby: self.standby.or(old.standby),
        }
    }
}

/// A radio between the crew and the unit that receives.
///
/// The deck asks the radio for a frequency, and the radio says later what it has. Until then this has what
/// was asked for and goes on from there, or fast clicks would all begin at the same old frequency. What the
/// radio does not take within [`PATIENCE`] is dropped and not asked for again, as somebody else may tune it
/// too; then this has what the radio says.
///
/// Which knob or key does what is up to the deck. At each step it calls [`hear`](Self::hear) first, then
/// does what the crew does, and hands on what [`asks`](Self::asks) gives.
///
/// ```
/// use avionics_base::readings::{Kilohertz, Radio, Range, Reading, Unit, UnitKind};
/// use avionics_base::time::Time;
/// use avionics_base::tuning::{Channels, Tunable};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let range = Range::new(118_000.0, 136_990.0).ok_or("a range")?;
/// let says = Radio {
///     active: Reading::measured(121_500.0, range),
///     standby: Reading::measured(118_000.0, range),
///     ..Radio::default()
/// };
/// let mut radio = Tunable::default();
/// radio.hear(&says, Time::START);
/// radio.turn_small(Channels::COM_25, 1, Time::START);
///
/// let first = Unit { kind: UnitKind::Com, number: 1 };
/// let tune = radio.asks(first).ok_or("a turned knob asks")?;
/// assert_eq!((tune.active, tune.standby), (None, Some(Kilohertz(118_025.0))));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tunable {
    /// What the radio says that it has.
    says: Option<Frequencies>,
    /// What it was asked for and has not said yet, and when it was asked last.
    asked: Option<(Places, Time)>,
    /// What it is asked for in this step.
    asks: Places,
}

impl Tunable {
    /// What it has or will have. None while the radio says nothing that can be trusted.
    #[must_use]
    pub fn frequencies(&self) -> Option<Frequencies> {
        let says = self.says?;
        let (asked, _) = self.asked.unwrap_or_default();
        Some(Frequencies {
            active: asked.active.unwrap_or(says.active),
            standby: asked.standby.unwrap_or(says.standby),
        })
    }

    /// Hears what the radio says at `now`, and begins a step in which it is asked for nothing yet. When it
    /// does not know what it has, or `now` is before it was asked, what it was asked for is dropped.
    pub fn hear(&mut self, radio: &Radio, now: Time) {
        let says = Frequencies::of(radio);
        self.says = says;
        self.asks = Places::default();
        self.asked = self.asked.filter(|(asked, at)| {
            let since = now.since(*at).unwrap_or(PATIENCE);
            says.is_some_and(|says| {
                let is_there = asked.active.is_none_or(|active| active == says.active)
                    && asked.standby.is_none_or(|standby| standby == says.standby);
                since < if is_there { ON_ITS_WAY } else { PATIENCE }
            })
        });
    }

    /// Turns the large ring of a knob by so many `clicks`: the standby frequency goes on by megahertz.
    pub fn turn_large(&mut self, channels: Channels, clicks: i8, now: Time) {
        self.ask(now, |has| Places {
            standby: Some(channels.coarse(has.standby, clicks)),
            active: None,
        });
    }

    /// Turns its small ring: the standby frequency goes on by channels.
    pub fn turn_small(&mut self, channels: Channels, clicks: i8, now: Time) {
        self.ask(now, |has| Places {
            standby: Some(channels.fine(has.standby, clicks)),
            active: None,
        });
    }

    /// Puts `khz` in the place of the standby frequency.
    pub fn set_standby(&mut self, khz: u32, now: Time) {
        self.ask(now, |_| Places {
            standby: Some(khz),
            active: None,
        });
    }

    /// Puts `khz` in the place of the active frequency. The other one stays.
    pub fn set_active(&mut self, khz: u32, now: Time) {
        self.ask(now, |_| Places {
            active: Some(khz),
            standby: None,
        });
    }

    /// Lets the two frequencies change places.
    pub fn transfer(&mut self, now: Time) {
        self.ask(now, |has| Places {
            active: Some(has.standby),
            standby: Some(has.active),
        });
    }

    /// Forgets what was asked for, as when the clock is set or the flight is another one.
    pub fn forget(&mut self) {
        self.asked = None;
        self.asks = Places::default();
    }

    /// What `radio`, which this is, is asked for in this step, if anything.
    #[must_use]
    pub fn asks(&self, radio: Unit) -> Option<Tune> {
        let Places { active, standby } = self.asks;
        let khz = |khz: u32| Kilohertz(f64::from(khz));
        (active.is_some() || standby.is_some()).then(|| Tune {
            radio,
            active: active.map(khz),
            standby: standby.map(khz),
        })
    }

    /// Asks it at `now` for what `change` makes of what it has. Nobody knows that of one that has said
    /// nothing, and so it is not asked.
    fn ask(&mut self, now: Time, change: impl FnOnce(Frequencies) -> Places) {
        let Some(has) = self.frequencies() else {
            return;
        };
        let new = change(has);
        let (asked, _) = self.asked.unwrap_or_default();
        self.asks = new.over(self.asks);
        self.asked = Some((new.over(asked), now));
    }
}

/// A whole number in kilohertz, which a frequency is but for how the host has reckoned it.
const fn whole(frequency: Kilohertz) -> u32 {
    (frequency.0 + 0.5) as u32
}

#[cfg(test)]
mod tests;
