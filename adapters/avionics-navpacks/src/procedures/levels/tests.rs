// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_base::navdata::ApproachGuidance::{self, Lnav, LnavPlusV, LnavVnav, Lp, LpPlusV, Lpv};

use super::{ProcedureName, ServiceLevels};
use crate::procedures::tests::made_up::record;

/// What is told of an approach by the lines that have `words` behind its name.
fn told(section: &str, route: &str, lines: &[&[(usize, &str)]]) -> Option<ApproachGuidance> {
    let subject = [(4, section), (6, "QQAA"), (12, "FR01"), (19, route)];
    let mut levels = ServiceLevels::default();
    let mut name = None;
    for words in lines {
        let line = record(&[&subject, *words].concat());
        levels.take(line.as_bytes());
        name = ProcedureName::in_line(line.as_bytes(), b'F');
    }
    levels.of(name.unwrap())
}

#[test]
fn the_best_authorized_service_level_is_the_guidance() {
    let vnav = "ALNAV/VNAV";
    for (first, second, descent, guidance) in [
        ("ALPV", vnav, "-300", Lpv),
        ("NLPV", vnav, "-300", LnavVnav),
        ("ALP", "NLNAV/VNAV", "-300", LpPlusV),
        ("ALP", "", " 000", Lp),
        ("NLP", "", "-300", LnavPlusV),
        ("", "", "-304", LnavPlusV),
        ("", "", " 000", Lnav),
        ("", "", "", Lnav),
        // Nor does an approach climb to its runway.
        ("", "", " 300", Lnav),
        ("NLPV", vnav, " 000", Lnav),
    ] {
        let levels = [(38, "2W"), (40, first), (51, second), (62, "ALNAV")];
        let last = [(38, "1"), (42, "M"), (102, descent)];
        for section in ["P", "H"] {
            let told = told(section, "R", &[&levels, &last]);
            assert_eq!(told, Some(guidance), "{first} {second} {descent}");
        }
    }
}

#[test]
fn a_glidepath_is_told_by_its_angle_whatever_the_approach_leads_to() {
    let without_levels = |route, descent| {
        let first = [(38, "0"), (42, "F")];
        let last = [(38, "0"), (42, "M"), (102, descent)];
        told("P", route, &[&first, &last])
    };
    for (route, with_an_angle) in [("R", LnavPlusV), ("P", LnavPlusV), ("H", LnavVnav)] {
        assert_eq!(without_levels(route, "-304"), Some(with_an_angle));
        assert_eq!(without_levels(route, " 000"), Some(Lnav), "{route}");
    }
    assert_eq!(without_levels("V", "-304"), None);
}
