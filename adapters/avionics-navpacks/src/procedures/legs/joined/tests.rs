// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::format;
use alloc::vec::Vec;

use avionics_base::legs::{LegSpeed, SpeedKind};
use avionics_base::navdata::AltitudeLimit::{self, At, AtOrAbove, AtOrBelow, Between};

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

/// The altitudes of the ILS 09 on a way in of `legs`, each a fix, a kind of leg and an altitude with
/// its mark. The final segment begins at ALFAA, not below 4000 feet.
fn altitudes(legs: &[(&str, &str, &str, &str)]) -> Vec<Option<AltitudeLimit>> {
    let on_final = |sequence| ["QQAA", "F", "L09", "L", sequence];
    let mut all = records();
    for (index, (fix, code, mark, feet)) in legs.iter().enumerate() {
        let sequence = format!("0{}0", index + 1);
        let of = ["QQAA", "F", "L09", "ACHARL", &sequence];
        let round = [(43, "R"), (70, "0800"), (74, "T010")];
        let round = if *code == "HF" { &round[..] } else { &[] };
        let more = [round, &[(82, *mark), (84, *feet)]].concat();
        all.push(leg(of, fix, code, &more));
    }
    let first = [(42, "I"), (82, "+"), (84, "04000")];
    all.extend([
        leg(on_final("010"), "ALFAAQQPC", "IF", &first),
        leg(on_final("020"), "RW09 QQPG", "TF", &[(42, "M")]),
    ]);
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    let way_in = (!legs.is_empty()).then_some("CHARL");
    let legs = procedures.legs("QQAA", "L09", way_in).unwrap().unwrap();
    legs.iter().map(|to| to.leg.altitude).collect()
}

/// The way from CHARL is not to come lower to ALFAA than its own record says.
#[test]
fn a_way_in_keeps_its_minimum_where_the_final_segment_has_a_lower_one() {
    let way_in = [
        ("CHARLQQPC", "IF", " ", "     "),
        ("ALFAAQQPC", "TF", "+", "05000"),
    ];
    assert_eq!(altitudes(&way_in)[1], Some(AtOrAbove(5_000.0)));
    // Also where the leg before it ends there and it is no hold.
    let twice = [("ALFAAQQPC", "IF", "+", "05000"), way_in[1]];
    assert_eq!(altitudes(&twice)[1], Some(AtOrAbove(5_000.0)));
    assert_eq!(altitudes(&[])[0], Some(AtOrAbove(4_000.0)));
}

/// Behind the hold the flight is over the fix once more, and may be lower there.
#[test]
fn a_hold_ends_by_the_minimum_of_the_final_segment_where_the_leg_to_it_keeps_its_own() {
    let way_in = [
        ("CHARLQQPC", "IF", " ", "     "),
        ("ALFAAQQPC", "TF", "+", "05000"),
        ("ALFAAQQPC", "HF", "+", "05000"),
    ];
    let told = altitudes(&way_in);
    assert_eq!(told[1], Some(AtOrAbove(5_000.0)));
    assert_eq!(told[2], Some(AtOrAbove(4_000.0)));
}

/// An aircraft that flies direct to the fix has nothing but the hold to tell how low it may be.
#[test]
fn a_hold_that_no_leg_leads_to_keeps_its_own_altitude() {
    let hold = |mark, feet| altitudes(&[("ALFAAQQPC", "HF", mark, feet)])[0];
    assert_eq!(hold("+", "05000"), Some(AtOrAbove(5_000.0)));
    assert_eq!(hold(" ", "04000"), Some(At(4_000.0)));
    assert_eq!(hold("+", "03000"), Some(AtOrAbove(4_000.0)));
    assert_eq!(hold(" ", "     "), Some(AtOrAbove(4_000.0)));
    // The leg before it ends at another fix.
    let elsewhere = [
        ("CHARLQQPC", "IF", "+", "06000"),
        ("ALFAAQQPC", "HF", "+", "05000"),
    ];
    assert_eq!(altitudes(&elsewhere)[1], Some(AtOrAbove(5_000.0)));
}

#[test]
fn a_hold_keeps_its_own_minimum_where_the_leg_to_it_does_not() {
    let hold = |mark, feet| {
        let way_in = [
            ("CHARLQQPC", "IF", " ", "     "),
            ("ALFAAQQPC", "TF", mark, feet),
            ("ALFAAQQPC", "HF", "+", "05000"),
        ];
        altitudes(&way_in)[2]
    };
    for (mark, feet) in [(" ", "     "), ("-", "06000"), ("+", "04500")] {
        assert_eq!(hold(mark, feet), Some(AtOrAbove(5_000.0)), "{mark}{feet}");
    }
    for (mark, feet) in [("+", "05000"), ("+", "05500"), (" ", "05000")] {
        assert_eq!(hold(mark, feet), Some(AtOrAbove(4_000.0)), "{mark}{feet}");
    }
}

/// The speeds at the fix where the way in ends, and at the first fix of the final segment alone.
fn speeds(way_in: (&str, &str), on_final: (&str, &str)) -> [Option<LegSpeed>; 2] {
    let of = |branch, sequence| ["QQAA", "F", "L09", branch, sequence];
    let limit = |role, (kt, mark)| [(42, role), (99, kt), (117, mark)];
    let mut all = records();
    all.extend([
        leg(of("ACHARL", "010"), "CHARLQQPC", "IF", &[]),
        leg(of("ACHARL", "020"), "ALFAAQQPC", "TF", &limit(" ", way_in)),
        leg(of("L", "010"), "ALFAAQQPC", "IF", &limit("I", on_final)),
        leg(of("L", "020"), "RW09 QQPG", "TF", &[(42, "M")]),
    ]);
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    let at = |way_in, index: usize| {
        let legs = procedures.legs("QQAA", "L09", way_in).unwrap().unwrap();
        legs[index].leg.speed
    };
    [at(Some("CHARL"), 1), at(None, 0)]
}

#[test]
fn of_two_speeds_at_a_fix_the_lower_one_counts() {
    let (fast, slow, none) = (("210", "-"), ("180", "-"), ("   ", " "));
    let told = |kt, kind| Some(LegSpeed { kt, kind });
    let (at_210, at_180) = (
        told(210.0, SpeedKind::AtOrBelow),
        told(180.0, SpeedKind::AtOrBelow),
    );
    assert_eq!(speeds(slow, fast), [at_180, at_210]);
    assert_eq!(speeds(fast, slow), [at_180, at_180]);
    assert_eq!(speeds(fast, none), [at_210, None]);
    assert_eq!(speeds(none, fast), [at_210, at_210]);
    // Of two that name one figure the later says how it is meant.
    assert_eq!(speeds(("210", " "), fast), [at_210, at_210]);
    // One that is a least speed does not set the other aside, whichever is the lower.
    let at_least = ("160", "+");
    assert_eq!(speeds(at_least, fast)[0], at_210);
    assert_eq!(speeds(fast, at_least)[0], at_210);
}

/// The record of the missed approach point does not say that it is flown over.
#[test]
fn the_missed_approach_point_is_flown_over() {
    let of = |sequence| ["QQAA", "F", "L09", "L", sequence];
    let mut all = records();
    all.extend([
        leg(of("010"), "ALFAAQQPC", "IF", &[(42, "F")]),
        leg(of("020"), "BRAVOQQPC", "TF", &[]),
        leg(of("030"), "RW09 QQPG", "TF", &[(42, "M")]),
        leg(of("040"), "CHARLQQPC", "DF", &[(41, "M")]),
    ]);
    let procedures = Procedures::read(file(&all, "\n").as_bytes(), None).unwrap();
    let legs = procedures.legs("QQAA", "L09", None).unwrap().unwrap();
    let over: Vec<_> = legs.iter().map(|to| to.leg.overfly).collect();
    assert_eq!(over, [false, false, true, false]);
}
