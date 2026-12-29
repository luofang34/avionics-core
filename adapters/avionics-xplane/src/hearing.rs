// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What is asked of how the pilot listens to the radios of X-Plane: how loud they are, and which of those to
//! navigate by is heard. The copilot has an audio panel with datarefs of its own, which are left alone.

use avionics_base::readings::{Percent, Range, Reading, UnitKind};
use avionics_base::tuning::Listen;

use crate::datarefs::{self, Part, RADIOS, Radio};
use crate::error::ListenError;
use crate::installation::Installation;
use crate::wire;

/// The datagrams that have a radio of `fitted` listened to as `listen` asks.
pub(crate) fn datagrams(
    listen: &Listen,
    fitted: &Installation,
) -> Result<Vec<Vec<u8>>, ListenError> {
    if !fitted.audio {
        return Err(ListenError::NoPanel);
    }
    let (radio, count) = match listen.radio.kind {
        UnitKind::Com => (Radio::Com, fitted.coms),
        UnitKind::Nav => (Radio::Nav, fitted.navs),
        _ => return Err(ListenError::NoRadio),
    };
    let index = usize::from(listen.radio.number).checked_sub(1);
    let index = index.filter(|index| *index < count.min(RADIOS));
    let index = index.ok_or(ListenError::NoRadio)?;
    let has_letters = radio == Radio::Nav;
    if listen.squelch_off.is_some() || (listen.ident_audio.is_some() && !has_letters) {
        return Err(ListenError::NoSwitch);
    }
    let volume = listen.volume.map(|volume| {
        let share = share(volume).ok_or(ListenError::NoVolume)?;
        Ok(wire::write(&radio.of(Part::Volume, index), share))
    });
    let heard = listen.ident_audio.map(|is_heard| {
        let value = f32::from(u8::from(is_heard));
        Ok(wire::write(&datarefs::listens(index), value))
    });
    volume.into_iter().chain(heard).collect()
}

/// A volume as X-Plane writes it, from none to one. None when it is no volume.
fn share(volume: Percent) -> Option<f32> {
    let range = Range::<Percent>::new(0.0, 100.0)?;
    let percent = Reading::measured(volume.0, range).valid()?;
    // The nearest number of 32 bits is as good as any dial.
    Some((percent.0 / 100.0) as f32)
}
