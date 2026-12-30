// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a deck asks of the radios and of how they are listened to, the channels between which a knob goes, and a radio as the crew tunes it.

mod radio;

use crate::readings::{Kilohertz, Percent, Unit};

pub use radio::{Frequencies, ON_ITS_WAY, PATIENCE, Tunable};

/// Kilohertz in a megahertz.
const MHZ: i64 = 1_000;
/// Kilohertz from one name to the next where several channels share a step.
const NAMES_APART: i64 = 5;

/// The lowest and highest frequency of an automatic direction finder, kilohertz.
pub const ADF_KHZ: [u32; 2] = [190, 1_750];

/// Whether `khz` is a whole-kilohertz frequency of an automatic direction finder.
#[must_use]
pub const fn is_adf_channel(khz: u32) -> bool {
    let [least, most] = ADF_KHZ;
    khz >= least && khz <= most
}

/// What a deck asks of a radio. It says what the frequencies are to be and never by how much they
/// are to change, so asking twice does what asking once does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tune {
    /// The radio, of the kind `Com` or `Nav`; a `Dme`, which is asked for the frequency for
    /// navigation that its channel belongs to and has no second one; or an `Adf`, which is asked
    /// in whole kilohertz.
    pub radio: Unit,
    /// What it is to receive; none leaves it as it is.
    pub active: Option<Kilohertz>,
    /// What it is to change to next; none leaves it as it is.
    pub standby: Option<Kilohertz>,
}

/// What a deck asks of how a radio is listened to. As with [`Tune`] it says what is to be and never by how
/// much it is to change, so asking twice does what asking once does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listen {
    /// The radio, of the kind `Com` or `Nav`.
    pub radio: Unit,
    /// How loud it is to be; none leaves it as it is.
    pub volume: Option<Percent>,
    /// Whether the automatic squelch is to be off, so that weak stations are heard and the noise with them;
    /// none leaves it as it is.
    pub squelch_off: Option<bool>,
    /// Whether the letters of the station are to be heard; none leaves it as it is.
    pub ident_audio: Option<bool>,
}

/// The channels of a kind of radio, evenly spaced over whole megahertz.
///
/// A channel goes by its name in kilohertz, which is what a crew reads and what a radio is asked for.
/// Where the channels are 25 or 50 kHz apart the name is the frequency. Three narrow channels of
/// 8.33 kHz lie in the room of each of 25 kHz, and their names say which spacing is meant, so four
/// names stand for each step of 25 kHz and those that end in 20, 45, 70 and 95 do not exist:
///
/// | Name | Frequency, MHz | Spacing, kHz |
/// |---|---|---|
/// | 118.000 | 118.0000 | 25 |
/// | 118.005 | 118.0000 | 8.33 |
/// | 118.010 | 118.0083 | 8.33 |
/// | 118.015 | 118.0167 | 8.33 |
/// | 118.025 | 118.0250 | 25 |
/// | 118.030 | 118.0250 | 8.33 |
///
/// The two rings of a knob go round each for itself: past the last megahertz comes the first, and
/// past the last channel of a megahertz the first of the same one.
///
/// ```
/// use avionics_base::tuning::Channels;
///
/// assert_eq!(Channels::COM_25.fine(118_975, 1), 118_000);
/// assert_eq!(Channels::COM_25.coarse(136_500, 1), 118_500);
/// assert_eq!(Channels::COM_833.fine(118_015, 1), 118_025);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Channels {
    /// The first megahertz.
    from: i64,
    /// How many there are.
    count: i64,
    /// Kilohertz from one step to the next.
    step: i64,
    /// The channels that share a step. Their names follow each other from that of the step.
    in_step: i64,
}

impl Channels {
    /// To talk, 25 kHz apart: 118.000 to 136.975 MHz.
    pub const COM_25: Self = Self {
        from: 118,
        count: 19,
        step: 25,
        in_step: 1,
    };
    /// To talk, 8.33 kHz apart, and those of 25 kHz between them: 118.000 to 136.990 MHz.
    pub const COM_833: Self = Self {
        in_step: 4,
        ..Self::COM_25
    };
    /// To navigate by, 50 kHz apart: 108.00 to 117.95 MHz.
    pub const NAV: Self = Self {
        from: 108,
        count: 10,
        step: 50,
        in_step: 1,
    };

    /// The frequency in kilohertz so many `clicks` of the large ring on from `khz`: as many
    /// megahertz, and the same channel in it. Of what is between two channels it is the lower.
    #[must_use]
    pub fn coarse(self, khz: u32, clicks: i8) -> u32 {
        let khz = i64::from(khz);
        let to = khz.div_euclid(MHZ).saturating_add(i64::from(clicks));
        self.at(to, self.below(khz))
    }

    /// The frequency in kilohertz so many `clicks` of the small ring on from `khz`: as many
    /// channels, in the same megahertz. From between two channels the first click goes to the next
    /// one on its way.
    #[must_use]
    pub fn fine(self, khz: u32, clicks: i8) -> u32 {
        let khz = i64::from(khz);
        let below = self.below(khz);
        let is_between = self.name(below) != khz.rem_euclid(MHZ);
        let from = below.saturating_add(i64::from(is_between && clicks < 0));
        let channel = from.saturating_add(i64::from(clicks));
        self.at(khz.div_euclid(MHZ), channel)
    }

    /// Whether `khz` is the name of one of these channels.
    #[must_use]
    pub fn has(self, khz: u32) -> bool {
        let name = i64::from(khz);
        self.at(name.div_euclid(MHZ), self.below(name)) == khz
    }

    /// The channel in its megahertz on which `khz` is, or the next below.
    fn below(self, khz: i64) -> i64 {
        let within = khz.rem_euclid(MHZ);
        let names = within.rem_euclid(self.step).div_euclid(NAMES_APART);
        let last = self.in_step.saturating_sub(1);
        let step = within.div_euclid(self.step);
        step.saturating_mul(self.in_step)
            .saturating_add(names.min(last))
    }

    /// The kilohertz beyond the megahertz in the name of a `channel`, which has gone round.
    fn name(self, channel: i64) -> i64 {
        let step = channel.div_euclid(self.in_step).saturating_mul(self.step);
        let names = channel.rem_euclid(self.in_step).saturating_mul(NAMES_APART);
        step.saturating_add(names).rem_euclid(MHZ)
    }

    /// Kilohertz of a `channel` in the megahertz `mhz`, each gone round.
    fn at(self, mhz: i64, channel: i64) -> u32 {
        let round = mhz.saturating_sub(self.from).rem_euclid(self.count);
        let mhz = self.from.saturating_add(round);
        let within = self.name(channel);
        // At most the last channel, which fits.
        u32::try_from(mhz.saturating_mul(MHZ).saturating_add(within)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
