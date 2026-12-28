// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The pressure that the crew sets an altimeter to.

use serde::{Deserialize, Serialize};

use crate::laws::HPA_PER_INHG;

/// What a crew can turn the setting to, both ends among it: hundredths of an inch of mercury, and whole
/// hectopascals. Basis: assumed; no paper says how far such a knob goes.
const INCHES: [u16; 2] = [2_600, 3_200];
const HECTOPASCALS: [u16; 2] = [880, 1_084];
/// The pressure of the standard atmosphere in both.
const STANDARD_INCHES: u16 = 2_992;
const STANDARD_HECTOPASCALS: u16 = 1_013;

/// What an altimeter is set to. The crew chooses it, so it is no reading: it has no age and
/// does not fail. It is kept as it was chosen, in the steps in which each unit is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AltimeterSetting {
    /// The pressure of the standard atmosphere, for flight levels.
    #[default]
    Standard,
    /// Hundredths of an inch of mercury.
    InchesOfMercury {
        /// 2992 is 29.92 inches.
        hundredths: u16,
    },
    /// Hectopascals.
    Hectopascals {
        /// Whole ones.
        whole: u16,
    },
}

/// The unit in which the crew sets an altimeter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PressureUnit {
    /// Inches of mercury.
    #[default]
    Inches,
    /// Hectopascals.
    Hectopascals,
}

impl AltimeterSetting {
    /// The setting after so many `clicks` of its knob, up above zero: hundredths of an inch or whole
    /// hectopascals. From the standard atmosphere it goes on from the figures of that.
    ///
    /// ```
    /// use avionics_base::readings::{AltimeterSetting, PressureUnit};
    ///
    /// let turned = AltimeterSetting::Standard.turned(-1, PressureUnit::Inches);
    /// assert_eq!(turned, AltimeterSetting::InchesOfMercury { hundredths: 2991 });
    /// ```
    #[must_use]
    pub fn turned(self, clicks: i8, unit: PressureUnit) -> Self {
        let turn = |from: u16, [least, greatest]: [u16; 2]| {
            from.saturating_add_signed(i16::from(clicks))
                .max(least)
                .min(greatest)
        };
        let from = match (self, unit) {
            (Self::Standard, PressureUnit::Inches) => Self::InchesOfMercury {
                hundredths: STANDARD_INCHES,
            },
            (Self::Standard, PressureUnit::Hectopascals) => Self::Hectopascals {
                whole: STANDARD_HECTOPASCALS,
            },
            _ => self.in_unit(unit),
        };
        match from {
            Self::Standard => from,
            Self::InchesOfMercury { hundredths } => Self::InchesOfMercury {
                hundredths: turn(hundredths, INCHES),
            },
            Self::Hectopascals { whole } => Self::Hectopascals {
                whole: turn(whole, HECTOPASCALS),
            },
        }
    }

    /// The same setting in another `unit`, as near to what it was as that unit has it. That of the
    /// standard atmosphere stays what it is.
    #[must_use]
    pub fn in_unit(self, unit: PressureUnit) -> Self {
        // The sums are in the range of the whole numbers, and cutting them off rounds them.
        match (self, unit) {
            (Self::InchesOfMercury { hundredths }, PressureUnit::Hectopascals) => {
                let whole = (f64::from(hundredths) / 100.0 * HPA_PER_INHG + 0.5) as u16;
                let [least, greatest] = HECTOPASCALS;
                Self::Hectopascals {
                    whole: whole.clamp(least, greatest),
                }
            }
            (Self::Hectopascals { whole }, PressureUnit::Inches) => {
                let hundredths = (f64::from(whole) / HPA_PER_INHG * 100.0 + 0.5) as u16;
                let [least, greatest] = INCHES;
                Self::InchesOfMercury {
                    hundredths: hundredths.clamp(least, greatest),
                }
            }
            _ => self,
        }
    }
}

#[cfg(test)]
mod tests;
