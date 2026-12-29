// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The facts a crew would see around the aircraft.

/// Something that holds around the aircraft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Fact {
    /// The sensors and the servos work.
    Attitude,
    Heading,
    Track,
    Air,
    Position,
    Servos,
    /// There is no navigation database.
    NoNavdata,
    /// The aircraft is on the ground.
    Ground,
    /// The disconnect button is held, or the trim switch is.
    Held,
    Trims,
    /// The satellite navigator is the source, and it guides along a plan.
    GpsSource,
    Guided,
    /// The source has changed itself to the localizer; the final fix still lies ahead.
    SwitchedItself,
    Switched,
    /// The source will still do so.
    LocalizerAhead,
    /// The source is a receiver tuned to a range; it has a signal.
    Range,
    RangeHeard,
    /// The source is a receiver that hears a localizer, met on its back course.
    Localizer,
    Back,
    /// The course of the source is less than a dot away.
    Near,
    /// An approach with a glidepath lies ahead.
    GlidepathAhead,
    /// The glide slope or the glidepath of the source is received, and it is met, with the
    /// course in scale.
    Slope,
    Path,
    PathMet,
    /// The crew holds a course to a waypoint.
    CourseHeld,
    /// The final approach fix is behind and the missed approach point ahead.
    PastFinal,
}

/// Something that holds for the descent of the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Down {
    /// One lies ahead.
    Ahead,
    /// Its deviation is there, in scale, and next to nothing.
    Shown,
    InScale,
    Met,
    /// It belongs to the display's own plan, so it needs no lateral mode of its own.
    Free,
    /// The selected altitude is far enough below for it.
    HasRoom,
    /// Its altitude comes before the selected one.
    EndsFirst,
}

/// Something that the installation has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Fitted {
    /// A key to level, a track mode, a takeoff mode.
    LevelKey,
    TrackMode,
    TakeoffMode,
    /// It flies the go-around itself.
    FliesGoAround,
    /// A mode of its own for an approach along a radial.
    RadialApproach,
    /// A key for the back course, so that no other key means that.
    BackCourseKey,
}

/// The facts of a world, each as a bit of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Facts {
    around: u32,
    descent: u32,
    fitted: u32,
}

impl Facts {
    /// Those of an aircraft in which `fitted` is, and nothing else holds yet.
    pub(super) fn of(fitted: &[Fitted]) -> Self {
        Self {
            fitted: fitted.iter().fold(0, |all, one| all | 1 << *one as u8),
            ..Self::default()
        }
    }

    pub(super) const fn has(self, fact: Fact) -> bool {
        self.around & (1 << fact as u8) != 0
    }

    pub(super) const fn descent_is(self, down: Down) -> bool {
        self.descent & (1 << down as u8) != 0
    }

    pub(super) const fn is_fitted(self, one: Fitted) -> bool {
        self.fitted & (1 << one as u8) != 0
    }

    pub(super) fn with(mut self, facts: &[Fact]) -> Self {
        for fact in facts {
            self.around |= 1 << *fact as u8;
        }
        self
    }

    pub(super) fn without(mut self, facts: &[Fact]) -> Self {
        for fact in facts {
            self.around &= !(1 << *fact as u8);
        }
        self
    }

    pub(super) fn with_descent(mut self, down: &[Down]) -> Self {
        for one in down {
            self.descent |= 1 << *one as u8;
        }
        self
    }

    pub(super) fn without_descent(mut self, down: &[Down]) -> Self {
        for one in down {
            self.descent &= !(1 << *one as u8);
        }
        self
    }
}
