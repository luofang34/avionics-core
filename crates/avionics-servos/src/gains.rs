// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! How strongly the servos of one aircraft work.

use avionics_afcs::installation::Fault;

/// How strongly the servos work. All of it belongs to the aircraft and to the controls that its
/// simulator gives it, so there is no default. The servos take none that has not been
/// [checked](Self::checked).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gains {
    /// The airspeed they are for, knots: the controls work with the square of the speed.
    pub at_kt: f64,
    /// The least and the most that the controls are moved, in parts of what they are at that
    /// airspeed, however fast or slow the aircraft is.
    pub by_speed: [f64; 2],
    /// Rate of roll per degree off the bank asked for, and the fastest, degrees per second.
    pub roll_rate: [f64; 2],
    /// The same in pitch.
    pub pitch_rate: [f64; 2],
    /// Share of the ailerons' travel for each degree per second off that rate, and for each
    /// degree that adds up to.
    pub roll: [f64; 2],
    /// The same for the elevator.
    pub pitch: [f64; 2],
    /// The most the servos hold of either control.
    pub most: f64,
    /// The most that the strongest push of the envelope protection has of either control. A weaker
    /// one has less. Nothing where the servos do not push.
    pub greatest_push: f64,
    /// The most that any push has of either control, however strong it is. It cuts the strong ones and
    /// leaves a weak one as it is, where a smaller [`greatest_push`](Self::greatest_push) would make
    /// that weaker too. The whole control cuts nothing.
    pub push_limit: f64,
    /// What a servo has to hold steadily is what it holds on average over this long, seconds. The
    /// trim motor goes by it.
    pub steady_over_s: f64,
    /// What the elevator holds steadily starts the trim motor above the first share and
    /// stops it below the second.
    pub trim_between: [f64; 2],
    /// The speed of the trim motor while it goes by the elevator, full travels per second.
    pub trim_per_s: f64,
    /// Its fastest speed while the crew holds the switch.
    pub switch_per_s: f64,
}

/// Gains that have been checked. Only [`Gains::checked`] makes them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckedGains(Gains);

impl CheckedGains {
    /// The gains.
    #[must_use]
    pub const fn get(&self) -> &Gains {
        &self.0
    }
}

impl Gains {
    /// The gains, if servos can work with them.
    ///
    /// # Errors
    ///
    /// They are refused for the first value that is no finite number, and then for the first that
    /// cannot be meant, such as a control that is moved the wrong way or beyond its travel.
    pub fn checked(self) -> Result<CheckedGains, Fault> {
        let mut values = self.values().into_iter();
        if let Some((name, _)) = values.find(|(_, value)| !value.is_finite()) {
            return Err(Fault::NotFinite(name));
        }
        let mut wrong = self.contradictions().into_iter();
        match wrong.find(|(holds, _)| *holds) {
            Some((_, [value, with])) => Err(Fault::Contradicts { value, with }),
            None => Ok(CheckedGains(self)),
        }
    }

    const fn values(&self) -> [(&'static str, f64); 19] {
        let [least, greatest] = self.by_speed;
        let [roll_per_s, fastest_roll] = self.roll_rate;
        let [pitch_per_s, fastest_pitch] = self.pitch_rate;
        let [roll_at_once, roll_with_time] = self.roll;
        let [pitch_at_once, pitch_with_time] = self.pitch;
        let [starts, stops] = self.trim_between;
        [
            ("at_kt", self.at_kt),
            ("by_speed", least),
            ("by_speed", greatest),
            ("roll_rate", roll_per_s),
            ("roll_rate", fastest_roll),
            ("pitch_rate", pitch_per_s),
            ("pitch_rate", fastest_pitch),
            ("roll", roll_at_once),
            ("roll", roll_with_time),
            ("pitch", pitch_at_once),
            ("pitch", pitch_with_time),
            ("most", self.most),
            ("greatest_push", self.greatest_push),
            ("push_limit", self.push_limit),
            ("steady_over_s", self.steady_over_s),
            ("trim_between", starts),
            ("trim_between", stops),
            ("trim_per_s", self.trim_per_s),
            ("switch_per_s", self.switch_per_s),
        ]
    }

    /// Whether a value cannot be meant, and what it does not fit.
    fn contradictions(&self) -> [(bool, [&'static str; 2]); 13] {
        let [least, greatest] = self.by_speed;
        let [starts, stops] = self.trim_between;
        let is_share = |value: f64| (0.0..=1.0).contains(&value);
        let is_above = |values: [f64; 2]| values.into_iter().all(|value| value > 0.0);
        let is_not_below = |values: [f64; 2]| values.into_iter().all(|value| value >= 0.0);
        let above = "more than nothing";
        let not_below = "nothing or more";
        [
            (self.at_kt <= 0.0, ["at_kt", above]),
            (
                !(0.0 < least && least <= 1.0 && 1.0 <= greatest),
                ["by_speed", "one part at at_kt"],
            ),
            (!is_above(self.roll_rate), ["roll_rate", above]),
            (!is_above(self.pitch_rate), ["pitch_rate", above]),
            (!is_not_below(self.roll), ["roll", not_below]),
            (!is_not_below(self.pitch), ["pitch", not_below]),
            (
                !is_share(self.most) || self.most == 0.0,
                ["most", "a share"],
            ),
            (!is_share(self.greatest_push), ["greatest_push", "a share"]),
            (!is_share(self.push_limit), ["push_limit", "a share"]),
            (self.steady_over_s <= 0.0, ["steady_over_s", above]),
            (
                !(is_share(starts) && 0.0 <= stops && stops <= starts),
                ["trim_between", "the one before"],
            ),
            (self.trim_per_s < 0.0, ["trim_per_s", not_below]),
            (self.switch_per_s < 0.0, ["switch_per_s", not_below]),
        ]
    }
}
