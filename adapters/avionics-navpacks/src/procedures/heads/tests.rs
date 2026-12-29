// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::ControlFlow;

use avionics_base::navdata::NavDb;

use crate::procedures::Procedures;
use crate::procedures::tests::made_up::{file, leg, records};

fn with(own: &[String]) -> Procedures {
    let all = [&records()[..], own].concat();
    Procedures::read(file(&all, "\n").as_bytes(), None).unwrap()
}

/// The keys of QQAA that have `part` in them, and how many are left out there.
fn keys(procedures: &Procedures, part: &str) -> (Vec<String>, u32) {
    let mut keys = Vec::new();
    let found = procedures.procedures("QQAA", usize::MAX, &mut |head| {
        keys.extend(head.key.contains(part).then(|| head.key.to_owned()));
        ControlFlow::Continue(())
    });
    (keys, found.unwrap().left_out)
}

/// QQAA has the runways 09 and 27.
#[test]
fn a_runway_that_the_file_does_not_have_is_not_offered() {
    let to = |branch| {
        let of = ["QQAA", "E", "CLOSD1", branch, "010"];
        leg(of, "ALFAAQQPC", "IF", &[])
    };
    let procedures = with(&["6RW09", "6RW14", "6RW32"].map(to));
    let offered = Vec::from(["CLOSD1.RW09".to_owned()]);
    assert_eq!(keys(&procedures, "CLOSD1"), (offered, 2));
    let legs = |key| procedures.legs("QQAA", key, None).unwrap();
    assert_eq!(legs("CLOSD1.RW09").map(|legs| legs.len()), Some(1));
    assert_eq!(legs("CLOSD1.RW14"), None);
    assert_eq!(legs("CLOSD1"), None);
}
