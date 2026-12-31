// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Tests for hold specifications, active hold helpers, previews, and refusals.

use avionics_base::earth::LatLon;
use avionics_base::legs::{Code, Entry, Given, Leg, Length, Pace, Side, Turning, Wind};
use avionics_base::memory::Ident;
use avionics_base::navdata::{ProcedureKind, ProcedureLeg};

use super::spec;
use crate::navigation::tests::{NOWHERE, at, id, small};
use crate::plan::tests::{fix, procedure};
use crate::{
    ActiveHold, HoldSide, HoldSpec, Numbers, PlanCommand, PlanRefusal, UnitNumber, preview_hold,
};
use avionics_base::command::can;

const PACE: Pace = Pace {
    airspeed_kt: 120.0,
    wind: Wind {
        from_deg: 0.0,
        kt: 0.0,
    },
    climb_ft_nm: 300.0,
    limit_deg: 25.0,
    turning: Turning {
        bank_deg: 15.0,
        steep_deg: 20.0,
        margin_deg: 3.0,
        most_deg: 120.0,
        most_nm: 10.0,
        join_deg: 45.0,
    },
};

#[test]
fn hold_spec_helpers_efc_and_preview() {
    let inbound = HoldSpec::from_course(370.0, false, Side::Right, Length::Time(60.0), None);
    assert!((inbound.inbound_true_deg - 10.0).abs() < 1e-9);
    let outbound =
        HoldSpec::from_course(90.0, true, Side::Left, Length::Distance(4.0), Some(100.0));
    assert!((outbound.inbound_true_deg - 270.0).abs() < 1e-9);

    let sectors = [
        (180.0, HoldSide::North, "North"),
        (225.0, HoldSide::Northeast, "Northeast"),
        (270.0, HoldSide::East, "East"),
        (315.0, HoldSide::Southeast, "Southeast"),
        (0.0, HoldSide::South, "South"),
        (45.0, HoldSide::Southwest, "Southwest"),
        (90.0, HoldSide::West, "West"),
        (135.0, HoldSide::Northwest, "Northwest"),
    ];
    for (inbound_deg, expected_side, expected_name) in sectors {
        assert_eq!(HoldSpec::side(inbound_deg, Side::Right), expected_side);
        assert_eq!(
            HoldSpec::side_cardinal(inbound_deg, Side::Left),
            expected_name
        );
    }
    assert_eq!(HoldSpec::side_cardinal(202.49, Side::Right), "North");
    assert_eq!(HoldSpec::side_cardinal(202.5, Side::Right), "Northeast");

    let active = ActiveHold {
        leg_id: Numbers::of(UnitNumber::ONLY).next().unwrap(),
        fix: LatLon::new(0.0, 0.0),
        ident: Ident::new("FIX").unwrap(),
        is_crew_hold: true,
        inbound_true_deg: 0.0,
        turn: Side::Right,
        length: Length::Distance(4.0),
        efc_utc_s: Some(500.0),
        entry: None,
        is_outbound: false,
    };
    assert!(!active.is_efc_expired(499.9));
    assert!(active.is_efc_expired(500.0));
    assert!(active.is_efc_expired(600.0));
    assert!(!active.is_efc_expired(f64::NAN));
    let no_efc = ActiveHold {
        efc_utc_s: None,
        ..active
    };
    assert!(!no_efc.is_efc_expired(999.0));

    let at = LatLon::new(39.0, -75.0);
    for entry in [
        None,
        Some(Entry::Direct),
        Some(Entry::Parallel),
        Some(Entry::Teardrop),
    ] {
        let row = preview_hold(at, &spec(90.0, Side::Right, 4.0), &PACE, entry)
            .expect("preview should succeed");
        assert!(!row.segments.is_empty());
        assert!(row.round.is_some());
    }
    let timed = HoldSpec {
        length: Length::Time(60.0),
        ..spec(0.0, Side::Left, 4.0)
    };
    assert!(preview_hold(at, &timed, &PACE, None).is_some());
    assert!(preview_hold(LatLon::new(95.0, 0.0), &timed, &PACE, None).is_none());
    assert!(preview_hold(at, &spec(f64::NAN, Side::Right, 4.0), &PACE, None).is_none());
    let zero_pace = Pace {
        airspeed_kt: 0.0,
        ..PACE
    };
    assert!(preview_hold(at, &timed, &zero_pace, None).is_none());
}

#[test]
fn invalid_hold_specs_are_refused() {
    let plan = small();
    let one = id(&plan, 1);
    let good = spec(0.0, Side::Right, 4.0);
    let bad_specs = [
        HoldSpec {
            inbound_true_deg: f64::NAN,
            ..good
        },
        HoldSpec {
            length: Length::Distance(0.0),
            ..good
        },
        HoldSpec {
            length: Length::Distance(-1.0),
            ..good
        },
        HoldSpec {
            length: Length::Distance(6_000.0),
            ..good
        },
        HoldSpec {
            length: Length::Time(0.0),
            ..good
        },
        HoldSpec {
            length: Length::Time(4_000.0),
            ..good
        },
        HoldSpec {
            efc_utc_s: Some(f64::INFINITY),
            ..good
        },
    ];
    for bad in bad_specs {
        assert!(!bad.is_sound());
        let cmd = PlanCommand::HoldAtLeg {
            leg: one,
            hold: bad,
        };
        assert_eq!(can(&plan, &cmd, &NOWHERE), Err(PlanRefusal::NotSound));
        let ppos = PlanCommand::HoldAtPresentPosition { hold: bad };
        assert_eq!(can(&plan, &ppos, &at(1.0)), Err(PlanRefusal::NotSound));
    }
}

#[test]
fn invalid_hold_targets_and_missing_position_are_refused() {
    let mut plan = small();
    let given = Given {
        course_deg: Some(30.0),
        altitude_ft: Some(800.0),
        ..Given::default()
    };
    let climb = ProcedureLeg {
        leg: Leg::coded(Code::Va, &given).unwrap(),
        point: None,
    };
    let departure = procedure(ProcedureKind::Departure, "AAAA", "OUT1");
    plan.change(NOWHERE, |p, n| p.load(departure, &[climb], n))
        .unwrap();
    let (no_point_leg, one, dest) = (id(&plan, 1), id(&plan, 2), id(&plan, 4));
    let gone = Numbers::of(UnitNumber::new(7).unwrap()).next().unwrap();
    let good = spec(0.0, Side::Right, 4.0);
    let cases = [
        (
            PlanCommand::HoldAtLeg {
                leg: gone,
                hold: good,
            },
            NOWHERE,
            PlanRefusal::NoSuchLeg,
        ),
        (
            PlanCommand::HoldAtLeg {
                leg: no_point_leg,
                hold: good,
            },
            NOWHERE,
            PlanRefusal::NoPoint,
        ),
        (
            PlanCommand::HoldAtLeg {
                leg: dest,
                hold: good,
            },
            NOWHERE,
            PlanRefusal::EndsThere,
        ),
        (
            PlanCommand::HoldAtPresentPosition { hold: good },
            NOWHERE,
            PlanRefusal::NoPosition,
        ),
        (
            PlanCommand::DirectToHold {
                leg: Some(one),
                point: fix("ONE", 1.0),
                hold: good,
            },
            NOWHERE,
            PlanRefusal::NoPosition,
        ),
        (
            PlanCommand::DirectToHold {
                leg: None,
                point: fix("BAD", 91.0),
                hold: good,
            },
            at(1.0),
            PlanRefusal::NotSound,
        ),
    ];
    for (cmd, here, expected) in cases {
        assert_eq!(can(&plan, &cmd, &here), Err(expected));
    }
}
