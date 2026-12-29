// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Which part of a procedure a branch belongs to.

use alloc::string::ToString;

use crate::procedures::legs::phase_of;
use crate::procedures::tests::made_up::record;
use crate::procedures::{COMMON_PHASE, ENROUTE_PHASE, RUNWAY_PHASE};

#[test]
fn a_branch_belongs_to_the_runway_by_its_kind_or_by_its_name() {
    let phase = |part: u8, kind: &str, ident: &str| {
        let line = record(&[(19, kind), (20, ident)]);
        phase_of(part, line.as_bytes())
    };
    for (part, of_runway, common, enroute) in [
        (b'D', "14F", "25M", "36SV"),
        (b'E', "369", "258M", "147F"),
        (b'F', "", "ILRS", "A"),
    ] {
        for (kinds, wanted) in [
            (of_runway, RUNWAY_PHASE),
            (common, COMMON_PHASE),
            (enroute, ENROUTE_PHASE),
        ] {
            for kind in kinds.chars() {
                let told = phase(part, &kind.to_string(), "ALL");
                assert_eq!(told, wanted, "{} {kind}", char::from(part));
            }
        }
    }
    // A kind that is not known here, or a common one, is of the runway that it names.
    for part in *b"DE" {
        for kind in ["T", "2", "5"] {
            assert_eq!(phase(part, kind, "RW09"), RUNWAY_PHASE);
            assert_eq!(phase(part, kind, "QQV"), COMMON_PHASE);
        }
        assert_eq!(phase(part, "6", "RW09"), phase(part, "6", "ALL"));
    }
    assert_eq!(phase(b'F', "I", "RW09"), COMMON_PHASE);
}
