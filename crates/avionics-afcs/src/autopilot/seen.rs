// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the deck is given: what it draws, what the servos are to do, and the causes.

use avionics_base::cause::{About, AutopilotCause, Cause, What};
use avionics_base::legs::Side;
use avionics_base::readings::Unit;
use serde::{Deserialize, Serialize};

use super::{Autopilot, Situation, Test};
use crate::answer::Causes;
use crate::demand::{ServoDemand, TrimDemand};
use crate::inputs::Controller;
use crate::modes::{Lateral, Vertical};
use crate::shown::{
    Armed, Director, FailedServos, Nose, Protection, Reference, ServoTest, ServosShown, Shown,
    SpeedLimit, TrimShown,
};

/// What was read last, as far as the deck is told of it.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub(super) struct Seen {
    has_attitude: bool,
    /// Nobody and nothing keeps the servos from having power.
    has_power: bool,
    are_ready: bool,
    has_system_failed: bool,
    /// The servos that have failed: that of the roll, of the pitch, of the yaw and of the trim.
    failed: [Option<Unit>; 4],
    /// The crew steers by hand.
    is_steered: bool,
    trim: TrimDemand,
    watches: bool,
    waits_for_lower_altitude: bool,
}

impl Autopilot {
    /// Notes what the deck is told of the present `situation`.
    pub(super) fn look(&mut self, situation: &Situation<'_>) {
        let still_levels = self.engaged && self.vertical == Vertical::Level;
        self.protection.levels = self.protection.levels && still_levels;
        let servos = &situation.servos;
        let has_attitude = situation.state().is_some();
        let works = servos.controller == Controller::Works;
        let trims = has_attitude && servos.trims;
        let is_stuck = self.watched.switch.is_stuck;
        let flies = self.engaged && !servos.is_steered;
        let airspeed_kt = situation.air_state().map(|air| air.ias_kt);
        let rate = situation.of.trim_rate.at(airspeed_kt);
        let [roll, pitch, yaw, trim] = servos.failed;
        self.seen = Seen {
            has_attitude,
            has_power: works && !servos.disconnect_held,
            are_ready: servos.fly,
            has_system_failed: servos.controller == Controller::Failed,
            failed: [
                roll,
                pitch,
                yaw.filter(|_| situation.of.fitted.yaw_damper),
                trim,
            ],
            is_steered: servos.is_steered,
            trim: match servos.trim_asked.filter(|_| trims && !is_stuck) {
                Some(way) => TrimDemand::ByHand { way, rate },
                None if trims && flies && !situation.on_ground => TrimDemand::Automatic,
                None => TrimDemand::Off,
            },
            watches: self.watches(situation),
            waits_for_lower_altitude: self.waits_for_lower_altitude(situation),
        };
    }

    /// What the servos are to do: follow the director, or push back at the envelope.
    #[must_use]
    pub fn demand(&self) -> ServoDemand {
        let flies = self.engaged && !self.seen.is_steered;
        ServoDemand {
            power: self.seen.has_power,
            follow: flies.then_some(self.commands).flatten(),
            push: self.protection.push(),
            yaw: self.yaw_damper,
            trim: self.seen.trim,
        }
    }

    /// What a deck draws.
    #[must_use]
    pub fn shown(&self) -> Shown {
        let seen = &self.seen;
        let tone = self.of.get().alerts.tone;
        let disconnected =
            |alert: &Option<super::Disconnect>| alert.as_ref().map(|of| of.shown(tone));
        Shown {
            director: self.director.then(|| self.director_shown()),
            has_attitude: seen.has_attitude,
            is_engaged: self.engaged,
            is_steered_by_hand: seen.is_steered,
            disconnected: disconnected(&self.disconnect),
            is_yaw_damped: self.yaw_damper,
            yaw_undamped: disconnected(&self.yaw_disconnect),
            servos: self.servos_shown(),
            speed: self.speed,
            protection: Protection {
                is_on: self.protection.is_on,
                watches: seen.watches,
                push: self.protection.push(),
            },
            waits_for_lower_altitude: seen.waits_for_lower_altitude,
        }
    }

    fn servos_shown(&self) -> ServosShown {
        let [roll, pitch, yaw, trim] = self.seen.failed.map(|unit| unit.is_some());
        ServosShown {
            are_ready: self.seen.are_ready,
            test: match self.test {
                Test::NotBegun => ServoTest::NotBegun,
                Test::Runs(_) => ServoTest::Runs,
                Test::Passed => ServoTest::Passed,
                Test::Failed => ServoTest::Failed,
            },
            failed: FailedServos { roll, pitch, yaw },
            has_system_failed: self.seen.has_system_failed,
            trim: if trim {
                TrimShown::Failed
            } else if self.watched.switch.is_stuck {
                TrimShown::SwitchStuck
            } else {
                TrimShown::Works
            },
            roll_effort: self.watched.roll.told(Side::Right, Side::Left),
            pitch_effort: self.watched.pitch.told(Nose::Up, Nose::Down),
        }
    }

    fn director_shown(&self) -> Director {
        let kept = &self.reference;
        Director {
            lateral: self.lateral,
            vertical: self.vertical,
            lateral_armed: self.lateral_armed,
            vertical_armed: Armed {
                altitude: self.altitude_armed,
                descent: self.descent_armed.is_some(),
                path: self.path_armed,
            },
            set_back: self.set_back(),
            kept_bank_deg: (self.lateral == Lateral::Roll).then_some(kept.roll_deg),
            reference: match self.vertical {
                Vertical::Pitch => Some(Reference::Pitch(kept.pitch_deg)),
                Vertical::SelectedCapture | Vertical::DescentCapture | Vertical::Altitude => {
                    Some(Reference::Altitude(kept.altitude_ft))
                }
                Vertical::VerticalSpeed => Some(Reference::VerticalSpeed(kept.vs_fpm)),
                Vertical::Airspeed | Vertical::Glide => Some(Reference::Airspeed(kept.ias_kt)),
                Vertical::Descent
                | Vertical::Glidepath
                | Vertical::Glideslope
                | Vertical::Level
                | Vertical::Takeoff
                | Vertical::GoAround => None,
            },
            commands: self.commands,
            flashing: self.flashing.shown(),
        }
    }

    /// Every cause that holds now.
    pub(super) fn causes(&self) -> Causes {
        use AutopilotCause as Of;
        let seen = &self.seen;
        let let_go = |alert: &Option<super::Disconnect>, [by_hand, by_itself]: [Of; 2]| {
            let alert = alert.as_ref()?;
            Some(if alert.is_by_itself() {
                by_itself
            } else {
                by_hand
            })
        };
        let flashing = &self.flashing;
        let of_deck = [
            let_go(
                &self.disconnect,
                [Of::DisconnectedByHand, Of::DisconnectedByItself],
            ),
            let_go(
                &self.yaw_disconnect,
                [Of::YawDamperOffByHand, Of::YawDamperOffByItself],
            ),
            flashing.lost_lateral.as_ref().map(|_| Of::LateralModeLost),
            flashing
                .lost_vertical
                .as_ref()
                .map(|_| Of::VerticalModeLost),
            match self.speed.beyond {
                Some(SpeedLimit::Slowest) => Some(Of::TooSlow),
                Some(SpeedLimit::Fastest) => Some(Of::TooFast),
                None => self.speed.nears_slowest.then_some(Of::NearsSlowest),
            },
            self.protection.levels.then_some(Of::LevelsByItself),
            self.watched.switch.is_stuck.then_some(Of::TrimSwitchStuck),
            self.watched.roll.told(Of::EffortRight, Of::EffortLeft),
            self.watched.pitch.told(Of::EffortUp, Of::EffortDown),
            seen.has_system_failed.then_some(Of::SystemFailed),
            match self.test {
                Test::Runs(_) => Some(Of::TestRuns),
                Test::Failed => Some(Of::TestFailed),
                Test::NotBegun | Test::Passed => None,
            },
            seen.waits_for_lower_altitude
                .then_some(Of::WaitsForLowerAltitude),
        ];
        let of_deck = of_deck.into_iter().flatten();
        let of_deck = of_deck.map(|cause| Cause::new(What::Autopilot(cause), About::Deck));
        let servos = seen.failed.into_iter().flatten();
        let servos =
            servos.map(|unit| Cause::new(What::Autopilot(Of::ServoFailed), About::Unit(unit)));
        let mut causes = Causes::new();
        for cause in of_deck.chain(servos) {
            // There is room for all that can hold at once.
            causes.push(cause).ok();
        }
        causes
    }
}
