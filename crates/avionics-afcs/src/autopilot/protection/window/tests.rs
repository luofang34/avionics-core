// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use super::*;

const WITHIN: Duration = Duration::from_secs(20);

fn after(steps: impl IntoIterator<Item = bool>) -> Window {
    let mut window = Window::default();
    for pushed in steps {
        window.step(pushed);
    }
    window
}

#[test]
fn every_step_with_a_push_counts_once_and_no_other() {
    let window = after((0..500).map(|step| step % 5 == 0));
    assert_eq!(window.pushed(WITHIN), STEP * 100);
    assert_eq!(Window::default().pushed(WITHIN), Duration::ZERO);
}

#[test]
fn a_push_counts_until_it_is_farther_back_than_the_window() {
    for within in [STEP, STEP * 63, STEP * 64, STEP * 65, WITHIN, LONGEST] {
        let steps = u32::try_from(within.as_micros() / STEP.as_micros()).unwrap();
        let mut window = after([true]);
        for step in 1..steps {
            window.step(false);
            assert_eq!(window.pushed(within), STEP, "{within:?}, {step}");
        }
        window.step(false);
        assert_eq!(window.pushed(within), Duration::ZERO, "{within:?}");
    }
}

#[test]
fn it_is_full_when_they_push_all_the_time() {
    let window = after([true; 3_000]);
    assert_eq!(window.pushed(WITHIN), WITHIN);
    assert_eq!(window.pushed(LONGEST), LONGEST);
    assert_eq!(window.pushed(Duration::MAX), LONGEST, "it knows no more");
}

#[test]
fn cleared_it_knows_of_no_push() {
    let mut window = after([true; 100]);
    window.clear();
    assert_eq!(window, Window::default());
}
