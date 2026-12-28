// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The controls by name, for a simulator in which one is either pressed or turned, and never both.

use core::fmt::{Display, Formatter, Result};

use crate::{Control, Direction, Key, Ring};

/// What a hand does with a part of a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Way {
    /// It presses it and lets it go.
    Press,
    /// It turns it.
    Turn,
    /// It pushes it to a side and lets it go.
    Tilt(Direction),
}

/// A control in one of the ways in which it is moved. A knob with two rings has three of them: each ring,
/// and the press.
///
/// Its text is its name, which is never used for another one: models of cockpits are made with it. A knob
/// that is turned has the name alone, such as `heading` or `com_large`, and its press has a word more:
/// `heading_push`, `com_push`. A key is `menu`, a softkey `softkey_1`, a side of the stick `stick_up`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Part {
    /// The control.
    pub control: Control,
    /// How it is moved.
    pub way: Way,
}

impl Display for Part {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match (self.control, self.way) {
            // A press of a knob with two rings is one of its small ring.
            (Control::Knob(knob, Ring::Small), Way::Press) => {
                return write!(f, "{}_push", knob.name());
            }
            (Control::Knob(knob, Ring::Large), _) => write!(f, "{}_large", knob.name())?,
            (Control::Knob(knob, Ring::Small), _) => write!(f, "{}_small", knob.name())?,
            (Control::Key(key), _) => f.write_str(key.name())?,
            (Control::Softkey(number), _) => write!(f, "softkey_{number}")?,
            (Control::Other(number), _) => write!(f, "other_{number}")?,
        }
        match self.way {
            Way::Press if turns(self.control) => f.write_str("_push"),
            Way::Turn if !turns(self.control) => f.write_str("_turn"),
            Way::Tilt(side) => write!(f, "_{}", side.name()),
            Way::Press | Way::Turn => Ok(()),
        }
    }
}

/// Whether it is built to be turned.
const fn turns(control: Control) -> bool {
    matches!(
        control,
        Control::Knob(..)
            | Control::Key(
                Key::NavVolume
                    | Key::ComVolume
                    | Key::Heading
                    | Key::Stick
                    | Key::Middle
                    | Key::SelectedAltitude
                    | Key::NoseWheel
            )
    )
}
