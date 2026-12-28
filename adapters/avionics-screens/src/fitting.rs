// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a graphics device makes ready, which a browser finishes some frames after it was asked for.

use std::cell::RefCell;
use std::rc::Rc;

/// Something that is asked for once and is there from then on, or some frames later.
#[derive(Debug)]
pub struct Fitting<T, E>(State<T, E>);

/// Where what is being made is put when it is done.
type Done<T, E> = Rc<RefCell<Option<Result<T, E>>>>;

#[derive(Debug)]
enum State<T, E> {
    /// It was not asked for.
    Idle,
    /// It is being made.
    Making(Done<T, E>),
    /// It is there.
    Ready(Box<T>),
    /// It could not be made.
    Failed,
}

impl<T, E> Default for Fitting<T, E> {
    fn default() -> Self {
        Self(State::Idle)
    }
}

impl<T: 'static, E: 'static> Fitting<T, E> {
    /// Asks for what `making` makes, unless that was done, and looks whether it is there.
    ///
    /// # Errors
    ///
    /// Tells once why it could not be made. It is not asked for again then.
    pub fn ask<F>(&mut self, making: impl FnOnce() -> F) -> Result<(), E>
    where
        F: Future<Output = Result<T, E>> + 'static,
    {
        if matches!(self.0, State::Idle) {
            let done = Done::default();
            let making = making();
            self.0 = State::Making(Rc::clone(&done));
            run(async move {
                let made = making.await;
                *done.borrow_mut() = Some(made);
            });
        }
        let State::Making(done) = &self.0 else {
            return Ok(());
        };
        let made = done.borrow_mut().take();
        match made {
            Some(Ok(made)) => self.0 = State::Ready(Box::new(made)),
            Some(Err(error)) => {
                self.0 = State::Failed;
                return Err(error);
            }
            // Whoever made it is gone without a word.
            None if Rc::strong_count(done) == 1 => self.0 = State::Failed,
            None => {}
        }
        Ok(())
    }

    /// It, once it is there.
    #[must_use]
    pub fn ready(&self) -> Option<&T> {
        match &self.0 {
            State::Ready(it) => Some(it),
            _ => None,
        }
    }

    /// The same, to be changed.
    pub fn ready_mut(&mut self) -> Option<&mut T> {
        match &mut self.0 {
            State::Ready(it) => Some(it),
            _ => None,
        }
    }

    /// Whether it could not be made.
    #[must_use]
    pub const fn has_failed(&self) -> bool {
        matches!(self.0, State::Failed)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run(making: impl Future<Output = ()> + 'static) {
    pollster::block_on(making);
}

#[cfg(target_arch = "wasm32")]
fn run(making: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(making);
}
