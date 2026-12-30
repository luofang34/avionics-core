// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use super::Push;

fn share(strength: f64, greatest: f64) -> Option<f64> {
    let toward_deg = 30.0;
    let push = Push {
        toward_deg,
        strength,
    };
    push.share_of(greatest)
}

#[test]
fn a_push_has_its_part_of_what_the_aircraft_gives_the_strongest() {
    assert_eq!(share(1.0, 0.5), Some(0.5));
    assert_eq!(share(0.25, 0.5), Some(0.125));
    assert_eq!(
        share(3.0, 0.5),
        Some(0.5),
        "none is harder than the hardest"
    );
    assert_eq!(share(1.0, 7.0), Some(1.0), "none has more than the servo");
}

#[test]
fn what_is_nothing_or_no_number_has_no_part() {
    for odd in [0.0, -0.0, -1.0, f64::NAN, f64::NEG_INFINITY] {
        assert_eq!(share(odd, 0.5), None, "{odd}");
        assert_eq!(share(1.0, odd), None, "{odd}");
    }
}
