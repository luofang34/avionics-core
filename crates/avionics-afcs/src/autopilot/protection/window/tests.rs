// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
use avionics_base::step::Clock;
use avionics_base::time::Time;

use super::*;

const WITHIN: Duration = Duration::from_secs(20);

struct Seen {
    clock: Clock,
    now: Time,
    window: Window,
}

impl Seen {
    fn after(steps: impl IntoIterator<Item = bool>) -> Self {
        let (clock, now) = (Clock::new(), Time::START);
        let mut seen = Self {
            clock,
            now,
            window: Window::default(),
        };
        for pushed in steps {
            seen.step(pushed);
        }
        seen
    }

    fn step(&mut self, pushed: bool) {
        self.goes_on(STEP, pushed);
    }

    fn goes_on(&mut self, by: Duration, pushed: bool) {
        self.now = self.now.after(by);
        self.window
            .step(&self.clock.tick(self.now).unwrap(), pushed);
    }

    fn pushed(&self, within: Duration) -> Duration {
        self.window.pushed(within)
    }
}

#[test]
fn every_step_with_a_push_counts_once_and_no_other() {
    let window = Seen::after((0..500).map(|step| step % 5 == 0));
    assert_eq!(window.pushed(WITHIN), STEP * 100);
    assert_eq!(Window::default().pushed(WITHIN), Duration::ZERO);
}

#[test]
fn a_push_counts_until_it_is_farther_back_than_the_window() {
    for within in [STEP, STEP * 63, STEP * 64, STEP * 65, WITHIN, LONGEST] {
        let steps = u32::try_from(within.as_micros() / STEP.as_micros()).unwrap();
        let mut window = Seen::after([true]);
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
    let window = Seen::after([true; 3_000]);
    assert_eq!(window.pushed(WITHIN), WITHIN);
    assert_eq!(window.pushed(LONGEST), LONGEST);
    assert_eq!(window.pushed(Duration::MAX), LONGEST, "it knows no more");
}

#[test]
fn cleared_it_knows_of_no_push() {
    let mut window = Seen::after([true; 100]);
    window.window.clear();
    assert_eq!(window.window, Window::default());
}

#[test]
fn what_lies_in_a_gap_counts_as_no_push() {
    let mut window = Seen::after([true; 100]);
    window.goes_on(Duration::from_secs(1), true);
    assert_eq!(window.pushed(WITHIN), STEP * 101);
    let of_the_last_second = window.pushed(Duration::from_secs(1));
    assert_eq!(of_the_last_second, STEP);
    window.goes_on(Duration::from_secs(3_600), false);
    assert_eq!(window.pushed(LONGEST), Duration::ZERO);
}
