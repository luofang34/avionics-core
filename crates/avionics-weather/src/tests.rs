// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use avionics_base::earth::LatLon;

use crate::{
    Advisory, AdvisoryKind, AirmetKind, AloftStation, Forecast, Intensity, Metar, Notam, Observed,
    PilotReport, RadarLoop, Reported, SkyCover, Weather, WeatherGrid, WeatherProduct, WeatherSlice,
};

const KEPT_MIN: [(WeatherProduct, f64); 15] = [
    (WeatherProduct::NationalRadar, 75.0),
    (WeatherProduct::RegionalRadar, 75.0),
    (WeatherProduct::CloudTops, 105.0),
    (WeatherProduct::Aloft, 720.0),
    (WeatherProduct::Lightning, 75.0),
    (WeatherProduct::Metar, 480.0),
    (WeatherProduct::Taf, 720.0),
    (WeatherProduct::CentreAdvisory, 120.0),
    (WeatherProduct::Airmet, 720.0),
    (WeatherProduct::Sigmet, 720.0),
    (WeatherProduct::PilotReport, 240.0),
    (WeatherProduct::Notam, 720.0),
    (WeatherProduct::FlightRestriction, 720.0),
    (WeatherProduct::Turbulence, 105.0),
    (WeatherProduct::Icing, 105.0),
];

fn sample_metar(age_min: f64) -> Metar {
    Metar {
        ident: String::from("KTST"),
        at: LatLon::new(39.5, -75.5),
        text: String::from("KTST 000000Z"),
        ceiling_ft: None,
        visibility_sm: Some(10.0),
        wind_deg: None,
        wind_kt: 0.0,
        gust_kt: None,
        altimeter_inhg: Some(29.92),
        temperature_c: Some(15.0),
        dewpoint_c: Some(5.0),
        age_min,
    }
}

fn full_weather(age_min: f64) -> Weather {
    let grid = WeatherGrid {
        south_west: LatLon::new(39.0, -76.0),
        cell_lon_deg: 0.5,
        cell_lat_deg: 0.5,
        columns: 2,
        levels: vec![0, 1, 2, 3],
        age_min,
    };
    let advisory = |kind| Advisory {
        kind,
        text: String::from("TEST"),
        outline: vec![LatLon::new(39.0, -76.0)],
        height_ft: None,
        age_min,
    };
    Weather {
        metars: vec![sample_metar(age_min)],
        forecasts: vec![Forecast {
            ident: String::from("KTST"),
            text: String::from("TAF"),
            age_min,
        }],
        notams: vec![Notam {
            ident: String::from("KTST"),
            text: String::from("NOTAM"),
            age_min,
        }],
        advisories: vec![
            advisory(AdvisoryKind::Sigmet),
            advisory(AdvisoryKind::Airmet(AirmetKind::Icing)),
            advisory(AdvisoryKind::CentreAdvisory),
            advisory(AdvisoryKind::FlightRestriction { active: true }),
        ],
        pilot_reports: vec![PilotReport {
            at: LatLon::new(39.5, -75.5),
            of: Reported::Sky(SkyCover::Clear),
            text: String::from("UA"),
            age_min,
        }],
        regional: RadarLoop {
            newest: Some(grid.clone()),
            before: Vec::new(),
        },
        national: RadarLoop {
            newest: Some(grid.clone()),
            before: Vec::new(),
        },
        cloud_tops: Some(grid.clone()),
        turbulence: Observed {
            of: vec![WeatherSlice {
                altitude_ft: 6_000.0,
                severity: grid.clone(),
                large_drops: Vec::new(),
            }],
            age_min,
        },
        icing: Observed {
            of: vec![WeatherSlice {
                altitude_ft: 6_000.0,
                severity: grid,
                large_drops: Vec::new(),
            }],
            age_min,
        },
        lightning: Observed {
            of: vec![LatLon::new(39.5, -75.5)],
            age_min,
        },
        aloft: Observed {
            of: vec![AloftStation {
                at: LatLon::new(39.5, -75.5),
                levels: Vec::new(),
            }],
            age_min,
        },
    }
}

#[test]
fn every_product_expires_at_its_validity_limit() {
    for product in WeatherProduct::ALL {
        let count = KEPT_MIN.iter().filter(|(p, _)| *p == product).count();
        assert_eq!(count, 1, "{product:?}");
    }
    for (product, limit) in KEPT_MIN {
        let mut fresh = full_weather(limit - 1.0);
        fresh.discard_expired();
        assert_eq!(fresh.age_min(product), Some(limit - 1.0), "{product:?}");

        let mut stale = full_weather(limit + 1.0);
        stale.discard_expired();
        assert_eq!(stale.age_min(product), None, "{product:?}");
    }
}

#[test]
fn radar_loop_keeps_an_hour_of_spaced_frames() {
    let mut radar = RadarLoop::default();
    for _ in 0..24 {
        radar.each_age(|age| {
            *age += 5.0;
            true
        });
        radar.receive(WeatherGrid::default());
    }
    let ages: Vec<f64> = radar.before.iter().map(|p| p.age_min).collect();
    assert_eq!(radar.newest.expect("newest").age_min, 0.0);
    assert_eq!(ages.len(), 4);
    assert!(ages.windows(2).all(|pair| pair[1] - pair[0] >= 15.0));
    assert!(ages.last().copied().expect("oldest") >= 45.0);
}

#[test]
fn old_flag_and_grid_lookup_and_echo_levels() {
    for (product, kept) in KEPT_MIN {
        assert!(!product.is_old(kept / 2.0), "{product:?}");
        assert!(product.is_old(kept / 2.0 + 0.1), "{product:?}");
    }
    let levels = [4.9, 5.0, 19.9, 20.0, 30.0, 40.0, 45.0, 50.0, 55.0, 70.0];
    assert_eq!(
        levels.map(WeatherGrid::radar_level),
        [0, 1, 1, 2, 3, 4, 5, 6, 7, 7]
    );

    let grid = WeatherGrid {
        south_west: LatLon::new(39.0, -76.0),
        cell_lon_deg: 1.0,
        cell_lat_deg: 1.0,
        columns: 2,
        levels: vec![1, 2, 3, WeatherGrid::NOT_COVERED],
        age_min: 0.0,
    };
    assert_eq!(grid.at(LatLon::new(39.2, -75.8)), Some(1));
    assert_eq!(
        grid.at(LatLon::new(40.2, -74.5)),
        Some(WeatherGrid::NOT_COVERED)
    );
    assert_eq!(grid.at(LatLon::new(38.9, -75.5)), None);
    assert_eq!(grid.at(LatLon::new(39.5, -73.9)), None);
    assert_eq!(WeatherGrid::default().at(LatLon::new(0.0, 0.0)), None);
}

#[test]
fn nan_and_negative_ages_are_discarded_and_advisory_helpers_work() {
    let mut bad = full_weather(f64::NAN);
    bad.discard_expired();
    for product in WeatherProduct::ALL {
        assert_eq!(bad.age_min(product), None, "{product:?}");
    }
    let mut neg = full_weather(-1.0);
    neg.discard_expired();
    assert_eq!(neg.age_min(WeatherProduct::Metar), None);
    assert!(AdvisoryKind::Airmet(AirmetKind::FreezingLevel).is_line());
    assert!(!AdvisoryKind::Sigmet.is_line());
    assert_eq!(Intensity::Severe.level(), 4);
    assert_eq!(Intensity::Extreme.level(), 5);
}
