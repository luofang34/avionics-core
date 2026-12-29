// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The lamps of a deck in the cockpit of the simulator.

use cockpit_link::{Control, Key, Part, Way};
use sim_avionics_bay::PanelLamp;

/// A lamp of a deck and what the cockpit calls it. `L` is the deck's own name for it. A deck has a
/// constant table of them for each of its units.
///
/// ```
/// use avionics_simulate::FittedLamp;
/// use cockpit_link::Key;
/// use sim_avionics_bay::{LampLight, PanelLamp};
///
/// #[derive(Clone, Copy, PartialEq)]
/// enum Lamp {
///     Speaker,
///     OuterMarker,
/// }
///
/// const LAMPS: [FittedLamp<Lamp>; 2] = [
///     FittedLamp::beside(Lamp::Speaker, Key::Speaker, "Speaker lamp"),
///     FittedLamp::called(Lamp::OuterMarker, "marker_outer", "Outer marker lamp"),
/// ];
///
/// // What `AvionicsMaker::lamps` gives:
/// let named = LAMPS.map(|it| it.on("audio_panel"));
/// assert_eq!(named.each_ref().map(PanelLamp::id), ["audio_panel.speaker", "audio_panel.marker_outer"]);
///
/// // What `InstalledAvionics::lamps` gives after each step, in the same order:
/// let share = |lamp| if lamp == Lamp::OuterMarker { 1.0 } else { 0.0 };
/// let lights = LAMPS.map(|it| LampLight::white(share(it.lamp())));
/// assert_eq!(lights, [LampLight::default(), LampLight::white(1.0)]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FittedLamp<L> {
    lamp: L,
    name: Name,
    label: &'static str,
}

/// What the cockpit calls a lamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Name {
    /// The same as the key it is beside.
    Key(Key),
    /// It is beside no key.
    Own(&'static str),
}

impl<L: Copy> FittedLamp<L> {
    /// The `lamp` beside `key`, called as the press of that is, so that the model of an aircraft
    /// has one name for both. A person calls the lamp `label`.
    #[must_use]
    pub const fn beside(lamp: L, key: Key, label: &'static str) -> Self {
        Self {
            lamp,
            name: Name::Key(key),
            label,
        }
    }

    /// The `lamp` that is beside no key and that the cockpit calls `name`, such as the lens of a
    /// marker beacon.
    #[must_use]
    pub const fn called(lamp: L, name: &'static str, label: &'static str) -> Self {
        Self {
            lamp,
            name: Name::Own(name),
            label,
        }
    }

    /// The deck's own name for it.
    #[must_use]
    pub const fn lamp(&self) -> L {
        self.lamp
    }

    /// The key it is beside, if it is beside one.
    #[must_use]
    pub const fn key(&self) -> Option<Key> {
        match self.name {
            Name::Key(key) => Some(key),
            Name::Own(_) => None,
        }
    }

    /// What the deck names to the simulator before it is switched on: this lamp on the unit that
    /// the aircraft calls `unit`.
    #[must_use]
    pub fn on(&self, unit: &str) -> PanelLamp {
        match self.name {
            Name::Key(key) => {
                let press = Part {
                    control: Control::Key(key),
                    way: Way::Press,
                };
                PanelLamp::new(unit, &press.to_string(), self.label)
            }
            Name::Own(name) => PanelLamp::new(unit, name, self.label),
        }
    }
}
