// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use super::AltimeterSetting::{self, Standard};
use super::PressureUnit::{self, Hectopascals, Inches};

const fn inches(hundredths: u16) -> AltimeterSetting {
    AltimeterSetting::InchesOfMercury { hundredths }
}

const fn hectopascals(whole: u16) -> AltimeterSetting {
    AltimeterSetting::Hectopascals { whole }
}

#[test]
fn a_knob_turns_it_in_its_unit_and_stops_at_both_ends() {
    for (from, clicks, unit, to) in [
        (inches(2_992), 1, Inches, inches(2_993)),
        (inches(2_992), -12, Inches, inches(2_980)),
        (inches(3_199), 5, Inches, inches(3_200)),
        (inches(2_601), -5, Inches, inches(2_600)),
        (hectopascals(1_013), 2, Hectopascals, hectopascals(1_015)),
        (hectopascals(1_080), 9, Hectopascals, hectopascals(1_084)),
        (hectopascals(881), -9, Hectopascals, hectopascals(880)),
        // Its unit has been changed since.
        (inches(2_992), 1, Hectopascals, hectopascals(1_014)),
        (hectopascals(1_013), -1, Inches, inches(2_990)),
    ] {
        assert_eq!(from.turned(clicks, unit), to, "{from:?} by {clicks}");
    }
}

#[test]
fn from_the_standard_atmosphere_it_goes_on_from_there() {
    assert_eq!(Standard.turned(1, Inches), inches(2_993));
    assert_eq!(Standard.turned(-1, Hectopascals), hectopascals(1_012));
}

#[test]
fn another_unit_has_it_as_near_as_it_can() {
    let settings = [inches(2_992), hectopascals(1_013), Standard];
    let all_in = |unit: PressureUnit| settings.map(|setting| setting.in_unit(unit));
    assert_eq!(all_in(Inches), [inches(2_992), inches(2_991), Standard]);
    let in_hectopascals = [hectopascals(1_013), hectopascals(1_013), Standard];
    assert_eq!(all_in(Hectopascals), in_hectopascals);
    // Both are rounded and not cut off: 1010 hPa are 29.825 inches, and 30 inches 1015.9 hPa.
    assert_eq!(hectopascals(1_010).in_unit(Inches), inches(2_983));
    assert_eq!(inches(3_000).in_unit(Hectopascals), hectopascals(1_016));
    // There and back it is the same in whole hectopascals.
    for whole in 880..=1_084 {
        let there = hectopascals(whole).in_unit(Inches);
        assert_eq!(there.in_unit(Hectopascals), hectopascals(whole));
    }
}

#[test]
fn converting_units_stays_within_the_knob_range() {
    assert_eq!(
        inches(2_600).in_unit(Hectopascals).in_unit(Inches),
        inches(2_600)
    );
    assert_eq!(
        inches(3_200).in_unit(Hectopascals).in_unit(Inches),
        inches(3_200)
    );
    for whole in 880..=1_084 {
        let AltimeterSetting::InchesOfMercury { hundredths } = hectopascals(whole).in_unit(Inches)
        else {
            panic!("expected inches for {whole} hPa");
        };
        assert!(
            (2_600..=3_200).contains(&hundredths),
            "{whole} hPa -> {hundredths}"
        );
    }
}
