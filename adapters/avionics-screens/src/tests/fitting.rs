// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What is asked for once.

use std::cell::Cell;
use std::future::ready;

use crate::Fitting;

#[test]
fn it_is_made_once_and_can_be_changed() {
    let made = Cell::new(0);
    let mut fitting = Fitting::<u32, ()>::default();
    assert_eq!(fitting.ready(), None);
    for _ in 0..3 {
        let make = || {
            made.set(made.get() + 1);
            ready(Ok(5))
        };
        assert_eq!(fitting.ask(make), Ok(()));
    }
    assert_eq!((made.get(), fitting.ready()), (1, Some(&5)));
    *fitting.ready_mut().unwrap() = 6;
    assert_eq!(fitting.ready(), Some(&6));
    assert!(!fitting.has_failed());
}

/// A device that refused it would refuse it in every frame.
#[test]
fn a_failure_is_told_once_and_not_tried_again() {
    let mut fitting = Fitting::<u32, &str>::default();
    assert_eq!(fitting.ask(|| ready(Err("no"))), Err("no"));
    assert_eq!(fitting.ask(|| ready(Ok(1))), Ok(()));
    assert_eq!(fitting.ready(), None);
    assert!(fitting.has_failed());
}
