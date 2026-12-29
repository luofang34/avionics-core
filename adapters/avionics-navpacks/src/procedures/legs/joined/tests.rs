// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_base::navdata::AltitudeLimit::{At, AtOrAbove, AtOrBelow, Between};

use super::both;
use crate::procedures::Procedures;
use crate::procedures::tests::made_up::{file, leg, records};

#[test]
fn of_two_limits_at_a_fix_both_are_kept() {
    for (one, other, kept) in [
        (AtOrAbove(5_000.0), AtOrAbove(4_000.0), AtOrAbove(5_000.0)),
        (AtOrBelow(5_000.0), AtOrBelow(4_000.0), AtOrBelow(4_000.0)),
        (
            AtOrAbove(4_000.0),
            AtOrBelow(5_000.0),
            Between(4_000.0, 5_000.0),
        ),
        (AtOrAbove(5_000.0), AtOrBelow(5_000.0), At(5_000.0)),
        (
            Between(3_700.0, 5_000.0),
            AtOrBelow(5_000.0),
            Between(3_700.0, 5_000.0),
        ),
        (AtOrAbove(4_000.0), At(5_000.0), At(5_000.0)),
    ] {
        assert_eq!(both(Some(one), Some(other)), Some(kept));
        assert_eq!(both(Some(other), Some(one)), Some(kept));
        assert_eq!(both(Some(one), None), Some(one));
        assert_eq!(both(None, Some(one)), Some(one));
    }
    assert_eq!(both(None, None), None);
}

#[test]
fn of_limits_that_exclude_each_other_the_later_counts() {
    let (above, exact) = (Some(AtOrAbove(5_000.0)), Some(At(4_000.0)));
    assert_eq!(both(above, exact), exact);
    assert_eq!(both(exact, above), above);
}

/// The way from CHARL is not to come lower to ALFAA than its own record says.
#[test]
fn a_way_in_keeps_its_minimum_where_the_final_segment_has_a_lower_one() {
    let way_in = |sequence| ["QQAA", "F", "L09", "ACHARL", sequence];
    let on_final = |sequence| ["QQAA", "F", "L09", "L", sequence];
    let above = |feet, role| [(42, role), (82, "+"), (84, feet)];
    let mut all = records();
    all.extend([
        leg(way_in("010"), "CHARLQQPC", "IF", &[]),
        leg(way_in("020"), "ALFAAQQPC", "TF", &above("05000", " ")),
        leg(on_final("010"), "ALFAAQQPC", "IF", &above("04000", "I")),
        leg(on_final("020"), "RW09 QQPG", "TF", &[(42, "M")]),
    ]);
    let held = |sequence| ["QQAA", "F", "L09", "ADELTA", sequence];
    let round = [(43, "R"), (70, "0800"), (74, "T010")];
    all.extend([
        leg(held("010"), "ALFAAQQPC", "IF", &above("05000", " ")),
        leg(
            held("020"),
            "ALFAAQQPC",
            "HF",
            &[&round[..], &above("05000", " ")].concat(),
        ),
    ]);
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    let limit = |transition, at: usize| {
        let legs = procedures.legs("QQAA", "L09", transition).unwrap().unwrap();
        legs[at].leg.altitude
    };
    assert_eq!(limit(Some("CHARL"), 1), Some(AtOrAbove(5_000.0)));
    // Behind the hold the flight is over the fix once more.
    assert_eq!(limit(Some("DELTA"), 1), Some(AtOrAbove(4_000.0)));
    assert_eq!(limit(None, 0), Some(AtOrAbove(4_000.0)));
}
