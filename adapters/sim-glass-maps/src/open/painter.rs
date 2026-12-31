// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The thread that draws the ground, and what it has in common with the displays.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use sim_glass::{MapView, Rect, TopDownView};

use super::{Credit, OpenTiles, credit::CREDITS, engine::Engine};

/// The displays that one engine draws for.
const DISPLAYS: usize = 2;
/// Between two drawings of a map whose tiles arrive.
const FRAME: Duration = Duration::from_millis(16);
/// When a display is to look again for ground that is being drawn.
const SOON: Duration = Duration::from_millis(100);
/// When a map that no tile is on its way for is drawn once more: the engine puts part of its work
/// off to its next frame without a word.
const ONCE_MORE: Duration = Duration::from_secs(1);
/// When a display is to look again while no engine runs.
const WHILE_DOWN: Duration = Duration::from_secs(1);
/// How long maps are drawn on that no display asks for any more. Longer than any time that a
/// display is told to wait, but for the longest pauses of the engine.
const ASKED_FOR: Duration = Duration::from_secs(40);
/// The first and the longest pause before an engine that failed is started anew.
const RESTART: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(64));
/// How long the program waits at its end for a map that is being drawn.
const END: Duration = Duration::from_secs(2);

/// What a finished picture of the ground shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum GroundView {
    /// A map from above, with its projection and detail.
    TopDown(TopDownView),
    /// The ground ahead, with whether the eye sees whole terrain.
    Conformal { whole: bool },
}

/// A finished picture of the ground.
#[derive(Debug)]
pub(crate) struct Ground {
    pub(crate) id: String,
    /// What it shows, and how it was drawn.
    pub(super) view: GroundView,
    /// What of the screen it covers. For a map from above it reaches past the map on all sides.
    pub(super) rect: Rect,
    /// Its pixels, across and down.
    pub(super) size: [u32; 2],
    /// Its rows, top first, red, green, blue and alpha of each pixel.
    pub(super) rgba: Vec<u8>,
}

/// How far the maps of a display are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Progress {
    /// Tiles are on their way.
    Coming,
    /// Tiles did not come. The engine asks for them again after this time.
    Lacking(Duration),
    /// Everything there is has come, and is drawn.
    Whole,
}

/// What came of drawing the maps of a display.
#[derive(Debug)]
pub(crate) struct Drawn {
    /// The pictures that are new.
    pub(crate) grounds: Vec<Ground>,
    /// The names of the maps that could not be drawn.
    pub(super) failed: Vec<String>,
    pub(crate) progress: Progress,
}

/// The engine is lost, and another has to take its place.
#[derive(Debug, thiserror::Error)]
#[error("the map engine is lost: {0}")]
pub(crate) struct Lost(pub(super) String);

/// What draws the ground, on the thread that it was made on.
pub(crate) trait Draws {
    /// Draws `views` for the display `which`, at `scale` pixels for each of the frame.
    fn draw(&mut self, which: usize, views: &[MapView], scale: f64) -> Result<Drawn, Lost>;
}

/// What a display asks for, and what there is for it.
#[derive(Debug, Default)]
struct Board {
    views: Vec<MapView>,
    scale: f64,
    /// Since when it asks for something that has not been drawn.
    new_since: Option<Instant>,
    /// Whether that is being drawn now, for the first time.
    drawing_new: bool,
    asked_at: Option<Instant>,
    /// When its maps are to be drawn again.
    due: Option<Instant>,
    /// Whether they have been drawn once more after the last tile that was on its way.
    looked_twice: bool,
    grounds: Vec<Arc<Ground>>,
    progress: Option<Progress>,
}

impl Board {
    /// When to draw, if ever.
    fn turn(&self) -> Option<Instant> {
        let asked = self.asked_at.is_some_and(|at| at.elapsed() < ASKED_FOR);
        self.new_since.or(self.due.filter(|_| asked))
    }

    /// Whether there is no picture yet of what the display asks for now.
    const fn is_behind(&self) -> bool {
        self.new_since.is_some() || self.drawing_new
    }

    fn put(&mut self, drawn: Drawn) {
        self.drawing_new = false;
        let Drawn {
            grounds,
            failed,
            progress,
        } = drawn;
        self.grounds.retain(|old| {
            let replaced = grounds.iter().any(|new| new.id == old.id);
            let asked = self.views.iter().any(|view| view.id == old.id);
            asked && !replaced && !failed.contains(&old.id)
        });
        self.grounds.extend(grounds.into_iter().map(Arc::new));
        self.progress = Some(progress);
        let again = match progress {
            Progress::Coming => Some(FRAME),
            Progress::Lacking(pause) if self.looked_twice => Some(pause.max(FRAME)),
            Progress::Lacking(pause) => Some(pause.clamp(FRAME, ONCE_MORE)),
            Progress::Whole => (!self.looked_twice).then_some(ONCE_MORE),
        };
        self.looked_twice = progress != Progress::Coming;
        self.due = again.and_then(|again| Instant::now().checked_add(again));
    }

    /// When the display is to look again, if the ground or what is said of it can be another by
    /// then.
    fn again_after(&self, down: bool) -> Option<Duration> {
        if down {
            return Some(WHILE_DOWN);
        }
        if self.is_behind() || self.progress == Some(Progress::Coming) {
            return Some(SOON);
        }
        let due = self.due?.saturating_duration_since(Instant::now());
        Some(due.saturating_add(SOON))
    }
}

#[derive(Debug, Default)]
struct Table {
    boards: [Board; DISPLAYS],
    closed: bool,
    /// No engine runs.
    down: bool,
}

/// What a display and the thread have in common.
#[derive(Debug, Default)]
struct Shared {
    table: Mutex<Table>,
    bell: Condvar,
}

/// The work that is next.
struct Work {
    which: usize,
    views: Vec<MapView>,
    scale: f64,
}

impl Shared {
    fn table(&self) -> MutexGuard<'_, Table> {
        // Nothing is left half done in it.
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(
        &self,
        table: MutexGuard<'a, Table>,
        time: Option<Duration>,
    ) -> MutexGuard<'a, Table> {
        match time {
            Some(time) => {
                let woken = self.bell.wait_timeout(table, time);
                woken.unwrap_or_else(PoisonError::into_inner).0
            }
            None => self
                .bell
                .wait(table)
                .unwrap_or_else(PoisonError::into_inner),
        }
    }

    /// Waits for the next work. There is none when all displays are gone.
    fn next(&self) -> Option<Work> {
        let mut table = self.table();
        loop {
            if table.closed {
                return None;
            }
            // Who has waited longest is first.
            let boards = table.boards.iter_mut().enumerate();
            let turns = boards.filter_map(|(which, board)| Some((board.turn()?, which, board)));
            let first = turns.min_by_key(|(turn, ..)| *turn);
            let wait = match first {
                Some((turn, which, board)) => {
                    let wait = turn.saturating_duration_since(Instant::now());
                    if wait.is_zero() {
                        board.drawing_new = board.new_since.take().is_some();
                        return Some(Work {
                            which,
                            views: board.views.clone(),
                            scale: board.scale,
                        });
                    }
                    Some(wait)
                }
                None => None,
            };
            table = self.wait(table, wait);
        }
    }

    /// Waits out a pause. Returns whether anybody is still there.
    fn rest(&self, pause: Duration) -> bool {
        let begun = Instant::now();
        let mut table = self.table();
        while !table.closed {
            let left = pause.saturating_sub(begun.elapsed());
            if left.is_zero() {
                return true;
            }
            table = self.wait(table, Some(left));
        }
        false
    }
}

/// Draws for `shared` until all displays are gone, with what `make` makes, and tells `ready` when
/// the first one is made or cannot be.
fn draw_on<D: Draws>(
    shared: &Shared,
    mut make: impl FnMut() -> Result<D, Lost>,
    ready: &mpsc::Sender<()>,
) {
    let mut pause = RESTART.0;
    loop {
        // The library of the graphics device panics when the device is lost in the middle of a
        // picture. What it leaves is dropped then, and nobody looks at it.
        let made = catch_unwind(AssertUnwindSafe(&mut make));
        let made = made.unwrap_or_else(|_| Err(Lost("it panicked when it was made".to_owned())));
        shared.table().down = made.is_err();
        ready.send(()).ok();
        let lost = match made {
            Ok(mut drawer) => {
                let lost = draw_until_lost(shared, &mut drawer, &mut pause);
                // Before the engine goes: that can take its time, and panic as well.
                shared.table().down = lost.is_some();
                if catch_unwind(AssertUnwindSafe(move || drop(drawer))).is_err() {
                    tracing::warn!("the map engine panicked when it was given up");
                }
                match lost {
                    Some(lost) => lost,
                    None => return,
                }
            }
            Err(lost) => lost,
        };
        tracing::warn!(error = %lost, ?pause, "the ground of the maps is not drawn now");
        shared.table().down = true;
        if !shared.rest(pause) {
            return;
        }
        pause = pause.saturating_mul(2).min(RESTART.1);
    }
}

/// Draws until the engine is lost, or all displays are gone.
fn draw_until_lost(shared: &Shared, drawer: &mut impl Draws, pause: &mut Duration) -> Option<Lost> {
    while let Some(Work {
        which,
        views,
        scale,
    }) = shared.next()
    {
        let drawn = catch_unwind(AssertUnwindSafe(|| drawer.draw(which, &views, scale)));
        let lost = match drawn {
            Ok(Ok(drawn)) => {
                *pause = RESTART.0;
                if let Some(board) = shared.table().boards.get_mut(which) {
                    board.put(drawn);
                }
                continue;
            }
            Ok(Err(lost)) => lost,
            Err(_) => Lost("it panicked while it drew".to_owned()),
        };
        if let Some(board) = shared.table().boards.get_mut(which) {
            board.drawing_new = false;
            board.new_since.get_or_insert_with(Instant::now);
        }
        return Some(lost);
    }
    None
}

/// Ends the thread when the last display is gone.
#[derive(Debug)]
struct Ending {
    shared: Arc<Shared>,
    ended: Mutex<mpsc::Receiver<()>>,
}

impl Drop for Ending {
    fn drop(&mut self) {
        self.shared.table().closed = true;
        self.shared.bell.notify_all();
        let ended = self.ended.get_mut().unwrap_or_else(PoisonError::into_inner);
        if ended.recv_timeout(END) == Err(mpsc::RecvTimeoutError::Timeout) {
            tracing::warn!("a map is still being drawn at the end");
        }
    }
}

/// The ground for the maps of one display.
///
/// It is drawn on a thread and a graphics device of its own, so that neither its time nor its
/// faults come to the display. When the engine is lost, another is started after a pause.
#[derive(Debug, Clone)]
pub struct OpenGround {
    work: Option<(Arc<Ending>, usize)>,
}

impl OpenGround {
    /// The ground for two displays, from one engine that asks once for what both need.
    ///
    /// Waits until the engine has drawn for the first time or has failed, so it is for the time
    /// before a flight. It takes a second or more.
    #[must_use]
    pub fn both_blocking(tiles: OpenTiles) -> [Self; DISPLAYS] {
        let supply = tiles.supply();
        Self::drawn_by_blocking(move || Engine::new_blocking(supply.clone()))
    }

    /// No ground: no server is asked and no engine is started, and maps have black below their
    /// symbols.
    #[must_use]
    pub const fn none() -> Self {
        Self { work: None }
    }

    /// The credits that a deck shows on the page it begins with, legibly and for at least five
    /// seconds. There are none without ground.
    #[must_use]
    pub const fn credits(&self) -> &'static [Credit] {
        if self.work.is_some() { &CREDITS } else { &[] }
    }

    /// The ground that what `make` makes draws.
    pub(crate) fn drawn_by_blocking<D: Draws + 'static>(
        make: impl FnMut() -> Result<D, Lost> + Send + 'static,
    ) -> [Self; DISPLAYS] {
        let shared = Arc::new(Shared::default());
        let (ready, made) = mpsc::channel();
        let (end, ended) = mpsc::channel();
        let drawn = Arc::clone(&shared);
        let began = thread::Builder::new()
            .name("open-ground".to_owned())
            .spawn(move || {
                draw_on(&drawn, make, &ready);
                end.send(()).ok();
            });
        if let Err(error) = began {
            tracing::warn!(error = %error, "no thread for the ground of the maps");
            return [(); DISPLAYS].map(|()| Self::none());
        }
        // If the thread is gone, there is nothing to wait for.
        made.recv().ok();
        let ended = Mutex::new(ended);
        let ending = Arc::new(Ending { shared, ended });
        std::array::from_fn(|which| Self {
            work: Some((Arc::clone(&ending), which)),
        })
    }

    fn with_board<T>(&self, look: impl FnOnce(&mut Board, bool) -> T) -> Option<T> {
        let (ending, which) = self.work.as_ref()?;
        let mut table = ending.shared.table();
        let down = table.down;
        let seen = look(table.boards.get_mut(*which)?, down);
        drop(table);
        ending.shared.bell.notify_all();
        Some(seen)
    }

    /// Asks for the ground of `views`, and returns at once what there is.
    pub(super) fn ask(&self, views: &[MapView], scale: f64) -> Finished {
        let finished = self.with_board(|board, down| {
            let now = Instant::now();
            board.asked_at = Some(now);
            if board.views != views || board.scale != scale {
                board.views = views.to_vec();
                board.scale = scale;
                board.looked_twice = false;
                board.new_since.get_or_insert(now);
            }
            Finished {
                grounds: board.grounds.clone(),
                progress: if board.is_behind() && !down {
                    Some(Progress::Coming)
                } else {
                    board.progress.filter(|_| !down)
                },
                again_after: board.again_after(down),
            }
        });
        finished.unwrap_or_default()
    }
}

/// What there is for a display.
#[derive(Debug, Default)]
pub(super) struct Finished {
    pub(super) grounds: Vec<Arc<Ground>>,
    /// How far the engine is. It says nothing before its first picture and while it is lost.
    pub(super) progress: Option<Progress>,
    /// When there can be more.
    pub(super) again_after: Option<Duration>,
}

#[cfg(test)]
pub(super) mod tests;
