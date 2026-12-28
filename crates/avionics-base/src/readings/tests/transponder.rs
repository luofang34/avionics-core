// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Aging and default state for transponder readings.

use super::{State, grows_old};
use crate::readings::{Reading, Transponder};
use crate::transponder::{Code, Mode, Working};

#[test]
fn every_reading_of_a_transponder_grows_old() {
    let default = Transponder::default();
    assert_eq!(
        [
            default.code.state(),
            default.mode.state(),
            default.working.state(),
            default.replying.state(),
            default.identifying.state(),
            default.is_on.state(),
            default.testing.state(),
        ],
        [State::NoData; 7]
    );
    let transponder = Transponder {
        code: Reading::told(Code::VISUAL),
        mode: Reading::told(Mode::Altitude),
        working: Reading::told(Working::Ground),
        replying: Reading::told(true),
        identifying: Reading::told(false),
        is_on: Reading::told(true),
        testing: Reading::told(false),
    };
    grows_old(transponder, |told| {
        let (mode, working) = (told.mode.state(), told.working.state());
        let (replying, identifying) = (told.replying.state(), told.identifying.state());
        let (is_on, testing) = (told.is_on.state(), told.testing.state());
        [
            told.code.state(),
            mode,
            working,
            replying,
            identifying,
            is_on,
            testing,
        ]
    });
}
