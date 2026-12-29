// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The legs of a flight plan as they are published, and the line over the ground that is
//! flown along them.
//!
//! A leg is a way to fly and an end. [`Leg::coded`] makes one of each of the 23 kinds a
//! navigation database has. A [`Row`] is the line flown along a leg: straight pieces and
//! arcs, each beginning where the one before it ends. [`Flown`] follows an aircraft along
//! one leg, and tells when the next is to be taken up. Guidance, map and profile read those
//! pieces and nothing else.

mod coded;
mod corner;
mod ends;
mod flown;
mod goal;
mod hold;
mod pace;
mod pen;
mod plane;
mod reversal;
mod room;
mod row;
mod segment;
mod sound;
#[cfg(test)]
mod tests;
#[cfg(any(test, feature = "demo"))]
pub mod trial;

pub use coded::{Code, Given, LegFault};
pub use flown::{Flown, Moving, Pair, Steer};
pub use hold::{Entry, Round};
pub use pace::{Pace, Turning, Wind, turn_bank_deg};
pub use row::{Begin, MOST_PIECES, Pieces, Row};
pub use segment::{Located, Segment};

use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::memory::Ident;
use crate::navdata::{AltitudeLimit, FixRole};

/// A side to turn to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    /// To the left.
    Left,
    /// To the right.
    Right,
}

impl Side {
    /// 1 to the right, -1 to the left.
    #[must_use]
    pub const fn sign(self) -> f64 {
        match self {
            Self::Left => -1.0,
            Self::Right => 1.0,
        }
    }

    /// The side of a turn by `deg`, positive to the right.
    #[must_use]
    pub const fn of(deg: f64) -> Self {
        if deg < 0.0 { Self::Left } else { Self::Right }
    }

    /// The other side.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// A place with a name.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    /// Its identifier.
    pub ident: Ident,
    /// Where it is.
    pub at: LatLon,
}

/// Which place a course goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum By {
    /// Through the fix the leg ends at.
    To,
    /// Through the fix the leg begins at.
    From,
    /// From wherever the leg begins.
    Here,
}

/// What an arc goes round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum About {
    /// A station: the arc is met wherever the leg before comes to it.
    Station,
    /// A centre of its own: the arc begins at the fix before.
    Point,
}

/// How long the straight parts of a hold are.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Length {
    /// Seconds of flight inbound.
    Time(f64),
    /// Nautical miles.
    Distance(f64),
}

/// How a leg is flown. Courses and headings are true, degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Path {
    /// Nothing is flown: a plan or a procedure begins at the fix.
    Start,
    /// Straight from the fix before.
    Track,
    /// To the fix from wherever the leg begins.
    Direct,
    /// Along a course.
    Course {
        /// The course.
        deg: f64,
        /// What it goes through.
        by: By,
    },
    /// On a heading: the wind moves the line over the ground.
    Heading {
        /// The heading.
        deg: f64,
    },
    /// Round a centre, to the fix.
    Arc {
        /// What gives the centre.
        about: About,
        /// The centre.
        centre: LatLon,
        /// The way it bends.
        turn: Side,
    },
    /// Round a holding pattern at the fix.
    Hold {
        /// Course to the fix.
        inbound_deg: f64,
        /// The way its turns go.
        turn: Side,
        /// Its straight parts.
        length: Length,
    },
    /// Out from the fix, round to the side, and back in.
    Reversal {
        /// Course of the leg that goes out 45 degrees to the side.
        barb_deg: f64,
        /// The way of the turn at its end.
        turn: Side,
        /// All of it stays this close to the fix, nautical miles.
        within_nm: f64,
    },
}

/// What ends a leg.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum End {
    /// Its fix.
    Fix,
    /// An altitude above mean sea level climbed through, feet; round a hold, the fix once
    /// that altitude is reached.
    Altitude(f64),
    /// A distance from a station.
    Distance {
        /// The station.
        station: LatLon,
        /// Nautical miles.
        nm: f64,
        /// It counts on the way out only: a leg that comes in over the station is flown on
        /// to the other side.
        outbound: bool,
    },
    /// A true bearing from a station.
    Radial {
        /// The station.
        station: LatLon,
        /// Degrees.
        deg: f64,
    },
    /// The place where the turn onto the next leg begins.
    NextLeg,
    /// A distance flown from its fix, nautical miles.
    Length(f64),
    /// Nothing but the crew.
    Crew,
}

/// What a speed limit asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeedKind {
    /// This speed.
    At,
    /// It or more.
    AtOrAbove,
    /// It or less.
    AtOrBelow,
}

/// A published speed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LegSpeed {
    /// Indicated airspeed, knots.
    pub kt: f64,
    /// What it asks for.
    pub kind: SpeedKind,
}

/// A leg of a plan.
///
/// Its path and its end are set when it is made, so that only those that belong together
/// exist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Leg {
    path: Path,
    end: End,
    fix: Option<Fix>,
    /// The way the turn onto it goes, where one is published.
    pub turn: Option<Side>,
    /// Its fix is flown over before the turn to the next leg.
    pub overfly: bool,
    /// The altitude at its fix.
    pub altitude: Option<AltitudeLimit>,
    /// The speed at its fix.
    pub speed: Option<LegSpeed>,
    /// The angle of the descent to its fix, degrees, down negative.
    pub angle_deg: Option<f64>,
    /// How exactly it has to be flown, nautical miles.
    pub rnp_nm: Option<f64>,
    /// What its fix is for.
    pub role: FixRole,
}

impl Leg {
    const fn new(path: Path, end: End, fix: Option<Fix>) -> Self {
        Self {
            path,
            end,
            fix,
            turn: None,
            overfly: false,
            altitude: None,
            speed: None,
            angle_deg: None,
            rnp_nm: None,
            role: FixRole::Enroute,
        }
    }

    /// Nothing is flown: a plan begins at `fix`.
    #[must_use]
    pub const fn start(fix: Fix) -> Self {
        Self::new(Path::Start, End::Fix, Some(fix))
    }

    /// Straight from the fix before to `fix`.
    #[must_use]
    pub const fn track(fix: Fix) -> Self {
        Self::new(Path::Track, End::Fix, Some(fix))
    }

    /// From wherever the aircraft is to `fix`.
    #[must_use]
    pub fn direct(fix: Fix) -> Self {
        Self::new(Path::Direct, End::Fix, Some(fix))
    }

    /// To `fix` along a true course.
    #[must_use]
    pub fn course(fix: Fix, deg: f64) -> Self {
        Self::new(Path::Course { deg, by: By::To }, End::Fix, Some(fix))
    }

    /// Round and round at `fix` until the crew leaves it.
    #[must_use]
    pub fn hold(fix: Fix, inbound_deg: f64, turn: Side, length: Length) -> Self {
        let path = Path::Hold {
            inbound_deg,
            turn,
            length,
        };
        Self::new(path, End::Crew, Some(fix))
    }

    /// The same leg flown straight to its fix from where the leg before ends.
    #[must_use]
    pub fn straight(self) -> Self {
        Self {
            path: Path::Track,
            end: End::Fix,
            turn: None,
            ..self
        }
    }

    /// The same leg flown to its fix from wherever it begins.
    #[must_use]
    pub fn directly(self) -> Self {
        Self {
            path: Path::Direct,
            end: End::Fix,
            turn: None,
            ..self
        }
    }

    /// The same leg with another fix.
    #[must_use]
    pub fn at_fix(self, fix: Fix) -> Self {
        Self {
            fix: Some(fix),
            ..self
        }
    }

    /// The same leg flown to its fix along a true course, wherever it begins.
    #[must_use]
    pub fn on_course(self, deg: f64) -> Self {
        Self {
            path: Path::Course { deg, by: By::To },
            end: End::Fix,
            ..self
        }
    }

    /// How it is flown.
    #[must_use]
    pub const fn path(&self) -> &Path {
        &self.path
    }

    /// What ends it.
    #[must_use]
    pub const fn end(&self) -> &End {
        &self.end
    }

    /// The fix it ends at, begins at or goes round.
    #[must_use]
    pub const fn fix(&self) -> Option<&Fix> {
        self.fix.as_ref()
    }

    /// The fix it comes to at its end.
    #[must_use]
    pub fn ends_at(&self) -> Option<&Fix> {
        let there = match (&self.path, &self.end) {
            (Path::Hold { .. }, _) | (_, End::Fix) => true,
            _ => matches!(self.path, Path::Start),
        };
        self.fix.as_ref().filter(|_| there)
    }
}
