// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use alloc::vec::Vec;

use super::cycle_of_whole;
use crate::procedures::error::ProcedureError;
use crate::procedures::tests::made_up::{file, record, records};

#[test]
fn a_whole_file_is_one_however_its_lines_end() {
    let records = records();
    for end in ["\n", "\r\n"] {
        let text = file(&records, end);
        assert_eq!(cycle_of_whole(text.as_bytes()), Ok([26, 13]));
        let open = text.strip_suffix(end).unwrap();
        assert_eq!(cycle_of_whole(open.as_bytes()), Ok([26, 13]));
    }
}

#[test]
fn a_file_that_was_cut_is_refused() {
    let records = records();
    let text = file(&records, "\r\n");
    let line = 132 + 2;
    let whole = records.len();
    assert_eq!(
        cycle_of_whole(&text.as_bytes()[..text.len() - line]),
        Err(ProcedureError::Records {
            found: whole - 1,
            told: whole
        })
    );
    // Within the last line, which is behind two that are about the file.
    assert_eq!(
        cycle_of_whole(&text.as_bytes()[..text.len() - 40]),
        Err(ProcedureError::Columns {
            line: whole + 2,
            columns: line - 40,
            told: 132
        })
    );
    let one_too_many = [text.as_str(), &record(&[(0, "S")])].concat();
    assert!(matches!(
        cycle_of_whole(one_too_many.as_bytes()),
        Err(ProcedureError::Records { found, .. }) if found == whole + 1
    ));
}

#[test]
fn a_line_of_another_length_is_told() {
    let mut records = records();
    records[3].pop();
    assert_eq!(
        cycle_of_whole(file(&records, "\n").as_bytes()),
        Err(ProcedureError::Columns {
            line: 6,
            columns: 131,
            told: 132
        })
    );
}

#[test]
fn a_file_of_another_kind_is_refused() {
    let text = file(&records(), "\n");
    let others: Vec<_> = [
        ("HDR01FAACIFP18 ", "HDR01FAACIFP17 "),
        ("HDR01FAACIFP18 ", "HDR02FAACIFP18 "),
        ("P0132", "P01E2"),
        ("2613", "26  "),
    ]
    .map(|(from, to)| text.replacen(from, to, 1))
    .into();
    for other in others.iter().map(|other| other.as_bytes()) {
        assert_eq!(cycle_of_whole(other), Err(ProcedureError::Header));
    }
    for other in [&b""[..], b"\n", b"FBCIFP01", b"HDR01FAACIFP18"] {
        assert_eq!(cycle_of_whole(other), Err(ProcedureError::Header));
    }
}
