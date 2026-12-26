// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a deck asks of the radios, and the channels between which a knob goes.

use crate::readings::{Kilohertz, Unit};

/// Kilohertz in a megahertz.
const MHZ: i64 = 1_000;

/// What a deck asks of a radio. It says what the frequencies are to be and never by how much they
/// are to change, so asking twice does what asking once does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tune {
    /// The radio, of the kind `Com` or `Nav`; or a `Dme`, which is asked for the frequency for
    /// navigation that its channel belongs to, and has no second one.
    pub radio: Unit,
    /// What it is to receive; none leaves it as it is.
    pub active: Option<Kilohertz>,
    /// What it is to change to next; none leaves it as it is.
    pub standby: Option<Kilohertz>,
}

/// The channels of a kind of radio, evenly spaced over whole megahertz.
///
/// The two rings of a knob go round each for itself: past the last megahertz comes the first, and
/// past the last channel of a megahertz the first of the same one.
///
/// ```
/// use avionics_base::tuning::Channels;
///
/// assert_eq!(Channels::COM_25.fine(118_975, 1), 118_000);
/// assert_eq!(Channels::COM_25.coarse(136_500, 1), 118_500);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Channels {
    /// The first megahertz.
    from: i64,
    /// How many there are.
    count: i64,
    /// Kilohertz from one channel to the next.
    step: i64,
}

impl Channels {
    /// To talk, 25 kHz apart: 118.000 to 136.975 MHz.
    pub const COM_25: Self = Self {
        from: 118,
        count: 19,
        step: 25,
    };
    /// To navigate by, 50 kHz apart: 108.00 to 117.95 MHz.
    pub const NAV: Self = Self {
        from: 108,
        count: 10,
        step: 50,
    };

    /// The frequency in kilohertz so many `clicks` of the large ring on from `khz`: as many
    /// megahertz, and the same channel in it. Of what is between two channels it is the lower.
    #[must_use]
    pub fn coarse(self, khz: u32, clicks: i8) -> u32 {
        let khz = i64::from(khz);
        let to = khz.div_euclid(MHZ).saturating_add(i64::from(clicks));
        let channel = khz.rem_euclid(MHZ).div_euclid(self.step);
        self.at(to, channel)
    }

    /// The frequency in kilohertz so many `clicks` of the small ring on from `khz`: as many
    /// channels, in the same megahertz. From between two channels the first click goes to the next
    /// one on its way.
    #[must_use]
    pub fn fine(self, khz: u32, clicks: i8) -> u32 {
        let khz = i64::from(khz);
        let within = khz.rem_euclid(MHZ);
        let below = within.div_euclid(self.step);
        let is_between = within.rem_euclid(self.step) != 0;
        let from = below.saturating_add(i64::from(is_between && clicks < 0));
        let channel = from.saturating_add(i64::from(clicks));
        self.at(khz.div_euclid(MHZ), channel)
    }

    /// Kilohertz of a `channel` in the megahertz `mhz`, each gone round.
    fn at(self, mhz: i64, channel: i64) -> u32 {
        let round = mhz.saturating_sub(self.from).rem_euclid(self.count);
        let mhz = self.from.saturating_add(round);
        let within = channel.saturating_mul(self.step).rem_euclid(MHZ);
        // At most the last channel, which fits.
        u32::try_from(mhz.saturating_mul(MHZ).saturating_add(within)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
