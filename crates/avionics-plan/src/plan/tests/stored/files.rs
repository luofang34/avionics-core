// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Kept plans that are written to a file and read again.

use std::string::{String, ToString};

use avionics_base::navdata::{AltitudeLimit, ApproachGuidance, PlaceName, PointKind};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::written::WRITTEN;
use super::*;
use crate::CrewAltitude;

type Kept = StoredPlan<12>;

/// The altitudes that a crew can give, for the points of [`full`] in their order.
const CREWS: [CrewAltitude; 6] = [
    CrewAltitude::Off,
    CrewAltitude::Level(180),
    CrewAltitude::Own(AltitudeLimit::At(4_500.0)),
    CrewAltitude::Own(AltitudeLimit::AtOrAbove(-100.0)),
    CrewAltitude::Own(AltitudeLimit::AtOrBelow(9_000.0)),
    CrewAltitude::Own(AltitudeLimit::Between(5_000.0, 7_000.0)),
];

/// A plan with something of every kind in it.
fn everything() -> Kept {
    let mut kept = Kept::new();
    full(&mut numbers()).store(&mut kept);
    kept.name = PlaceName::new("TO THE COAST").unwrap();
    for (kind, transition) in [
        (ProcedureKind::Approach, Some("HOME")),
        (ProcedureKind::Arrival, None),
    ] {
        kept.set_procedure(LoadedProcedure {
            transition: transition.map(|name| Name::new(name).unwrap()),
            runway: Some(Ident::new("36").unwrap()),
            is_changed: transition.is_none(),
            ..procedure(kind, "BBBB", "OTHER")
        });
    }
    let legs = kept.legs.clone();
    kept.legs.clear();
    for (leg, crew) in legs.iter().zip(CREWS) {
        let mut leg = *leg;
        leg.altitude = crew.into();
        if matches!(leg.source, StoredSource::Along { .. }) {
            // A figure that somebody can read.
            leg.point.at = LatLon::new(1.25, 0.0);
        }
        kept.push(leg).unwrap();
    }
    if let Some(end) = &mut kept.destination {
        end.altitude = CrewAltitude::Own(AltitudeLimit::At(1_000.0)).into();
    }
    kept
}

/// What a file with this `text` gives.
fn read(text: &Value) -> Result<Kept, String> {
    serde_json::from_str(&text.to_string()).map_err(|error| error.to_string())
}

/// Whether a plan can be made of what is `kept`.
fn is_restored(kept: &Kept) -> bool {
    Small::new(RULES).restore(kept, &mut numbers()).is_ok()
}

#[test]
fn a_plan_comes_back_from_a_file() {
    let kept = everything();
    let text = serde_json::to_string(&kept).unwrap();
    assert_eq!(serde_json::from_str::<Kept>(&text).unwrap(), kept);
    let crews: Vec<_> = kept.legs.iter().map(|leg| leg.altitude.crew()).collect();
    // One that the crew has taken away is kept as none.
    assert_eq!(crews[0], CrewAltitude::Published);
    assert_eq!(crews[1..], CREWS[1..]);
    assert!(is_restored(&kept));
}

/// In a form without names that has to know the length of a list before the first of its items.
#[test]
fn a_plan_comes_back_from_a_file_without_names() {
    for kept in [everything(), Kept::new()] {
        let bytes = postcard::to_stdvec(&kept).unwrap();
        assert_eq!(postcard::from_bytes::<Kept>(&bytes).unwrap(), kept);
    }
}

/// Whether all that is in `old` is in `new` with the same value. There may be more in `new`.
fn is_within(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => old
            .iter()
            .all(|(name, old)| new.get(name).is_some_and(|new| is_within(old, new))),
        (Value::Array(old), Value::Array(new)) => {
            old.len() == new.len() && old.iter().zip(new).all(|(old, new)| is_within(old, new))
        }
        _ => old == new,
    }
}

#[test]
fn a_file_that_was_written_once_is_still_read() {
    let written: Value = serde_json::from_str(WRITTEN).unwrap();
    assert_eq!(read(&written).unwrap(), everything());
    let now = serde_json::to_value(everything()).unwrap();
    assert!(is_within(&written, &now), "{now:#}");
}

fn have_names<T, const N: usize>(all: [(T, &str); N])
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    for (one, name) in all {
        assert_eq!(serde_json::to_value(&one).unwrap(), json!(name));
        assert_eq!(serde_json::from_value::<T>(json!(name)).unwrap(), one);
    }
}

/// These stand in the files of crews, also those that [`WRITTEN`] has none of. A new one joins them,
/// and none of them may get another name.
#[test]
fn what_has_a_name_in_a_file_keeps_it() {
    have_names([
        (PointKind::Airport, "Airport"),
        (PointKind::Vor, "Vor"),
        (PointKind::Ndb, "Ndb"),
        (PointKind::Fix, "Fix"),
        (PointKind::VisualPoint, "VisualPoint"),
        (PointKind::User, "User"),
        (PointKind::Runway, "Runway"),
        (PointKind::City, "City"),
        (PointKind::Centre, "Centre"),
        (PointKind::FlightService, "FlightService"),
    ]);
    have_names([
        (ApproachGuidance::Lnav, "Lnav"),
        (ApproachGuidance::LnavPlusV, "LnavPlusV"),
        (ApproachGuidance::LnavVnav, "LnavVnav"),
        (ApproachGuidance::Lp, "Lp"),
        (ApproachGuidance::LpPlusV, "LpPlusV"),
        (ApproachGuidance::Lpv, "Lpv"),
        (ApproachGuidance::Ils, "Ils"),
        (ApproachGuidance::Localizer, "Localizer"),
        (ApproachGuidance::Vor, "Vor"),
        (ApproachGuidance::Ndb, "Ndb"),
        (ApproachGuidance::Visual, "Visual"),
    ]);
    have_names([
        (ProcedureKind::Departure, "Departure"),
        (ProcedureKind::Arrival, "Arrival"),
        (ProcedureKind::Approach, "Approach"),
    ]);
    have_names([
        (StoredPlace::BeforeDeparture, "BeforeDeparture"),
        (StoredPlace::Enroute, "Enroute"),
        (StoredPlace::BehindArrival, "BehindArrival"),
    ]);
}

/// A file from before a plan had more in it is whole.
#[test]
fn what_a_file_does_not_tell_of_is_as_in_an_empty_plan() {
    assert_eq!(read(&json!({})).unwrap(), Kept::new());
    let mut less: Value = serde_json::from_str(WRITTEN).unwrap();
    less.as_object_mut().unwrap().remove("procedures");
    let less = read(&less).unwrap();
    assert_eq!(less.procedure(ProcedureKind::Approach), None);
    assert_eq!(less.legs, everything().legs);
}

/// A plan never ends before its last point because there was no room, and no procedure takes the
/// place of another.
#[test]
fn what_has_no_place_is_an_error() {
    let written: Value = serde_json::from_str(WRITTEN).unwrap();
    let text = written.to_string();
    assert!(serde_json::from_str::<StoredPlan<6>>(&text).is_ok());
    assert!(serde_json::from_str::<StoredPlan<5>>(&text).is_err());
    let mut twice = written;
    let procedures = twice["procedures"].as_array_mut().unwrap();
    procedures[2] = procedures[0].clone();
    assert!(read(&twice).unwrap_err().contains("one kind"));
}

/// What stands in a file may be anything. Whether a crew can have given it, one place decides: that
/// where the plan is taken out. Only a figure that has no room is refused before, on reading.
#[test]
fn an_altitude_that_no_crew_can_give_is_no_plan() {
    let is_taken = |file: &Value| read(file).is_ok_and(|kept| is_restored(&kept));
    let with = |altitude: Value| {
        let mut file: Value = serde_json::from_str(WRITTEN).unwrap();
        file["legs"][2]["altitude"] = altitude.clone();
        let of_a_leg = is_taken(&file);
        let mut file: Value = serde_json::from_str(WRITTEN).unwrap();
        file["destination"]["altitude"] = altitude;
        assert_eq!(is_taken(&file), of_a_leg);
        of_a_leg
    };
    for altitude in [
        json!({"low": 18_000.0, "high": 18_000.0, "is_level": true}),
        json!({"low": null, "high": null, "is_level": false}),
        // The crew can enter bounds the wrong way round, and what it can enter can be kept.
        json!({"low": 7_000.0, "high": 5_000.0, "is_level": false}),
    ] {
        assert!(with(altitude.clone()), "{altitude}");
    }
    for altitude in [
        json!({"low": 18_000.0, "high": 19_000.0, "is_level": true}),
        json!({"low": 18_050.0, "high": 18_050.0, "is_level": true}),
        json!({"low": 100_000.0, "high": 100_000.0, "is_level": true}),
        json!({"low": -100.0, "high": -100.0, "is_level": true}),
        json!({"low": null, "high": null, "is_level": true}),
        // Beyond what the figure can hold.
        json!({"low": 1e300, "high": 1e300, "is_level": false}),
    ] {
        assert!(!with(altitude.clone()), "{altitude}");
    }
}

/// A point along the way lies on one of the two legs at the point it was measured from.
#[test]
fn a_distance_that_no_leg_has_is_no_plan() {
    let is_restored_with = |nm: f64| {
        let mut kept = everything();
        let legs = kept.legs.clone();
        kept.legs.clear();
        for leg in &legs {
            let mut leg = *leg;
            if let StoredSource::Along { nm: of } = &mut leg.source {
                *of = nm;
            }
            kept.push(leg).unwrap();
        }
        is_restored(&kept)
    };
    for nm in [0.3, -0.3, 10_800.0, -10_800.0] {
        assert!(is_restored_with(nm), "{nm}");
    }
    for nm in [10_809.0, -10_809.0, 1e300, f64::INFINITY, f64::NAN] {
        assert!(!is_restored_with(nm), "{nm}");
    }
}
