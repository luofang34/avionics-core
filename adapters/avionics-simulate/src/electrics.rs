// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What an aircraft of the simulator tells of its electrical system.
//!
//! The simulator knows no buses of its own: an aircraft tells of them by signals. Under these names a
//! deck finds them in every aircraft that has them.

use avionics_base::readings::{Amperes, Volts};
use sim_avionics_bay::{Signal, Untold, Wanted};

/// What each is called, and its unit.
const SIGNALS: [(&str, &str); 5] = [
    ("elec.bus.avionics.voltage", "V"),
    ("elec.bus.main.voltage", "V"),
    ("elec.battery.current", "A"),
    ("elec.lighting.radio.voltage", "V"),
    ("elec.lighting.panel.voltage", "V"),
];

/// The electrical system of the aircraft at one step. None of each that the aircraft does not tell of.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Electrics {
    /// The bus behind the avionics switch. None is no reason to do without power: an aircraft that is
    /// silent about it is one whose electrical system nobody made.
    pub avionics_bus: Option<Volts>,
    /// The bus that the battery and the generator feed.
    pub main_bus: Option<Volts>,
    /// The current into the battery, negative while it is drained.
    pub into_battery: Option<Amperes>,
    /// What comes out behind the dimmer of the lights in the radios. None in an aircraft without one,
    /// which is not a dimmer turned down. A unit that follows a dimmer gets the share of its light from
    /// [`by_dimmer`](avionics_systems::light::by_dimmer). Which of the two it follows, if any, is told by
    /// the wiring of the aircraft and not here.
    pub radio_lights: Option<Volts>,
    /// The same behind the dimmer of the lights in the instruments and the panel.
    pub panel_lights: Option<Volts>,
}

/// Where these signals stand among those the aircraft tells. A deck makes it once, when it is switched
/// on.
#[derive(Debug, Clone, PartialEq)]
pub struct ElectricSignals {
    wanted: Wanted,
    is_told: [bool; SIGNALS.len()],
}

impl ElectricSignals {
    /// Those of an aircraft that `told` of these signals.
    #[must_use]
    pub fn new(told: &[Signal]) -> Self {
        let signals = SIGNALS.map(|(name, unit)| Signal::quantity(name, unit));
        Self {
            is_told: signals.each_ref().map(|signal| told.contains(signal)),
            wanted: Wanted::among(told, signals.to_vec()),
        }
    }

    /// What they tell when the signals have `values`. A bus or a line to the lights that is told of and has
    /// no value is dead: it has 0 volts.
    #[must_use]
    pub fn read(&self, values: &[Option<f64>]) -> Electrics {
        let read = |nth| self.wanted.read(values, nth);
        let [avionics, main, _, radio, panel] = self.is_told;
        let volts = |is_told: bool, nth| is_told.then(|| Volts(read(nth).unwrap_or(0.0)));
        Electrics {
            avionics_bus: volts(avionics, 0),
            main_bus: volts(main, 1),
            into_battery: read(2).map(Amperes),
            radio_lights: volts(radio, 3),
            panel_lights: volts(panel, 4),
        }
    }

    /// Those that the aircraft does not tell, for the log of the deck.
    #[must_use]
    pub fn untold(&self) -> &[Untold] {
        self.wanted.untold()
    }
}
