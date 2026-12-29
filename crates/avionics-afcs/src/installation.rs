// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! All that differs between aircraft and decks.
//!
//! A deck writes one [`Installation`] down and has it [checked](Installation::checked). A field
//! says what an aircraft has, and its basis stands where a deck fills it in.

mod alerts;
mod banks;
mod fault;
mod ranges;
mod rules;
mod speeds;
mod stability;
mod trim;

use serde::{Deserialize, Serialize};

pub use alerts::{AlertTimes, Effort, TestTimes};
pub use banks::{BankLimits, RollHold, TurnBank};
pub use fault::{Fault, MissingDescentRule, MissingRule};
pub use ranges::{AirspeedOnGround, Range, Ranges, WheelAltitude};
pub use rules::{
    ArcRules, CourseCapture, DescentMet, DescentRules, GoAround, Rules, SteepestAttitude,
};
pub use speeds::{CriticalModes, FastLimit, SlowEnd, SlowLimit, SlowRule, SlowSign, SpeedLimits};
pub use stability::{InFlight, LevelHeights, LevelRule, PushLimit, SlowPush, Stability};
pub use trim::{TrimPoint, TrimRate};

/// What is fitted. What is not has no key, no mode and no sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Fitted {
    /// A key that levels the aircraft. Without one only the envelope protection does it.
    pub level_key: bool,
    /// The mode that turns until the track over the ground is the selected heading.
    pub track_mode: bool,
    /// A yaw damper. It works with the autopilot, and alone.
    pub yaw_damper: bool,
    /// A knob for the bank that is kept.
    pub bank_knob: bool,
    /// A key for the other way along a localizer. With one all other keys mean the front course.
    /// Without, it is the heading that says which way is meant.
    pub back_course_key: bool,
    /// A mode of its own for an approach along a radial, chosen by the approach key.
    pub vor_approach: bool,
    /// A mode for the takeoff. Without one the go-around button is refused on the ground.
    pub takeoff_mode: bool,
    /// The glide without the engine.
    pub glide: bool,
    /// The button on the yoke to steer by hand while the autopilot stays engaged. It works with the
    /// director alone as well. If the director is off, the button turns it on in its default modes,
    /// [`Lateral::Roll`](crate::modes::Lateral::Roll) and
    /// [`Vertical::Pitch`](crate::modes::Vertical::Pitch).
    pub steering_by_hand: bool,
}

/// How one aircraft differs from another.
///
/// Not every rule that it can ask for is written. One that asks for another is
/// [refused](Self::checked), and what a deck gives and draws beside its installation without
/// anything coming of it yet stands at the
/// [autopilot](crate::autopilot::Autopilot#what-it-does-not-do-yet).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Installation {
    /// What is fitted.
    pub fitted: Fitted,
    /// What the modes can keep.
    pub ranges: Ranges,
    /// The steepest attitude in which the servos take the controls. Beyond it the autopilot lets
    /// go, and the envelope protection as well.
    pub steepest: SteepestAttitude,
    /// How steeply the director banks.
    pub banks: BankLimits,
    /// What the modes do by themselves, and when.
    pub rules: Rules,
    /// How long the crew is told of something, and how long the servos test themselves.
    pub alerts: AlertTimes,
    /// The slowest and the fastest airspeed that is flown at.
    pub speeds: SpeedLimits,
    /// The envelope protection, where it is fitted.
    pub stability: Option<Stability>,
    /// From when on the crew is told what a servo has to hold. None where the deck does that by
    /// itself or not at all.
    pub effort: Option<Effort>,
    /// How fast the switch on the yoke runs the pitch trim.
    pub trim_rate: TrimRate,
}

/// An installation that has been checked. Only [`Installation::checked`] makes one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Installation", into = "Installation")]
pub struct CheckedInstallation(Installation);

impl From<CheckedInstallation> for Installation {
    fn from(checked: CheckedInstallation) -> Self {
        checked.0
    }
}

/// What has been written down is checked again when it is read.
impl TryFrom<Installation> for CheckedInstallation {
    type Error = Fault;

    fn try_from(of: Installation) -> Result<Self, Fault> {
        of.checked()
    }
}

impl CheckedInstallation {
    /// The installation.
    #[must_use]
    pub const fn get(&self) -> &Installation {
        &self.0
    }
}

impl Installation {
    /// The installation, if an autopilot can fly by it.
    ///
    /// It is refused for the first of its [faults](Self::faults): a value that is no finite number,
    /// values that contradict each other, or something for which there is no rule yet. So no deck
    /// flies with a rule that it believes to have and that nobody has written.
    pub fn checked(self) -> Result<CheckedInstallation, Fault> {
        match self.faults().next() {
            Some(fault) => Err(fault),
            None => Ok(CheckedInstallation(self)),
        }
    }

    /// All that is wrong with it: first what is no finite number, then what contradicts itself,
    /// then the rules that are missing.
    ///
    /// A [rule is missing](MissingRule) where the installation asks for something that the
    /// autopilot does not do. Another number in a rule that it has is none, nor is a rule that the
    /// aircraft goes without: that one is left out.
    pub fn faults(&self) -> impl Iterator<Item = Fault> + use<> {
        let finite = self.not_finite().map(Fault::NotFinite);
        let contradictions = self
            .contradictions()
            .map(|[value, with]| Fault::Contradicts { value, with });
        let missing = self.missing().map(Fault::NoRule);
        finite.chain(contradictions).chain(missing)
    }

    /// The names of the values that are no finite numbers.
    fn not_finite(&self) -> impl Iterator<Item = &'static str> + use<> {
        let values = self
            .ranges
            .values()
            .chain(self.steepest.values())
            .chain(self.banks.values())
            .chain(self.rules.values())
            .chain(self.speeds.values())
            .chain(self.stability.into_iter().flat_map(|of| of.values()))
            .chain(self.effort.into_iter().flat_map(|of| of.values()))
            .chain(self.trim_rate.values());
        let odd = values.filter(|(_, value)| !value.is_finite());
        odd.map(|(name, _)| name)
    }

    /// The names of the values that do not fit together.
    fn contradictions(&self) -> impl Iterator<Item = [&'static str; 2]> + use<> {
        let pairs = self.ranges.contradictions().into_iter();
        let pairs = pairs
            .chain(self.steepest.contradictions(self))
            .chain(self.banks.contradictions())
            .chain(self.rules.contradictions(self))
            .chain(self.alerts.contradictions())
            .chain(self.speeds.contradictions())
            .chain(
                self.stability
                    .into_iter()
                    .flat_map(|of| of.contradictions()),
            )
            .chain(self.effort.into_iter().flat_map(|of| of.contradictions()))
            .chain(self.trim_rate.contradictions());
        pairs.filter(|(holds, _)| *holds).map(|(_, names)| names)
    }

    /// The rules that it asks for and that nobody has written.
    fn missing(&self) -> impl Iterator<Item = MissingRule> + use<> {
        let fitted = self.fitted;
        let of_fitted = [
            (fitted.back_course_key, MissingRule::BackCourseKey),
            (fitted.vor_approach, MissingRule::VorApproach),
            (fitted.steering_by_hand, MissingRule::SteeringByHand),
        ];
        let rules = of_fitted.into_iter();
        let rules = rules
            .chain(self.ranges.missing())
            .chain(self.banks.missing())
            .chain(self.rules.missing())
            .chain(self.alerts.missing())
            .chain(self.speeds.missing())
            .chain(self.stability.into_iter().flat_map(|of| of.missing()))
            .chain([
                (self.effort.is_some(), MissingRule::SustainedEffort),
                (
                    self.trim_rate != TrimRate::Full,
                    MissingRule::TrimRateByAirspeed,
                ),
            ]);
        rules.filter(|(holds, _)| *holds).map(|(_, rule)| rule)
    }
}

/// A value and its name.
type Named = (&'static str, f64);

/// Whether two values contradict each other, and their names.
type Pair = (bool, [&'static str; 2]);

/// Whether a rule is asked for that is not written.
type Asked = (bool, MissingRule);

#[cfg(test)]
pub(crate) mod tests;
