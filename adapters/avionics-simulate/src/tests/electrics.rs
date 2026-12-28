// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_base::readings::{Amperes, Volts};
use sim_avionics_bay::Signal;

use crate::{ElectricSignals, Electrics};

fn told() -> [Signal; 4] {
    [
        Signal::state("switch.battery", &["off", "on"]),
        Signal::quantity("elec.bus.main.voltage", "V"),
        Signal::quantity("elec.battery.current", "A"),
        Signal::quantity("elec.bus.avionics.voltage", "V"),
    ]
}

#[test]
fn each_is_read_where_the_aircraft_tells_it() {
    let signals = ElectricSignals::new(&told());
    assert!(signals.untold().is_empty());
    let electrics = signals.read(&[Some(1.0), Some(28.4), Some(-1.5), Some(0.0)]);
    assert_eq!(
        electrics,
        Electrics {
            avionics_bus: Some(Volts(0.0)),
            main_bus: Some(Volts(28.4)),
            into_battery: Some(Amperes(-1.5)),
        }
    );
}

#[test]
fn a_bus_without_a_value_is_dead_and_a_current_is_not_known() {
    let electrics = ElectricSignals::new(&told()).read(&[None; 4]);
    assert_eq!(electrics.avionics_bus, Some(Volts(0.0)));
    assert_eq!(electrics.main_bus, Some(Volts(0.0)));
    assert_eq!(electrics.into_battery, None);
}

#[test]
fn an_aircraft_that_tells_of_none_has_no_dead_bus() {
    let other_unit = Signal::quantity("elec.bus.avionics.voltage", "mV");
    let signals = ElectricSignals::new(&[other_unit]);
    assert_eq!(signals.read(&[Some(28_000.0)]), Electrics::default());
    assert_eq!(signals.untold().len(), 3);
}
