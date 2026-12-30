// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_base::readings::{Amperes, Volts};
use sim_avionics_bay::Signal;

use crate::{ElectricSignals, Electrics};

fn told() -> [Signal; 6] {
    [
        Signal::quantity("elec.lighting.panel.voltage", "V"),
        Signal::state("switch.battery", &["off", "on"]),
        Signal::quantity("elec.bus.main.voltage", "V"),
        Signal::quantity("elec.battery.current", "A"),
        Signal::quantity("elec.bus.avionics.voltage", "V"),
        Signal::quantity("elec.lighting.radio.voltage", "V"),
    ]
}

#[test]
fn each_is_read_where_the_aircraft_tells_it() {
    let signals = ElectricSignals::new(&told());
    assert!(signals.untold().is_empty());
    let values = [14.2, 1.0, 28.4, -1.5, 0.0, 7.1];
    let electrics = signals.read(&values.map(Some));
    assert_eq!(
        electrics,
        Electrics {
            avionics_bus: Some(Volts(0.0)),
            main_bus: Some(Volts(28.4)),
            into_battery: Some(Amperes(-1.5)),
            radio_lights: Some(Volts(7.1)),
            panel_lights: Some(Volts(14.2)),
        }
    );
}

#[test]
fn a_bus_or_a_line_without_a_value_is_dead_and_a_current_is_not_known() {
    let electrics = ElectricSignals::new(&told()).read(&[None; 6]);
    assert_eq!(electrics.avionics_bus, Some(Volts(0.0)));
    assert_eq!(electrics.main_bus, Some(Volts(0.0)));
    assert_eq!(electrics.into_battery, None);
    assert_eq!(electrics.radio_lights, Some(Volts(0.0)));
    assert_eq!(electrics.panel_lights, Some(Volts(0.0)));
}

#[test]
fn an_aircraft_that_tells_of_none_has_no_dead_bus() {
    let other_unit = Signal::quantity("elec.bus.avionics.voltage", "mV");
    let signals = ElectricSignals::new(&[other_unit]);
    assert_eq!(signals.read(&[Some(28_000.0)]), Electrics::default());
    assert_eq!(signals.untold().len(), 5);
}

/// One of the two lines alone, as where a single dimmer serves the whole panel.
#[test]
fn a_line_that_an_aircraft_lacks_is_none_and_not_dark() {
    let one = Signal::quantity("elec.lighting.panel.voltage", "V");
    let electrics = ElectricSignals::new(&[one]).read(&[Some(28.0)]);
    let told = Electrics {
        panel_lights: Some(Volts(28.0)),
        ..Electrics::default()
    };
    assert_eq!(electrics, told);
}
