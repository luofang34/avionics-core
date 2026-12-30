// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The altitude at the end of a leg, as the crew wants it.

use avionics_base::navdata::AltitudeLimit;
use serde::{Deserialize, Serialize};

/// A flight level is told in three figures.
const HIGHEST_LEVEL: u16 = 999;

/// What the crew says of the altitude at a leg. The published one stays with the leg, so that it
/// can come back.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum CrewAltitude {
    /// Nothing: the published one counts, where there is one.
    #[default]
    Published,
    /// This one counts, whatever is published.
    Own(AltitudeLimit),
    /// This flight level counts, whatever is published: hundreds of feet by the standard pressure,
    /// in three figures. How high that is by the setting of an altimeter only the deck knows.
    Level(u16),
    /// None counts, whatever is published.
    Off,
}

impl CrewAltitude {
    /// It has no figure that is none.
    pub(crate) fn is_sound(self) -> bool {
        match self {
            Self::Own(limit) => is_sound(limit),
            Self::Level(level) => level <= HIGHEST_LEVEL,
            Self::Published | Self::Off => true,
        }
    }

    /// The altitude of the crew, feet: of a flight level that by the standard pressure.
    pub(crate) const fn limit(self) -> Option<AltitudeLimit> {
        match self {
            Self::Own(limit) => Some(limit),
            Self::Level(level) => Some(AltitudeLimit::At(level as f64 * 100.0)),
            Self::Published | Self::Off => None,
        }
    }
}

impl From<Option<AltitudeLimit>> for CrewAltitude {
    /// For a point without a published one.
    fn from(limit: Option<AltitudeLimit>) -> Self {
        limit.map_or(Self::Published, Self::Own)
    }
}

/// Its figures are numbers.
pub(crate) fn is_sound(limit: AltitudeLimit) -> bool {
    match limit {
        AltitudeLimit::At(ft) | AltitudeLimit::AtOrAbove(ft) | AltitudeLimit::AtOrBelow(ft) => {
            ft.is_finite()
        }
        AltitudeLimit::Between(low, high) => low.is_finite() && high.is_finite(),
    }
}

/// The altitude of the crew at a point of a plan that is kept, in little room: to about a hundredth
/// of a foot. Two altitudes that are the same are kept as one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "Bounds", into = "Bounds")]
pub struct StoredAltitude {
    /// Not lower than this, feet. Minus infinity: as low as wanted.
    low: f32,
    /// Not higher than this, feet. Infinity: as high as wanted.
    high: f32,
    /// Both are by the standard pressure.
    is_level: bool,
}

/// The same in a file, where not every form can write what is infinite.
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Bounds {
    /// Not lower than this, feet, if there is such a bound.
    low: Option<f32>,
    /// Not higher than this.
    high: Option<f32>,
    is_level: bool,
}

impl From<StoredAltitude> for Bounds {
    fn from(kept: StoredAltitude) -> Self {
        let is_bound = |ft: &f32| ft.is_finite();
        Self {
            low: Some(kept.low).filter(is_bound),
            high: Some(kept.high).filter(is_bound),
            is_level: kept.is_level,
        }
    }
}

impl From<Bounds> for StoredAltitude {
    /// Whether that is an altitude at all, [`Plan::restore`](crate::Plan::restore) asks.
    fn from(bounds: Bounds) -> Self {
        Self {
            low: bounds.low.unwrap_or(Self::NONE.low),
            high: bounds.high.unwrap_or(Self::NONE.high),
            is_level: bounds.is_level,
        }
    }
}

impl StoredAltitude {
    /// None.
    pub const NONE: Self = Self {
        low: f32::NEG_INFINITY,
        high: f32::INFINITY,
        is_level: false,
    };

    /// What is kept of `limit`.
    #[must_use]
    pub const fn of(limit: Option<AltitudeLimit>) -> Self {
        let Some(limit) = limit else {
            return Self::NONE;
        };
        match limit {
            AltitudeLimit::At(ft) => Self {
                low: ft as f32,
                high: ft as f32,
                ..Self::NONE
            },
            AltitudeLimit::AtOrAbove(ft) => Self {
                low: ft as f32,
                ..Self::NONE
            },
            AltitudeLimit::AtOrBelow(ft) => Self {
                high: ft as f32,
                ..Self::NONE
            },
            AltitudeLimit::Between(low, high) => Self {
                low: low as f32,
                high: high as f32,
                ..Self::NONE
            },
        }
    }

    /// A crew can have said this.
    pub(crate) fn is_sound(self) -> bool {
        let crew = self.crew();
        crew.is_sound() && Self::from(crew) == self
    }

    /// What the crew says of the altitude there, once the plan is taken out again.
    #[must_use]
    pub fn crew(self) -> CrewAltitude {
        if self.is_level {
            CrewAltitude::Level((self.low / 100.0) as u16)
        } else {
            self.limit().into()
        }
    }

    /// The altitude again: of a flight level that by the standard pressure.
    #[must_use]
    pub fn limit(self) -> Option<AltitudeLimit> {
        let (low, high) = (f64::from(self.low), f64::from(self.high));
        let is_free = (low == f64::NEG_INFINITY, high == f64::INFINITY);
        match is_free {
            (true, true) => None,
            (true, false) => Some(AltitudeLimit::AtOrBelow(high)),
            _ if low.total_cmp(&high).is_eq() => Some(AltitudeLimit::At(low)),
            (false, true) => Some(AltitudeLimit::AtOrAbove(low)),
            (false, false) => Some(AltitudeLimit::Between(low, high)),
        }
    }
}

impl From<CrewAltitude> for StoredAltitude {
    fn from(crew: CrewAltitude) -> Self {
        Self {
            is_level: matches!(crew, CrewAltitude::Level(_)),
            ..Self::of(crew.limit())
        }
    }
}
