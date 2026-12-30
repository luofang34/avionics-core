// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the crew is told of for a while, and until when.

use core::time::Duration;

use avionics_base::step::{Tick, Timer};
use serde::{Deserialize, Serialize};

use super::Autopilot;
use crate::modes::{Lateral, Vertical};
use crate::shown::{Disconnected, Flashing, Lost};

/// How long a change of a mode is flashed.
const FLASH: Duration = Duration::from_secs(10);

/// How something has let go of the controls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Disconnect {
    by_itself: bool,
    since: Timer,
    is_silenced: bool,
}

impl Disconnect {
    /// The crew has asked for it. It is told of for a while.
    pub(super) const fn by_hand() -> Self {
        Self {
            by_itself: false,
            since: Timer::new(),
            is_silenced: false,
        }
    }

    /// Nobody has. It is told of until the crew answers.
    pub(super) const fn by_itself() -> Self {
        Self {
            by_itself: true,
            ..Self::by_hand()
        }
    }

    pub(super) const fn is_by_itself(&self) -> bool {
        self.by_itself
    }

    /// As the crew is told of it. One by hand has a tone for no longer than `tone`, and the crew
    /// can end that of either sooner.
    pub(super) fn shown(&self, tone: Option<Duration>) -> Disconnected {
        let since = self.since.elapsed();
        let is_over = !self.by_itself && tone.is_some_and(|tone| since >= tone);
        Disconnected {
            by_itself: self.by_itself,
            since,
            flashes: true,
            sounds: !self.is_silenced && !is_over,
        }
    }
}

/// What flashes because a mode has changed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(super) struct Flashes {
    /// How long ago the lateral mode became active by itself.
    pub(super) lateral: Option<Timer>,
    /// How long ago the vertical mode became active by itself.
    pub(super) vertical: Option<Timer>,
    /// How long ago the reference, or its mode, was changed.
    pub(super) reference: Option<Timer>,
    /// A lateral mode lost its data, and how long ago.
    pub(super) lost_lateral: Option<(Lateral, Timer)>,
    /// A vertical mode lost its data, and how long ago.
    pub(super) lost_vertical: Option<(Vertical, Timer)>,
}

impl Flashes {
    /// Goes on to `tick`, and ends what has flashed long enough.
    fn step(&mut self, tick: &Tick) {
        let ends = |since: &mut Timer| since.step(tick, true) >= FLASH;
        self.lateral.take_if(ends);
        self.vertical.take_if(ends);
        self.reference.take_if(ends);
        self.lost_lateral.take_if(|(_, since)| ends(since));
        self.lost_vertical.take_if(|(_, since)| ends(since));
    }

    pub(super) fn shown(&self) -> Flashing {
        let ago = |since: &Option<Timer>| since.as_ref().map(Timer::elapsed);
        Flashing {
            lateral: ago(&self.lateral),
            vertical: ago(&self.vertical),
            reference: ago(&self.reference),
            lost_lateral: self.lost_lateral.as_ref().map(lost),
            lost_vertical: self.lost_vertical.as_ref().map(lost),
        }
    }
}

const fn lost<M: Copy>((mode, since): &(M, Timer)) -> Lost<M> {
    Lost {
        mode: *mode,
        since: since.elapsed(),
    }
}

impl Autopilot {
    /// Goes on to `tick` with all that the crew is told of for a while.
    pub(super) fn go_on_telling(&mut self, tick: &Tick) {
        self.flashing.step(tick);
        let flash = self.of.get().alerts.flash;
        for alert in [&mut self.disconnect, &mut self.yaw_disconnect] {
            alert.take_if(|alert| {
                let since = alert.since.step(tick, true);
                !alert.by_itself && since >= flash
            });
        }
    }

    /// Ends the alert of a disconnection.
    pub(super) fn acknowledge(&mut self) {
        self.disconnect = None;
        self.yaw_disconnect = None;
    }

    /// Ends its tone and leaves its sign.
    pub(super) fn silence(&mut self) {
        let alerts = [&mut self.disconnect, &mut self.yaw_disconnect];
        for alert in alerts.into_iter().flatten() {
            alert.is_silenced = true;
        }
    }
}
