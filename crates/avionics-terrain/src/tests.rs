// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo

mod mock;

use std::vec;

use avionics_base::earth::{FEET_PER_NM, LatLon};
use avionics_base::navdata::Obstacle;
use libm::tan;

use crate::{
    AlertLevel, Call, CautionElevation, HazardAlert, HazardKind, LookAhead, LookOutcome, Ownship,
    Sensitivity, TerrainSetup, TerrainState, look,
};
use mock::{FIELD, FIELD_FT, TestDb};

fn cruise_at(miles_west: f64, alt_ft: f64, gs_kt: f64) -> Ownship {
    Ownship {
        at: FIELD.moved(270.0, miles_west),
        altitude_ft: Some(alt_ft),
        above_ground_ft: Some(alt_ft - FIELD_FT),
        track_deg: 90.0,
        ground_speed_kt: gs_kt,
        vertical_fpm: Some(0.0),
        air_vs_fpm: 0.0,
        on_ground: false,
        terrain_failed: false,
    }
}

fn tower_ahead(miles: f64, below_ft: f64) -> (Ownship, TestDb) {
    let own = cruise_at(30.0, 2_000.0, 105.0);
    let db = TestDb {
        obstacles: vec![Obstacle {
            at: own.at.moved(90.0, miles),
            top_msl_ft: 2_000.0 - below_ft,
            height_ft: 1_200.0,
            lighted: true,
        }],
        ..TestDb::default()
    };
    (own, db)
}

fn high_ground_ahead(miles: f64, below_ft: f64) -> (Ownship, TestDb) {
    fn ridge(at: LatLon) -> Option<f64> {
        let edge = FIELD.moved(270.0, 28.8);
        Some(if at.lon_deg > edge.lon_deg {
            2_000.0
        } else {
            FIELD_FT
        })
    }
    let own = cruise_at(28.8 + miles, 2_000.0 + below_ft, 105.0);
    let db = TestDb {
        relief: ridge,
        ..TestDb::default()
    };
    (own, db)
}

#[test]
fn caution_elevation_controls_vertical_threshold() {
    let cases = [
        (CautionElevation::Below1000, [true, true, true, true, false]),
        (
            CautionElevation::Below750,
            [true, true, false, false, false],
        ),
        (
            CautionElevation::Below500,
            [true, false, false, false, false],
        ),
    ];
    for (caution, expected) in cases {
        for (below_ft, given) in [480.0, 730.0, 770.0, 980.0, 1_020.0]
            .into_iter()
            .zip(expected)
        {
            let setup = TerrainSetup {
                caution,
                ..TerrainSetup::default()
            };
            for (kind, (own, db)) in [
                (HazardKind::Obstacle, tower_ahead(1.2, below_ft)),
                (HazardKind::Terrain, high_ground_ahead(1.2, below_ft)),
            ] {
                let found = look(&own, &[], &setup, &db)
                    .alert
                    .map(|a| (a.kind, a.level));
                assert_eq!(
                    found,
                    given.then_some((kind, AlertLevel::Caution)),
                    "{below_ft} ft under with {caution:?}"
                );
            }
        }
    }
}

#[test]
fn climb_only_counts_within_warning_window() {
    let (caution, warning) = (Some(AlertLevel::Caution), Some(AlertLevel::Warning));
    let cases = [
        ((1.2, 700.0), [caution, caution, None]),
        ((1.6, 600.0), [caution; 3]),
        ((0.6, -100.0), [warning, warning, caution]),
    ];
    for ((miles, below_ft), expected) in cases {
        let levels = [0.0, 500.0, 700.0].map(|fpm| {
            let (mut own, db) = tower_ahead(miles, below_ft);
            own.vertical_fpm = Some(fpm);
            look(&own, &[], &TerrainSetup::default(), &db)
                .alert
                .map(|a| a.level)
        });
        assert_eq!(levels, expected, "{miles} nm, {below_ft} under");
    }
}

#[test]
fn look_ahead_and_sensitivity_filter_alerts() {
    for (look_ahead, miles) in [
        (LookAhead::Seconds60, 1.6),
        (LookAhead::Seconds90, 2.5),
        (LookAhead::Seconds120, 3.3),
    ] {
        let setup = TerrainSetup {
            look_ahead,
            ..TerrainSetup::default()
        };
        let (own, db) = tower_ahead(miles, 0.0);
        assert!(
            look(&own, &[], &setup, &db).alert.is_some(),
            "{look_ahead:?}"
        );
        let (own, db) = tower_ahead(miles + 0.5, 0.0);
        assert!(
            look(&own, &[], &setup, &db).alert.is_none(),
            "{look_ahead:?}"
        );
    }
    let cases = [
        (Sensitivity::High, [true, true, true]),
        (Sensitivity::Medium, [false, true, true]),
        (Sensitivity::Low, [false, false, true]),
        (Sensitivity::Off, [false, false, false]),
    ];
    for (obstacles, expected) in cases {
        let setup = TerrainSetup {
            obstacles,
            ..TerrainSetup::default()
        };
        for ((miles, below), given) in [(1.2, 600.0), (1.5, 0.0), (0.6, 0.0)]
            .into_iter()
            .zip(expected)
        {
            let (own, db) = tower_ahead(miles, below);
            assert_eq!(
                look(&own, &[], &setup, &db).alert.is_some(),
                given,
                "{miles} nm {obstacles:?}"
            );
        }
    }
}

#[test]
fn inhibited_failed_and_ground_states_suppress_alerts() {
    let (mut own, db) = tower_ahead(0.8, 0.0);
    let inhibited = TerrainSetup {
        alerts: false,
        ..TerrainSetup::default()
    };
    assert_eq!(look(&own, &[], &inhibited, &db).alert, None);
    own.terrain_failed = true;
    assert_eq!(look(&own, &[], &TerrainSetup::default(), &db).alert, None);
    own.terrain_failed = false;
    own.on_ground = true;
    assert_eq!(look(&own, &[], &TerrainSetup::default(), &db).alert, None);
}

#[test]
fn uncharted_terrain_flags_outcome_while_warning_beside() {
    fn holed_ridge(at: LatLon) -> Option<f64> {
        let hole = FIELD.moved(270.0, 29.5);
        if at.distance_nm(hole) < 0.15 {
            return None;
        }
        let edge = FIELD.moved(270.0, 28.8);
        Some(if at.lon_deg > edge.lon_deg {
            2_950.0
        } else {
            FIELD_FT
        })
    }
    let own = cruise_at(30.0, 2_000.0, 105.0);
    let db = TestDb {
        relief: holed_ridge,
        ..TestDb::default()
    };
    let out = look(&own, &[], &TerrainSetup::default(), &db);
    assert!(out.uncharted);
    assert_eq!(out.alert.expect("ridge alert").kind, HazardKind::Terrain);
}

#[test]
fn sink_rate_curve_pressing_and_priority_order() {
    let check_sink = |fpm: f64, agl_ft: f64| {
        let mut own = cruise_at(25.0, FIELD_FT + agl_ft, 105.0);
        own.above_ground_ft = Some(agl_ft);
        own.air_vs_fpm = -fpm;
        own.vertical_fpm = Some(-fpm);
        let setup = TerrainSetup {
            ground: Sensitivity::Off,
            obstacles: Sensitivity::Off,
            ..TerrainSetup::default()
        };
        look(&own, &[], &setup, &TestDb::default())
            .alert
            .map(|a| (a.level, a.pressing))
    };
    for [fpm, caution_ft, warning_ft] in [
        [1_700.0, 655.0, 475.0],
        [2_400.0, 1_525.0, 1_130.0],
        [4_950.0, 3_075.0, 2_420.0],
        [8_000.0, 4_150.0, 3_295.0],
    ] {
        assert_eq!(check_sink(fpm, caution_ft + 50.0), None, "{fpm}");
        assert_eq!(
            check_sink(fpm, caution_ft - 50.0).map(|x| x.0),
            Some(AlertLevel::Caution),
            "{fpm}"
        );
        assert_eq!(
            check_sink(fpm, warning_ft - 50.0).map(|x| x.0),
            Some(AlertLevel::Warning),
            "{fpm}"
        );
    }
    assert_eq!(check_sink(1_150.0, 20.0), None);
    assert_eq!(
        check_sink(1_500.0, -10.0),
        Some((AlertLevel::Warning, true))
    );

    let told = [1_450.0, 1_200.0, 1_000.0, 350.0].map(|agl| check_sink(2_400.0, agl));
    assert_eq!(
        told,
        [
            Some((AlertLevel::Caution, false)),
            Some((AlertLevel::Caution, true)),
            Some((AlertLevel::Warning, false)),
            Some((AlertLevel::Warning, true)),
        ]
    );

    // Sink warning outranks terrain warning; terrain caution outranks sink caution.
    let [on, off] = [Sensitivity::High, Sensitivity::Off];
    for (agl_ft, expected_kind) in [
        (600.0, HazardKind::DescentRate),
        (1_630.0, HazardKind::Terrain),
    ] {
        let mut own = cruise_at(25.0, FIELD_FT + agl_ft, 105.0);
        own.above_ground_ft = Some(agl_ft);
        own.air_vs_fpm = -3_000.0;
        own.vertical_fpm = Some(-3_000.0);
        let setup = TerrainSetup {
            ground: on,
            descent_rate: on,
            obstacles: off,
            ..TerrainSetup::default()
        };
        let found = look(&own, &[], &setup, &TestDb::default())
            .alert
            .expect("alert");
        assert_eq!(found.kind, expected_kind, "{agl_ft}");
    }
}

#[test]
fn silence_repeat_and_runway_hysteresis_state_machine() {
    let setup = TerrainSetup::default();
    let caution = HazardAlert {
        kind: HazardKind::Obstacle,
        level: AlertLevel::Caution,
        pressing: true,
        at: None,
    };
    let warning = HazardAlert {
        kind: HazardKind::Obstacle,
        level: AlertLevel::Warning,
        pressing: false,
        at: None,
    };
    let mut state = TerrainState::new();
    let out = state.evaluate(
        &LookOutcome {
            to_runway: false,
            alert: Some(caution),
            uncharted: false,
        },
        &setup,
        1.0,
    );
    assert_eq!(out.call, Some(Call::CautionObstacleAhead));
    assert_eq!(out.pull_up, None);

    state.silence();
    assert!(state.is_silenced());
    let out = state.evaluate(
        &LookOutcome {
            to_runway: false,
            alert: Some(caution),
            uncharted: false,
        },
        &setup,
        7.5,
    );
    assert_eq!(out.call, None);

    // Escalation clears silence and emits warning.
    let out = state.evaluate(
        &LookOutcome {
            to_runway: false,
            alert: Some(warning),
            uncharted: false,
        },
        &setup,
        1.0,
    );
    assert!(!state.is_silenced());
    assert_eq!(out.call, Some(Call::ObstaclePullUp));
    assert_eq!(out.pull_up, Some(Call::ObstaclePullUp));

    // Entering a runway glide path keeps the prior alert for KEPT_S (15 s).
    let out = state.evaluate(
        &LookOutcome {
            to_runway: true,
            alert: None,
            uncharted: false,
        },
        &setup,
        10.0,
    );
    assert_eq!(out.alert, Some(warning));
    let out = state.evaluate(
        &LookOutcome {
            to_runway: true,
            alert: None,
            uncharted: false,
        },
        &setup,
        6.0,
    );
    assert_eq!(out.alert, None);
}

#[test]
fn normal_approach_with_ridge_behind_is_silent_and_stored_airport_protects() {
    fn ridge_behind(at: LatLon) -> Option<f64> {
        let runway = FIELD.moved(270.0, 0.5);
        let before = at.about(runway, 270.0).along_nm;
        Some(if before < -1.2 { 4_000.0 } else { FIELD_FT })
    }
    let out_nm = 3.0;
    let slope = tan(3.0_f64.to_radians()) * FEET_PER_NM;
    let alt_ft = FIELD_FT + 50.0 + out_nm * slope;
    let kt = 120.0;
    let mut own = cruise_at(out_nm + 0.5, alt_ft, kt);
    own.vertical_fpm = Some(-slope * kt / 60.0);
    let db = TestDb {
        relief: ridge_behind,
        ..TestDb::default()
    };
    let setup = TerrainSetup {
        look_ahead: LookAhead::Seconds120,
        ..TerrainSetup::default()
    };
    let out = look(&own, &[], &setup, &db);
    assert!(out.to_runway);
    assert_eq!(out.alert, None);

    // Stored airport suppresses obstacle alert within 2 NM of the strip below 1,500 ft AGL.
    let (mut own, mut db) = tower_ahead(0.8, 0.0);
    own.altitude_ft = Some(1_200.0);
    own.above_ground_ft = Some(1_100.0);
    for obstacle in &mut db.obstacles {
        obstacle.top_msl_ft = 1_200.0;
    }
    let strip = own.at.moved(90.0, 1.0);
    assert!(
        look(&own, &[], &TerrainSetup::default(), &db)
            .alert
            .is_some()
    );
    assert_eq!(
        look(&own, &[strip], &TerrainSetup::default(), &db).alert,
        None
    );
}
