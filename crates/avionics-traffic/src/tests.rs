// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo

use alloc::vec::Vec;

use avionics_base::earth::LatLon;
use avionics_base::memory::Ident;

use crate::{
    AltitudeMode, Call, Ownship, Protection, Threat, Traffic, TrafficService, TrafficSetup,
    TrafficState,
};

extern crate alloc;

const HOME: LatLon = LatLon::new(40.0, -75.0);

fn ownship_at(alt_ft: f64, gs_kt: f64, track_deg: f64) -> Ownship {
    Ownship {
        at: HOME,
        pressure_altitude_ft: Some(alt_ft),
        gps_altitude_ft: Some(alt_ft),
        vs_fpm: 0.0,
        gps_vertical_fpm: Some(0.0),
        track_deg,
        ground_speed_kt: gs_kt,
        on_ground: false,
    }
}

fn other(own: &Ownship, ident: &str, bearing: f64, nm: f64, above_ft: f64) -> Traffic {
    Traffic {
        ident: Ident::new(ident).expect("short ident"),
        at: own.at.moved(bearing, nm),
        altitude_ft: own.pressure_altitude_ft.map(|alt| alt + above_ft),
        track_deg: Some(own.track_deg + 180.0),
        ground_speed_kt: 100.0,
        ..Traffic::default()
    }
}

fn threats<const N: usize>(state: &TrafficState<N>) -> Vec<(&str, Threat)> {
    state
        .tracks()
        .iter()
        .map(|t| (t.traffic.ident.as_str(), t.threat))
        .collect()
}

#[test]
fn heights_are_compared_as_pressure_altitudes() {
    let own = ownship_at(5_000.0, 90.0, 90.0);
    let target = other(&own, "N1", 0.0, 4.0, 700.0);
    let mut state: TrafficState<8> = TrafficState::new();
    let _ = state.follow(
        TrafficService::Full,
        Some(&own),
        Some(&[target]),
        TrafficSetup::default(),
        true,
    );
    let above = state.tracks()[0].above_ft.expect("above_ft");
    assert!((above - 700.0).abs() < 1e-6, "{above}");
}

#[test]
fn six_miles_and_twelve_hundred_feet_are_near() {
    let own = ownship_at(5_000.0, 90.0, 90.0);
    let received = [
        other(&own, "IN", 0.0, 5.9, 1_150.0),
        other(&own, "FAR", 0.0, 6.1, 1_150.0),
        other(&own, "HIGH", 0.0, 5.9, 1_250.0),
    ];
    let mut state: TrafficState<8> = TrafficState::new();
    let _ = state.follow(
        TrafficService::AirToAir,
        Some(&own),
        Some(&received),
        TrafficSetup::default(),
        true,
    );
    assert_eq!(
        threats(&state),
        [
            ("IN", Threat::Near),
            ("HIGH", Threat::Other),
            ("FAR", Threat::Other),
        ]
    );
}

#[test]
fn a_higher_aircraft_is_warned_earlier_and_speed_is_accounted_for() {
    for tas_kt in [70.0, 105.0, 160.0] {
        let check = |alt_ft: f64, seconds: f64, edge_nm: f64| {
            let own = ownship_at(alt_ft, tas_kt, 90.0);
            let nm = edge_nm + (tas_kt + 100.0) * seconds / 3_600.0;
            let target = other(&own, "N1", own.track_deg, nm, 0.0);
            let mut state: TrafficState<4> = TrafficState::new();
            let _ = state.follow(
                TrafficService::Full,
                Some(&own),
                Some(&[target]),
                TrafficSetup::default(),
                true,
            );
            state.tracks()[0].threat
        };
        assert_eq!(check(3_000.0, 29.0, 0.35), Threat::Alert, "{tas_kt}");
        assert_eq!(check(3_000.0, 31.0, 0.35), Threat::Near, "{tas_kt}");
        assert_eq!(check(7_000.0, 31.0, 0.35), Threat::Alert, "{tas_kt}");
        assert_eq!(check(7_000.0, 41.0, 0.55), Threat::Near, "{tas_kt}");
        assert_eq!(check(12_000.0, 41.0, 0.55), Threat::Alert, "{tas_kt}");
    }
}

#[test]
fn the_airspace_protected_goes_by_the_table_to_its_edges() {
    let rows = [
        (-1_000.0, [30.0, 850.0, 0.35]),
        (4_999.0, [30.0, 850.0, 0.35]),
        (5_000.0, [40.0, 850.0, 0.55]),
        (9_999.0, [40.0, 850.0, 0.55]),
        (10_000.0, [45.0, 850.0, 0.80]),
        (19_999.0, [45.0, 850.0, 0.80]),
        (20_000.0, [48.0, 850.0, 1.10]),
        (42_000.0, [48.0, 850.0, 1.10]),
        (42_001.0, [48.0, 1_200.0, 1.10]),
    ];
    for (altitude_ft, [seconds, height_ft, within_nm]) in rows {
        let expected = Protection {
            seconds,
            height_ft,
            within_nm,
        };
        assert_eq!(Protection::around(altitude_ft), expected, "{altitude_ft}");
    }
}

#[test]
fn one_that_climbs_into_the_way_is_an_alert_and_one_without_height_is_not() {
    let mut climbing_own = ownship_at(5_000.0, 90.0, 90.0);
    let near = |own: &Ownship, ident: &str| Traffic {
        track_deg: Some(own.track_deg),
        ground_speed_kt: own.ground_speed_kt,
        ..other(own, ident, 90.0, 0.1, -900.0)
    };
    let mut climbing = near(&climbing_own, "UP");
    climbing.vs_fpm = 1_200.0;
    let level = near(&climbing_own, "LEVEL");
    let mut silent = near(&climbing_own, "SILENT");
    silent.altitude_ft = None;

    for has_gps_alt in [true, false] {
        climbing_own.gps_altitude_ft = has_gps_alt.then_some(5_000.0);
        climbing_own.gps_vertical_fpm = has_gps_alt.then_some(0.0);
        let mut state: TrafficState<8> = TrafficState::new();
        let _ = state.follow(
            TrafficService::Full,
            Some(&climbing_own),
            Some(&[climbing, level, silent]),
            TrafficSetup::default(),
            true,
        );
        let found = threats(&state);
        assert_eq!(found[0], ("UP", Threat::Alert), "{has_gps_alt}");
        assert!(found.contains(&("LEVEL", Threat::Near)), "{has_gps_alt}");
        assert!(found.contains(&("SILENT", Threat::Near)), "{has_gps_alt}");
    }
}

#[test]
fn traffic_not_heard_of_for_twelve_seconds_is_taken_away() {
    let own = ownship_at(5_000.0, 90.0, 90.0);
    let heard = |age_s: f64| {
        let target = Traffic {
            age_s,
            ..other(&own, "N1", 0.0, 4.0, 700.0)
        };
        let mut state: TrafficState<4> = TrafficState::new();
        let _ = state.follow(
            TrafficService::Full,
            Some(&own),
            Some(&[target]),
            TrafficSetup::default(),
            true,
        );
        state.tracks().len()
    };
    assert_eq!(heard(11.9), 1);
    assert_eq!(heard(12.0), 0);
    assert_eq!(heard(f64::NAN), 0);
}

#[test]
fn each_altitude_mode_filters_non_threats_but_never_alerts_or_ground() {
    let own = ownship_at(9_500.0, 90.0, 90.0);
    let heights = [
        ("U91", 9_100.0),
        ("U89", 8_900.0),
        ("U28", 2_800.0),
        ("U26", 2_600.0),
        ("D26", -2_600.0),
        ("D28", -2_800.0),
        ("D89", -8_900.0),
        ("D91", -9_100.0),
    ];
    let received: Vec<Traffic> = heights
        .into_iter()
        .map(|(ident, above)| other(&own, ident, 0.0, 8.0, above))
        .collect();
    let all = ["U91", "U89", "U28", "U26", "D26", "D28", "D89", "D91"];
    let modes = [
        (AltitudeMode::Unrestricted, &all[..]),
        (AltitudeMode::Normal, &all[3..5]),
        (AltitudeMode::Above, &all[1..5]),
        (AltitudeMode::Below, &all[3..7]),
    ];
    for (altitude, expected) in modes {
        let mut state: TrafficState<16> = TrafficState::new();
        let _ = state.follow(
            TrafficService::Full,
            Some(&own),
            Some(&received),
            TrafficSetup {
                altitude,
                ..TrafficSetup::default()
            },
            true,
        );
        let shown: Vec<_> = threats(&state).into_iter().map(|(id, _)| id).collect();
        assert_eq!(shown, expected, "{altitude:?}");
    }
}

#[test]
fn without_its_page_alerts_are_on_and_altitude_mode_is_normal() {
    let own = ownship_at(5_000.0, 90.0, 90.0);
    let received = [
        other(&own, "N1", 90.0, 0.1, 0.0),
        other(&own, "U8", 0.0, 8.0, 8_000.0),
    ];
    let quiet = TrafficSetup {
        alerts: false,
        altitude: AltitudeMode::Above,
        ..TrafficSetup::default()
    };
    let mut state: TrafficState<8> = TrafficState::new();
    let out = state.follow(
        TrafficService::AirToAir,
        Some(&own),
        Some(&received),
        quiet,
        true,
    );
    assert_eq!(
        threats(&state),
        [("N1", Threat::Near), ("U8", Threat::Other)]
    );
    assert!(!out.new_alert);
    assert!(out.calls.is_empty());

    let out = state.follow(
        TrafficService::AirToAir,
        Some(&own),
        Some(&received),
        TrafficSetup {
            page: false,
            ..quiet
        },
        true,
    );
    assert_eq!(threats(&state), [("N1", Threat::Alert)]);
    assert!(out.new_alert);
    assert_eq!(out.calls.items(), [Call::Traffic]);
}

#[test]
fn silence_clears_when_a_further_target_alerts() {
    let own = ownship_at(5_000.0, 90.0, 90.0);
    let n1 = other(&own, "N1", 90.0, 0.1, 0.0);
    let n2 = other(&own, "N2", 90.0, 0.1, 0.0);
    let mut state: TrafficState<8> = TrafficState::new();
    let out = state.follow(
        TrafficService::AirToAir,
        Some(&own),
        Some(&[n1]),
        TrafficSetup::default(),
        true,
    );
    assert_eq!(out.calls.items(), [Call::Traffic]);
    state.silence();
    assert!(!state.is_telling_alert());

    let out = state.follow(
        TrafficService::AirToAir,
        Some(&own),
        Some(&[n1, n2]),
        TrafficSetup::default(),
        true,
    );
    assert!(out.new_alert);
    assert_eq!(out.calls.items(), [Call::Traffic]);
    assert!(!state.is_silenced());
    assert!(state.is_telling_alert());

    let _ = state.follow(
        TrafficService::AirToAir,
        Some(&own),
        Some(&[]),
        TrafficSetup::default(),
        true,
    );
    assert!(state.alert().is_none());
}

#[test]
fn service_transitions_call_traffic_and_traffic_lost() {
    let mut state: TrafficState<4> = TrafficState::new();
    let out = state.follow(
        TrafficService::Full,
        None,
        None,
        TrafficSetup::default(),
        true,
    );
    assert_eq!(out.calls.items(), [Call::Traffic]);
    assert!(!state.lacks_full_service());

    let out = state.follow(
        TrafficService::AirToAir,
        None,
        None,
        TrafficSetup::default(),
        true,
    );
    assert_eq!(out.calls.items(), [Call::TrafficLost]);
    assert!(state.lacks_full_service());

    let out = state.follow(
        TrafficService::None,
        None,
        None,
        TrafficSetup::default(),
        false,
    );
    assert!(out.calls.is_empty());
}

#[test]
fn relative_motion_clock_and_capacity_limit_work() {
    let own = ownship_at(5_000.0, 90.0, 90.0);
    let ahead = Traffic {
        track_deg: Some(own.track_deg),
        ground_speed_kt: own.ground_speed_kt - 30.0,
        ..other(&own, "SLOW", own.track_deg, 2.0, 0.0)
    };
    let mut state: TrafficState<1> = TrafficState::new();
    let far = other(&own, "FAR", 0.0, 5.0, 0.0);
    let out = state.follow(
        TrafficService::Full,
        Some(&own),
        Some(&[far, ahead]),
        TrafficSetup::default(),
        true,
    );
    assert_eq!(out.dropped, 1);
    let track = &state.tracks()[0];
    assert_eq!(track.traffic.ident.as_str(), "SLOW");
    assert_eq!(track.clock(own.track_deg), 12);
    assert!((track.closing_kt().expect("closing") - 30.0).abs() < 0.5);
    let [north, east] = track.place_in_nm(120.0).expect("place_in_nm");
    assert!(
        north.abs() < 0.05 && (east - 1.0).abs() < 0.05,
        "{north} {east}"
    );
}

#[test]
fn ground_traffic_and_ownship_on_ground_behave_as_required() {
    let mut own = ownship_at(1_000.0, 90.0, 90.0);
    let mut vehicle = other(&own, "TRUCK", 90.0, 0.2, 5_000.0);
    vehicle.vehicle = true;
    let mut parked = other(&own, "PARK", 0.0, 0.5, 5_000.0);
    parked.on_ground = true;
    let head_on = other(&own, "HOT", 90.0, 0.1, 0.0);

    // Airborne: ground/vehicle stay Ground even outside altitude filter; head-on is Alert.
    let mut state: TrafficState<8> = TrafficState::new();
    let _ = state.follow(
        TrafficService::Full,
        Some(&own),
        Some(&[vehicle, parked, head_on]),
        TrafficSetup::default(),
        true,
    );
    assert_eq!(
        threats(&state),
        [
            ("HOT", Threat::Alert),
            ("TRUCK", Threat::Ground),
            ("PARK", Threat::Ground),
        ]
    );

    // On the ground: airborne threat is capped to Near.
    own.on_ground = true;
    let out = state.follow(
        TrafficService::Full,
        Some(&own),
        Some(&[head_on]),
        TrafficSetup::default(),
        true,
    );
    assert_eq!(threats(&state), [("HOT", Threat::Near)]);
    assert!(!out.new_alert);
}

#[test]
fn clock_wraps_all_twelve_hours() {
    let own = ownship_at(5_000.0, 90.0, 350.0);
    let at_bearing = |bearing_deg: f64| {
        let target = other(&own, "T", bearing_deg, 2.0, 0.0);
        crate::judge_one(&own, &target).expect("fresh")
    };
    assert_eq!(at_bearing(350.0).clock(350.0), 12);
    assert_eq!(at_bearing(20.0).clock(350.0), 1);
    assert_eq!(at_bearing(80.0).clock(350.0), 3);
    assert_eq!(at_bearing(170.0).clock(350.0), 6);
    assert_eq!(at_bearing(260.0).clock(350.0), 9);
    assert_eq!(at_bearing(320.0).clock(350.0), 11);
}
