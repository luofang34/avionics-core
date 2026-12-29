// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The keys of a deck that has more modes for the course of a receiver. These rows come before the
//! others of the same keys.

use super::super::super::facts::Fact::Attitude;
use super::super::super::facts::Fitted::RadialApproach;
use super::{Does, Row, approach_given, row};
use crate::keys::Key;
use crate::modes::Lateral::{self, Vor, VorApproach};

/// The guide has no word on what the other of the two keys does.
const RADIAL_APPROACH: &str = "190-02177-03_b, 7.4, VOR Approach Mode, and our reading of it";

/// `mode` takes the place of the other mode that follows the radial.
fn other(flown: &mut Lateral, armed: &mut Option<Lateral>, mode: Lateral) {
    match armed {
        Some(armed) => *armed = mode,
        None => *flown = mode,
    }
}

pub(super) const KEYS: &[Row] = &[
    row(
        Key::Navigation,
        RADIAL_APPROACH,
        |m, f| f.has(Attitude) && m.on(VorApproach),
        Does::Changes(|m, _| other(&mut m.lateral, &mut m.lateral_armed, Vor)),
    ),
    row(
        Key::Approach,
        RADIAL_APPROACH,
        |m, f| f.has(Attitude) && f.is_fitted(RadialApproach) && m.on(Vor) && !approach_given(f),
        Does::Changes(|m, _| {
            other(&mut m.lateral, &mut m.lateral_armed, VorApproach);
            m.approach_course = Some(VorApproach);
        }),
    ),
];
