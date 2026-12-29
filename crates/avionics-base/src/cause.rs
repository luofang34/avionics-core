// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What lasts and concerns the crew, as facts without words: words, colours, sounds and how
//! urgent each is are of each deck.
//!
//! A part gives the causes that hold now in a list of its own at every step; one that is not in
//! it any more has ended. The list has room for every cause that the part can give at once, and
//! a test of the part holds that.

mod autopilot;
#[cfg(test)]
mod tests;
mod unit;

pub use autopilot::AutopilotCause;
pub use unit::FaultKind;

use crate::readings::Unit;

/// Something that lasts and concerns the crew. A deck finds its words and how urgent it is by
/// all of it: the same fault weighs more in one unit than in another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cause {
    what: What,
    about: About,
    stage: u8,
}

/// What a cause is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum About {
    /// The whole deck.
    Deck,
    /// A unit of the aircraft.
    Unit(Unit),
    /// One of several things that a part knows, such as an airspace or a point of the plan. The
    /// part gives it a number, keeps that for as long as the cause lasts, and says what it is
    /// when it is asked.
    Item(u32),
}

/// What a cause is. A deck has a line for each, by a `match` without a rest, so one that is
/// added here does not compile there until it has its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum What {
    /// Something is wrong with a unit.
    Unit(FaultKind),
    /// The autopilot has something to tell.
    Autopilot(AutopilotCause),
}

impl What {
    /// How many stages it has, one at least.
    #[must_use]
    pub const fn stages(self) -> u8 {
        match self {
            Self::Unit(_) | Self::Autopilot(_) => 1,
        }
    }

    /// Every one there is, for the test of a deck that none is without its line.
    pub fn all() -> impl Iterator<Item = Self> {
        let units = FaultKind::ALL.into_iter().map(Self::Unit);
        units.chain(AutopilotCause::ALL.into_iter().map(Self::Autopilot))
    }
}

impl Cause {
    /// One in its first stage.
    #[must_use]
    pub const fn new(what: What, about: About) -> Self {
        Self {
            what,
            about,
            stage: 0,
        }
    }

    /// The same in `stage`, counted from zero; none beyond [`What::stages`]. The part that gives
    /// a cause sees to it that the stage does not go up and down with every gust.
    #[must_use]
    pub const fn in_stage(self, stage: u8) -> Option<Self> {
        if stage < self.what.stages() {
            Some(Self { stage, ..self })
        } else {
            None
        }
    }

    /// What it is.
    #[must_use]
    pub const fn what(&self) -> What {
        self.what
    }

    /// What it is about.
    #[must_use]
    pub const fn about(&self) -> About {
        self.about
    }

    /// How far it has gone, from zero on.
    #[must_use]
    pub const fn stage(&self) -> u8 {
        self.stage
    }

    /// Whether `other` is the same thing, however far it has gone. One that goes up or down a
    /// stage is not over and begun again.
    #[must_use]
    pub fn is_same_as(&self, other: &Self) -> bool {
        self.what == other.what && self.about == other.about
    }
}
