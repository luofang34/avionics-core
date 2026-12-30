// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What is asked of the radios of X-Plane: their frequencies are written.

use avionics_base::readings::{Kilohertz, Range, Reading, UnitKind};
use avionics_base::tuning::{Tune, is_adf_channel};

use crate::datarefs::receivers::Adf;
use crate::datarefs::{Part, RADIOS, Radio};
use crate::error::TuneError;
use crate::installation::Installation;
use crate::wire;

/// The datagrams that tune a radio of `fitted` as `tune` asks.
pub(crate) fn datagrams(tune: &Tune, fitted: &Installation) -> Result<Vec<Vec<u8>>, TuneError> {
    if tune.radio.kind == UnitKind::Adf {
        return adf_datagrams(tune, fitted);
    }
    let ranges = &fitted.ranges;
    let (radio, count, range) = match tune.radio.kind {
        UnitKind::Com => (Radio::Com, fitted.coms, ranges.com),
        UnitKind::Nav => (Radio::Nav, fitted.navs, ranges.nav),
        _ => return Err(TuneError::NoRadio),
    };
    let index = usize::from(tune.radio.number).checked_sub(1);
    let index = index.filter(|index| *index < count.min(RADIOS));
    let index = index.ok_or(TuneError::NoRadio)?;
    let asked = [(Part::Active, tune.active), (Part::Standby, tune.standby)];
    let asked = asked
        .into_iter()
        .filter_map(|(part, khz)| Some((part, khz?)));
    asked
        .map(|(part, khz)| {
            let value = in_its_unit(radio, khz, range).ok_or(TuneError::NoFrequency)?;
            Ok(wire::write(&radio.of(part, index), value))
        })
        .collect()
}

/// The datagrams that tune the first automatic direction finder of `fitted` as `tune` asks.
fn adf_datagrams(tune: &Tune, fitted: &Installation) -> Result<Vec<Vec<u8>>, TuneError> {
    if !fitted.adf || tune.radio.number != 1 {
        return Err(TuneError::NoRadio);
    }
    let asked = [(Adf::ACTIVE, tune.active), (Adf::STANDBY, tune.standby)];
    let asked = asked
        .into_iter()
        .filter_map(|(path, khz)| Some((path, khz?)));
    asked
        .map(|(path, khz)| {
            let value = khz.0;
            let whole = value as u32;
            let ok = value.is_finite() && f64::from(whole) == value && is_adf_channel(whole);
            ok.then(|| wire::write(path, whole as f32))
                .ok_or(TuneError::NoFrequency)
        })
        .collect()
}

/// A frequency as X-Plane writes it, a whole number. None when the radio does not have it.
fn in_its_unit(radio: Radio, khz: Kilohertz, range: Range<Kilohertz>) -> Option<f32> {
    let khz = Reading::measured(khz.0, range).valid()?.0;
    let units = khz / radio.khz();
    // Whole numbers of this size are exact in 32 bits.
    (units.fract() == 0.0).then_some(units as f32)
}
