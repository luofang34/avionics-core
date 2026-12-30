// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The pitch and roll servos and the motor of the pitch trim.

use avionics_afcs::demand::{Commands, ServoDemand, TrimDemand};
use avionics_base::readings::{TrimWay, Yoke};
use avionics_base::step::Clock;

use crate::effort::Effort;
use crate::gains::CheckedGains;
use crate::turning::{Seen, Turning, passed};

/// Where the controls stand, as shares of their travel: right and nose up are positive.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Controls {
    /// The ailerons.
    pub roll: f64,
    /// The elevator.
    pub pitch: f64,
    /// The elevator trim.
    pub trim: f64,
}

/// The pitch and roll servos and the motor of the pitch trim.
#[derive(Debug, Clone, PartialEq)]
pub struct Servos {
    gains: CheckedGains,
    /// It goes while the servos or the motor work.
    clock: Clock,
    /// What the servos do with the ailerons and the elevator, while they are engaged.
    turning: Option<Turning>,
    /// What they hold of the ailerons and the elevator.
    efforts: [Effort; 2],
    /// The elevator holds enough for the motor to run by itself.
    trimming: bool,
    /// It runs, by itself or by the switch.
    is_running: bool,
    /// Where they moved the controls in the last step.
    put: Option<Controls>,
}

impl Servos {
    /// Servos that hold nothing yet.
    #[must_use]
    pub const fn new(gains: CheckedGains) -> Self {
        Self {
            gains,
            clock: Clock::new(),
            turning: None,
            efforts: [Effort::NONE; 2],
            trimming: false,
            is_running: false,
            put: None,
        }
    }

    /// Moves the `controls` as the autopilot has `asked` by what is `seen`. While neither the
    /// servos nor the trim motor move any there is nothing to send, and the pilot has them.
    ///
    /// It is to be called at every [step](avionics_base::time::STEP) of the clock, as every part of
    /// the avionics: a [rate](avionics_base::step::Rate) is known only then. At an instant that is
    /// no later than the last one the controls stay where they were put.
    ///
    /// What is no number asks for nothing, and controls of which nobody knows where they stand are
    /// not moved.
    ///
    /// The disconnect button on the `yoke` takes the power from both for as long as it is held,
    /// whatever is asked. While nothing is known of it, it counts as let go.
    pub fn drive(
        &mut self,
        asked: &ServoDemand,
        yoke: &Yoke,
        seen: &Seen,
        controls: Controls,
    ) -> Option<Controls> {
        let is_known = [controls.roll, controls.pitch, controls.trim]
            .iter()
            .all(|control| control.is_finite());
        let is_asked = |of: &Commands| of.roll_deg.is_finite() && of.pitch_deg.is_finite();
        let follow = asked.follow.filter(is_asked).zip(seen.lies());
        let switched = by_hand(asked.trim);
        if !(has_power(asked, yoke) && is_known) || (follow.is_none() && switched.is_none()) {
            *self = Self::new(self.gains);
            return None;
        }
        let Ok(tick) = self.clock.tick(seen.now) else {
            return self.put;
        };
        let gains = *self.gains.get();
        let passed = passed(&tick);
        let passed_s = passed.as_secs_f64();
        let mut moved = controls;
        if let Some(rate) = switched {
            let trim = moved.trim + rate * gains.switch_per_s * passed_s;
            moved.trim = trim.clamp(-1.0, 1.0);
        }
        if let Some((follow, lie)) = follow {
            // They take the controls over where the pilot has them.
            let begun = Turning::from([controls.roll, controls.pitch]);
            let turning = self.turning.get_or_insert(begun);
            let to = [follow.roll_deg, follow.pitch_deg].map(Some);
            let by = (&lie, seen, &tick);
            [moved.roll, moved.pitch] = turning.toward(to, by, &gains, [gains.most; 2]);
            let is_automatic = asked.trim == TrimDemand::Automatic;
            for (effort, holds) in self.efforts.iter_mut().zip([moved.roll, moved.pitch]) {
                effort.go_on(holds, passed, &self.gains);
            }
            moved.trim = self.trim(moved.trim, is_automatic, passed_s);
        } else {
            (self.turning, self.efforts, self.trimming) = (None, [Effort::NONE; 2], false);
        }
        self.is_running = switched.is_some() || self.trimming;
        self.put = Some(moved);
        self.put
    }

    /// Runs the motor from where the `trim` stands until the elevator servo holds nothing. While it
    /// must not run by itself that servo goes on holding, and what it holds is still told.
    fn trim(&mut self, trim: f64, is_automatic: bool, passed_s: f64) -> f64 {
        let gains = self.gains.get();
        let [_, elevator] = self.efforts.map(Effort::of_control);
        let [from, until] = gains.trim_between;
        let bears = if self.trimming { until } else { from };
        self.trimming = is_automatic && elevator.abs() > bears;
        let run = if self.trimming {
            elevator.signum() * gains.trim_per_s * passed_s
        } else {
            0.0
        };
        (trim + run).clamp(-1.0, 1.0)
    }

    /// They have hold of the ailerons and the elevator since the last step. The motor of the trim may
    /// run without them.
    #[must_use]
    pub const fn are_engaged(&self) -> bool {
        self.turning.is_some()
    }

    /// The motor of the trim runs since the last step, by itself or as the crew has it. It goes on running
    /// at the end of its way, where the trim stands, so the trim alone does not tell.
    #[must_use]
    pub const fn is_trimming(&self) -> bool {
        self.is_running
    }

    /// The steady effort of the roll and of the pitch servo, each as a share of the most that it can:
    /// right and nose up are positive.
    #[must_use]
    pub fn efforts(&self) -> [f64; 2] {
        self.efforts.map(|effort| effort.share(&self.gains))
    }
}

/// The servos may have power. The button on the yoke is asked for beside the demand, which is as old as
/// the last step of the autopilot. While nothing is known of it, it counts as let go.
pub(crate) fn has_power(asked: &ServoDemand, yoke: &Yoke) -> bool {
    asked.power && yoke.disconnect.known() != Some(true)
}

/// How fast the crew has the motor run, as a share of its fastest: nose up is positive. None where
/// nobody asks for it, or for no speed.
fn by_hand(trim: TrimDemand) -> Option<f64> {
    let TrimDemand::ByHand { way, rate } = trim else {
        return None;
    };
    let rate = (rate > 0.0).then(|| rate.min(1.0))?;
    Some(match way {
        TrimWay::NoseUp => rate,
        TrimWay::NoseDown => -rate,
    })
}
