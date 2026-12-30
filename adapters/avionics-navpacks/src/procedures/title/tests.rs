// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_base::navdata::ApproachGuidance::{Ils, Lnav, Localizer, Ndb, Visual, Vor};

use super::ApproachName;

#[test]
fn an_approach_is_called_as_a_pilot_knows_it() {
    for (ident, route_type, title, runway, guidance) in [
        ("I32L", b'I', "ILS 32L", Some("32L"), Ils),
        ("I04R", b'I', "ILS 04R", Some("04R"), Ils),
        ("L09-Z", b'L', "LOC Z 09", Some("09"), Localizer),
        ("X28RZ", b'X', "LDA Z 28R", Some("28R"), Localizer),
        ("R19-Y", b'R', "RNAV Y 19", Some("19"), Lnav),
        ("R22LZ", b'R', "RNAV Z 22L", Some("22L"), Lnav),
        ("H04CU", b'H', "RNAV (RNP) U 04C", Some("04C"), Lnav),
        ("V22", b'V', "VOR 22", Some("22"), Vor),
        ("S22", b'S', "VOR 22", Some("22"), Vor),
        ("D22", b'D', "VOR/DME 22", Some("22"), Vor),
        ("B17", b'B', "LOC BC 17", Some("17"), Localizer),
        ("Q22", b'Q', "NDB/DME 22", Some("22"), Ndb),
        ("RNV-A", b'R', "RNAV-A", None, Lnav),
        ("RNVA", b'R', "RNAV-A", None, Lnav),
        ("VOR-A", b'S', "VOR-A", None, Vor),
        ("VDM-B", b'D', "VOR/DME-B", None, Vor),
        ("LBC-B", b'B', "LOC BC-B", None, Localizer),
        ("NDB-C", b'N', "NDB-C", None, Ndb),
        ("R027", b'R', "COPTER RNAV 027\u{b0}", None, Lnav),
        ("P11", b'P', "GPS 11", Some("11"), Lnav),
        ("?", b' ', "APPROACH", None, Visual),
        ("", b' ', "APPROACH", None, Visual),
    ] {
        let name = ApproachName::of(ident, route_type);
        assert_eq!(name.title, title);
        assert_eq!(name.runway.as_deref(), runway, "{ident}");
        assert_eq!(name.guidance, guidance, "{ident}");
    }
}
