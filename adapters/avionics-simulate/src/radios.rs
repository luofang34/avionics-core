// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The radios that a deck brings along, and the stations of the simulator that they hear.
//!
//! On a radio to talk with nobody is heard: the simulator has no voices. It keeps its frequencies.
//!
//! The simulator tells of a station as soon as its signal is good enough, with its letters, so no
//! time goes by until they are decoded. Over a range it hears nothing, rather than a range that
//! leads neither way. It works out a glideslope only beside a localizer that it hears.

use core::time::Duration;

use avionics_base::memory::Ident;
use avionics_base::readings::{
    Adf, Deflection, Dme, FullScales, Heard, Kilohertz, Markers, Message, NavSignal, Radio,
    Reading, UnitKind,
};
use avionics_base::time::Time;
use avionics_base::tuning::{ADF_KHZ, Channels, Tune, is_adf_channel};
use sim_avionics_bay::Readings;
use sim_navaids::{
    AdfReading, DmeReading, Field, GLIDE_FULL_SCALE_DDM, LOCALIZER_FULL_SCALE_DDM,
    MarkerSensitivity, NavReceiver, Reception, direction, lamps,
};

use crate::ranges::within;
use crate::sensors::instant;

/// The frequencies that there are for a radio, from the first to the last, in kilohertz.
const FREQUENCIES: [f64; 2] = [108_000.0, 136_990.0];
/// What a localizer of the simulator rises to beside its course and holds from there out.
const CLEARANCE_DDM: f64 = 0.18;
/// No deflection of the simulator is so many full scales.
const MOST_SCALES: f64 = 100.0;
/// Metres in a nautical mile.
const MILE_M: f64 = 1_852.0;
/// Knots in a metre a second.
const KNOTS: f64 = 3_600.0 / MILE_M;
/// No station answers from so far away, nautical miles.
const FARTHEST_NM: f64 = 1_000.0;
/// Nothing that listens is so fast, knots.
const FASTEST_KT: f64 = 10_000.0;
/// The lamps go out between the tones of a marker, for a sixth of a second at most. A marker counts
/// as heard for so long after its last tone.
const BETWEEN_TONES: Duration = Duration::from_millis(250);

/// The receivers that a deck brings along. None is tuned at first, and one that is not tuned hears
/// nothing and has no data.
///
/// A deck that names only what it has and takes the rest from the default stays as it is when a kind is
/// added here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Receivers {
    /// How many radios to talk with.
    pub coms: u8,
    /// How many radios to navigate by.
    pub navs: u8,
    /// How many units that measure distances to stations. Each has a frequency of its own.
    pub dmes: u8,
    /// How many automatic direction finders.
    pub adfs: u8,
    /// The marker receiver, with its switch as it stands at first.
    pub markers: Option<MarkerSensitivity>,
}

/// Why a receiver was not set. It is as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NotSet {
    /// The deck has no such receiver.
    #[error("no such receiver is fitted")]
    NoReceiver,
    /// It cannot receive that frequency.
    #[error("the frequency is no channel of that radio")]
    NoChannel,
    /// A unit that measures distances has no second frequency.
    #[error("the unit has no standby frequency")]
    NoStandby,
}

/// A receiver on a channel, with what it knows of the ways to the stations.
#[derive(Debug, Clone, PartialEq, Default)]
struct Tuned {
    active: Option<u32>,
    standby: Option<u32>,
    set: NavReceiver,
}

/// When each marker was heard last: the outer, the middle and the inner one.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lamps {
    sensitivity: MarkerSensitivity,
    lit: [Option<Time>; 3],
}

/// The receivers with their settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Set {
    coms: Vec<Tuned>,
    navs: Vec<Tuned>,
    dmes: Vec<Tuned>,
    adfs: Vec<Tuned>,
    markers: Option<Lamps>,
}

/// What they said last.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Said {
    pub(crate) radios: Vec<Message<Radio>>,
    pub(crate) signals: Vec<Message<NavSignal>>,
    pub(crate) dmes: Vec<Message<Dme>>,
    pub(crate) adfs: Vec<Message<Adf>>,
    pub(crate) markers: Option<Message<Markers>>,
}

impl Set {
    pub(crate) fn new(fitted: Receivers) -> Self {
        Self {
            coms: vec![Tuned::default(); usize::from(fitted.coms)],
            navs: vec![Tuned::default(); usize::from(fitted.navs)],
            dmes: vec![Tuned::default(); usize::from(fitted.dmes)],
            adfs: vec![Tuned::default(); usize::from(fitted.adfs)],
            markers: fitted.markers.map(|sensitivity| Lamps {
                sensitivity,
                lit: [None; 3],
            }),
        }
    }

    /// Tunes a receiver as a deck asks, both frequencies or none.
    pub(crate) fn tune(&mut self, tune: &Tune) -> Result<(), NotSet> {
        type Check = fn(Kilohertz) -> Result<u32, NotSet>;
        let (receivers, valid): (&mut Vec<Tuned>, Check) = match tune.radio.kind {
            // Those 25 kHz apart are among them.
            UnitKind::Com => (&mut self.coms, |asked| channel(asked, Channels::COM_833)),
            UnitKind::Nav => (&mut self.navs, |asked| channel(asked, Channels::NAV)),
            UnitKind::Dme => (&mut self.dmes, |asked| channel(asked, Channels::NAV)),
            UnitKind::Adf => (&mut self.adfs, adf_channel),
            _ => return Err(NotSet::NoReceiver),
        };
        let index = usize::from(tune.radio.number).checked_sub(1);
        let receiver = index.and_then(|index| receivers.get_mut(index));
        let receiver = receiver.ok_or(NotSet::NoReceiver)?;
        if tune.radio.kind == UnitKind::Dme && tune.standby.is_some() {
            return Err(NotSet::NoStandby);
        }
        let active = tune.active.map(valid).transpose()?;
        let standby = tune.standby.map(valid).transpose()?;
        receiver.active = active.or(receiver.active);
        receiver.standby = standby.or(receiver.standby);
        Ok(())
    }

    /// Turns the switch of the marker receiver.
    pub(crate) fn listen_for_markers(&mut self, at: MarkerSensitivity) -> Result<(), NotSet> {
        let markers = self.markers.as_mut().ok_or(NotSet::NoReceiver)?;
        markers.sensitivity = at;
        Ok(())
    }

    /// Listens at this step, and says what each of them hears.
    pub(crate) fn hear(&mut self, readings: &Readings<'_>) -> Said {
        let at = instant(readings.antenna.at);
        let mut said = Said::default();
        for (kind, radios) in [(UnitKind::Com, &self.coms), (UnitKind::Nav, &self.navs)] {
            let radios = (1..=u8::MAX).zip(radios);
            let radios = radios.map(|(number, radio)| {
                let radio = Radio {
                    active: khz(radio.active),
                    standby: khz(radio.standby),
                    ..Radio::default()
                };
                Message::measured(at, kind, number, radio)
            });
            said.radios.extend(radios);
        }
        for (number, nav) in (1..=u8::MAX).zip(&mut self.navs) {
            let signal = Message::measured(at, UnitKind::Nav, number, nav.signal(readings));
            said.signals.push(signal);
        }
        for (number, dme) in (1..=u8::MAX).zip(&mut self.dmes) {
            let dme = Message::measured(at, UnitKind::Dme, number, dme.distance(readings));
            said.dmes.push(dme);
        }
        for (number, adf) in (1..=u8::MAX).zip(&mut self.adfs) {
            let adf = Message::measured(at, UnitKind::Adf, number, adf.bearing(readings));
            said.adfs.push(adf);
        }
        said.markers = self.markers.as_mut().map(|markers| {
            let heard = markers.hear(readings, at);
            Message::measured(at, UnitKind::MarkerReceiver, 1, heard)
        });
        said
    }

    /// Forgets what was heard, which belongs to another flight. The frequencies and the switch
    /// stay.
    pub(crate) fn forget(&mut self) {
        for receiver in self.navs.iter_mut().chain(&mut self.dmes) {
            receiver.set = NavReceiver::default();
        }
        if let Some(markers) = &mut self.markers {
            markers.lit = [None; 3];
        }
    }
}

impl Tuned {
    fn signal(&mut self, readings: &Readings<'_>) -> NavSignal {
        let on = NavSignal {
            khz: khz(self.active),
            is_on: Reading::told(true),
            ..NavSignal::default()
        };
        let Some(active) = self.active else {
            return on;
        };
        match (self.set).listen(active, &readings.antenna, readings.around) {
            Ok(Some(reception)) => received(on, &reception),
            Ok(None) => NavSignal {
                heard: Reading::told(Heard::Nothing),
                ..on
            },
            // Where a way cannot be worked out nobody knows whether a station is heard.
            Err(_) => on,
        }
    }

    fn distance(&mut self, readings: &Readings<'_>) -> Dme {
        let on = Dme {
            khz: khz(self.active),
            is_on: Reading::told(true),
            ..Dme::default()
        };
        let Some(active) = self.active else {
            return on;
        };
        match (self.set).range(active, &readings.antenna, readings.around) {
            Ok(Some(DmeReading {
                ident,
                slant_m,
                closing_m_s,
            })) => Dme {
                is_heard: Reading::told(true),
                letters: letters(ident),
                distance: within(slant_m / MILE_M, 0.0, FARTHEST_NM),
                closing: within(closing_m_s * KNOTS, -FASTEST_KT, FASTEST_KT),
                ..on
            },
            Ok(None) => Dme {
                is_heard: Reading::told(false),
                ..on
            },
            Err(_) => on,
        }
    }

    fn bearing(&self, readings: &Readings<'_>) -> Adf {
        let on = Adf {
            khz: adf_khz(self.active),
            is_on: Reading::told(true),
            ..Adf::default()
        };
        let Some(active) = self.active else {
            return on;
        };
        match direction(active, &readings.antenna) {
            Some(AdfReading {
                ident,
                relative_bearing_rad,
            }) => Adf {
                is_heard: Reading::told(true),
                letters: letters(ident),
                relative_bearing: within(
                    relative_bearing_rad.to_degrees().rem_euclid(360.0),
                    0.0,
                    360.0,
                ),
                ..on
            },
            None => Adf {
                is_heard: Reading::told(false),
                ..on
            },
        }
    }
}

/// `on` with what the simulator hears. Its needles go to the right and up above zero, to where the
/// beam lies.
fn received(on: NavSignal, reception: &Reception) -> NavSignal {
    let on = NavSignal {
        letters: letters(reception.ident),
        ..on
    };
    match reception.field {
        Field::Vor { radial_deg } => NavSignal {
            heard: Reading::told(Heard::Vor),
            radial: within(radial_deg, 0.0, 360.0),
            hears_slope: Reading::told(false),
            ..on
        },
        Field::Localizer {
            course_deg,
            ddm,
            glide_ddm,
        } => NavSignal {
            heard: Reading::told(Heard::Localizer),
            inbound: within(course_deg.rem_euclid(360.0), 0.0, 360.0),
            beam: Deflection {
                by: scales(ddm / LOCALIZER_FULL_SCALE_DDM),
                is_least: ddm.abs() >= CLEARANCE_DDM,
            },
            hears_slope: Reading::told(glide_ddm.is_some()),
            slope: Deflection {
                by: glide_ddm.map_or(Reading::no_data(), |ddm| scales(ddm / GLIDE_FULL_SCALE_DDM)),
                is_least: false,
            },
            ..on
        },
    }
}

impl Lamps {
    fn hear(&mut self, readings: &Readings<'_>, at: Time) -> Markers {
        let now = lamps(&readings.antenna, self.sensitivity);
        for (lit, is_lit) in (self.lit.iter_mut()).zip([now.outer, now.middle, now.inner]) {
            if is_lit {
                *lit = Some(at);
            }
        }
        let [outer, middle, inner] = self.lit.map(|lit| {
            let since = lit.and_then(|lit| at.since(lit));
            Reading::told(since.is_some_and(|since| since <= BETWEEN_TONES))
        });
        Markers {
            is_on: Reading::told(true),
            outer,
            middle,
            inner,
        }
    }
}

/// The one of the `channels` that is `asked` for.
fn channel(asked: Kilohertz, channels: Channels) -> Result<u32, NotSet> {
    let khz = asked.0 as u32;
    let is_one = f64::from(khz) == asked.0 && channels.has(khz);
    is_one.then_some(khz).ok_or(NotSet::NoChannel)
}

fn adf_channel(asked: Kilohertz) -> Result<u32, NotSet> {
    let khz = asked.0 as u32;
    let is_one = f64::from(khz) == asked.0 && is_adf_channel(khz);
    is_one.then_some(khz).ok_or(NotSet::NoChannel)
}

fn adf_khz(channel: Option<u32>) -> Reading<Kilohertz> {
    let [first, last] = ADF_KHZ.map(f64::from);
    channel.map_or(Reading::no_data(), |khz| {
        within(f64::from(khz), first, last)
    })
}

fn khz(channel: Option<u32>) -> Reading<Kilohertz> {
    let [first, last] = FREQUENCIES;
    channel.map_or(Reading::no_data(), |khz| {
        within(f64::from(khz), first, last)
    })
}

fn scales(by: f64) -> Reading<FullScales> {
    within(by, -MOST_SCALES, MOST_SCALES)
}

/// The letters of a station, which the simulator fills up with zeros.
fn letters(ident: [u8; 4]) -> Reading<Ident> {
    let text = core::str::from_utf8(&ident).ok();
    let text = text.map(|text| text.trim_end_matches(['\0', ' ']));
    let letters = text.filter(|text| !text.is_empty());
    let letters = letters.and_then(|text| Ident::new(text).ok());
    letters.map_or(Reading::no_data(), Reading::told)
}
