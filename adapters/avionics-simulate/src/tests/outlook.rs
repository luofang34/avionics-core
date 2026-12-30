// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_base::earth::LatLon;
use avionics_base::outlook::{Asked, Outlook};
use avionics_base::readings::{Reception, Satellite};

use sim_gnss::Solution;

use super::*;
use crate::outlook::foreseen;

/// 14 February 2027, three o'clock in the afternoon.
const THREE_O_CLOCK: f64 = 1_802_617_200.0;

fn ask(lat_deg: f64, lon_deg: f64, unix_s: f64) -> Outlook {
    let at = LatLon { lat_deg, lon_deg };
    outlook(Asked { at, unix_s }).expect("an answer")
}

/// The numbers of the satellites that are used, with the azimuth of each.
fn used(of: &Outlook) -> Vec<(u8, f64)> {
    let is_used = |one: &&Satellite| one.reception.known() == Some(Reception::Used);
    let all = of.satellites.items().iter().filter(is_used);
    all.map(|one| (one.satellite, one.azimuth.valid().expect("a direction").0))
        .collect()
}

#[test]
fn the_answer_carries_the_question_and_what_the_satellites_give() {
    let of = ask(39.13, -75.47, THREE_O_CLOCK);
    assert_eq!(of.asked.unix_s, THREE_O_CLOCK);
    assert_eq!((of.asked.at.lat_deg, of.asked.at.lon_deg), (39.13, -75.47));
    assert!(used(&of).len() >= 5, "{of:?}");
    for one in of.satellites.items() {
        assert!(one.elevation.valid().expect("a height").0 > 0.0);
    }
    let place = of.place.expect("a place");
    let vouched = place.protection.expect("it is vouched for");
    // It errs by less than what is vouched for, and the height by more than the place over the
    // ground.
    let [ft, up_ft] = [place.accuracy, vouched].map(|off| {
        let up = off.height.expect("a height").0;
        assert!(0.0 < off.across.0 && off.across.0 < up, "{off:?}");
        (off.across.0, up)
    });
    assert!(ft.0 < up_ft.0 && ft.1 < up_ft.1, "{place:?}");
    // No more than a few yards with corrections.
    assert!(ft.0 < 30.0, "{place:?}");
}

#[test]
fn only_where_a_service_helps_there_are_corrections() {
    for (lat_deg, lon_deg, is_corrected) in [(39.13, -75.47, true), (-45.0, 170.0, false)] {
        let place = ask(lat_deg, lon_deg, THREE_O_CLOCK).place.expect("a place");
        assert_eq!(place.is_corrected, is_corrected, "{lat_deg} {lon_deg}");
    }
}

#[test]
fn another_time_and_another_place_have_other_satellites() {
    let here = used(&ask(39.13, -75.47, THREE_O_CLOCK));
    assert_eq!(here, used(&ask(39.13, -75.47, THREE_O_CLOCK)));
    let later = used(&ask(39.13, -75.47, THREE_O_CLOCK + 3.0 * 3_600.0));
    let elsewhere = used(&ask(-45.0, 170.0, THREE_O_CLOCK));
    assert!(here != later && here != elsewhere);
}

/// The same lengths as a receiver tells of in flight, in feet, and no height when there is one
/// satellite too few.
#[test]
fn what_is_foreseen_is_told_in_feet() {
    let bounds = |across| Bounds {
        horizontal_m: across,
        vertical_m: 2.0 * across,
    };
    let solution = |height_held| Solution {
        accuracy: bounds(3.048),
        protection: Some(bounds(30.48)),
        corrected: true,
        height_held,
        strain: 1.0,
    };
    for (height_held, heights) in [(false, [Some(20.0), Some(200.0)]), (true, [None; 2])] {
        let place = foreseen(&solution(height_held));
        let both = [place.accuracy, place.protection.expect("it vouches")];
        for ((off, across), height) in both.into_iter().zip([10.0, 100.0]).zip(heights) {
            close(Some(off.across.0), across, 1e-9);
            match height {
                Some(height) => close(off.height.map(|height| height.0), height, 1e-9),
                None => assert_eq!(off.height, None),
            }
        }
    }
    let without = Solution {
        protection: None,
        ..solution(false)
    };
    assert_eq!(foreseen(&without).protection, None);
}

/// The first and the last time that can be asked about have an answer, and so have the poles.
#[test]
fn what_is_no_place_or_no_time_has_no_answer() {
    const LAST_S: f64 = 253_402_300_799.0;
    let ask = |lat_deg, lon_deg, unix_s| {
        let at = LatLon { lat_deg, lon_deg };
        outlook(Asked { at, unix_s })
    };
    for unix_s in [f64::NAN, f64::INFINITY, -1.0, LAST_S + 1.0, 1e18] {
        let refused = ask(39.13, -75.47, unix_s);
        assert!(matches!(refused, Err(NoOutlook::Time(_))), "{refused:?}");
    }
    for (lat_deg, lon_deg) in [(90.1, 0.0), (0.0, f64::NAN), (f64::INFINITY, 0.0)] {
        let refused = ask(lat_deg, lon_deg, THREE_O_CLOCK);
        assert!(matches!(refused, Err(NoOutlook::Place(_))), "{refused:?}");
    }
    for (lat_deg, unix_s) in [(39.13, 0.0), (39.13, LAST_S), (90.0, THREE_O_CLOCK)] {
        assert!(ask(lat_deg, 0.0, unix_s).is_ok(), "{lat_deg} {unix_s}");
    }
}
