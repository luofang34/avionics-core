// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The push of the envelope protection.

use avionics_afcs::demand::{Push, ServoDemand};
use avionics_base::readings::Yoke;
use avionics_base::step::Clock;

use crate::gains::CheckedGains;
use crate::law::has_power;
use crate::turning::{Seen, Turning};

/// A smaller share of a control than this nobody feels. The autopilot ends a push only inside the
/// limit, which a bank that its weakest push brings there comes ever nearer to and may never
/// reach. The servos have let go by then, or the pilot would not have the controls alone again.
const LEAST: f64 = 0.001;

/// The servos while the envelope protection pushes against the pilot's hand. They take a part of
/// each control that grows with how far the limit is exceeded, and the hand keeps the rest.
#[derive(Debug, Clone, PartialEq)]
pub struct Protection {
    gains: CheckedGains,
    /// It goes while they push.
    clock: Clock,
    turning: Turning,
    /// What they added in the last step.
    put: Option<[f64; 2]>,
}

impl Protection {
    /// Servos that do not push yet.
    #[must_use]
    pub const fn new(gains: CheckedGains) -> Self {
        Self {
            gains,
            clock: Clock::new(),
            turning: Turning::from([0.0; 2]),
            put: None,
        }
    }

    /// What is to be added to the ailerons and the elevator, right and nose up positive, as the
    /// autopilot has `asked` by what is `seen`. Gives nothing while there is no push that could be
    /// felt, and never on the ground: where the ground is lower in the database than it is, an
    /// aircraft that is parked is taken for one that flies too slowly. A push toward no number is
    /// none.
    ///
    /// As the servos of the autopilot it has no power without that of the demand, and none while the
    /// disconnect button on the `yoke` is held. While there is an attitude to fly it does not push.
    ///
    /// It is to be called at every step of the clock, as [`Servos::drive`](crate::Servos::drive)
    /// is. At an instant that is no later than the last one the push stays as it was.
    pub fn push(&mut self, asked: &ServoDemand, yoke: &Yoke, seen: &Seen) -> Option<[f64; 2]> {
        let gains = *self.gains.get();
        let is_let = has_power(asked, yoke) && asked.follow.is_none();
        let asked = asked.push;
        let is_somewhere = |push: &Push| push.toward_deg.is_finite();
        let asked = [asked.roll, asked.pitch].map(|push| push.filter(is_somewhere));
        // What adds up is held below the limit as well, so that nothing has to run back from beyond it.
        let share = |push: Push| {
            let share = push.share_of(gains.greatest_push)?;
            Some(share.min(gains.push_limit))
        };
        let most = asked.map(|push| push.and_then(share).unwrap_or(0.0));
        let is_felt = most.iter().any(|share| *share >= LEAST);
        let pushes = is_let && is_felt && !seen.is_on_ground();
        let lies = seen.lies().filter(|_| pushes);
        let Some(lie) = lies else {
            *self = Self::new(self.gains);
            return None;
        };
        let Ok(tick) = self.clock.tick(seen.now) else {
            return self.put;
        };
        let to = asked.map(|push| push.map(|push| push.toward_deg));
        let by = (&lie, seen, &tick);
        self.put = Some(self.turning.toward(to, by, &gains, most));
        self.put
    }
}
