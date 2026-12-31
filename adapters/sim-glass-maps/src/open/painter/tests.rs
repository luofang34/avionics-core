// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The thread draws beside the displays, and no display waits for it.

use std::{
    sync::atomic::{AtomicUsize, Ordering},
    thread::ThreadId,
};

use sim_glass::{MapContent, MapDetail, MapProjection};

use super::*;

/// Longest that a thread may take on a machine that has much else to do.
const PATIENCE: Duration = Duration::from_secs(20);
/// Far less than a picture may take, and far more than a look at what is finished.
const AT_ONCE: Duration = Duration::from_millis(500);

/// An engine that does what a test says.
pub(in crate::open) struct Fake<F>(pub(in crate::open) F);

impl<F> Draws for Fake<F>
where
    F: FnMut(usize, &[MapView]) -> Result<Drawn, Lost>,
{
    fn draw(&mut self, which: usize, views: &[MapView], _: f64) -> Result<Drawn, Lost> {
        self.0(which, views)
    }
}

fn map(lat_deg: f64) -> MapView {
    let rect = Rect::new(0.0, 0.0, 8.0, 8.0);
    MapView {
        id: "map".to_owned(),
        rect,
        content: MapContent::TopDown(TopDownView {
            projection: MapProjection {
                lat_deg,
                lon_deg: 0.0,
                zoom: 9.0,
                up_true_deg: 0.0,
                rect,
            },
            detail: MapDetail::default(),
        }),
    }
}

/// Black ground for every one of `views`.
fn drawn(views: &[MapView], progress: Progress) -> Drawn {
    let grounds = views.iter().filter_map(|view| {
        let view_kind = match view.content {
            MapContent::TopDown(content) => GroundView::TopDown(content),
            MapContent::Conformal(_) => GroundView::Conformal { whole: true },
            MapContent::Chart(_) => return None,
        };
        Some(Ground {
            id: view.id.clone(),
            view: view_kind,
            rect: view.rect,
            size: [8, 8],
            rgba: vec![0; 256],
        })
    });
    Drawn {
        grounds: grounds.collect(),
        failed: Vec::new(),
        progress,
    }
}

/// The latitude that the ground there is was drawn for.
fn latitude(finished: &Finished) -> Option<f64> {
    let ground = finished.grounds.first()?;
    match ground.view {
        GroundView::TopDown(view) => Some(view.projection.lat_deg),
        GroundView::Conformal { .. } => None,
    }
}

pub(in crate::open) fn until(what: &str, mut done: impl FnMut() -> bool) {
    let begun = Instant::now();
    while !done() {
        assert!(begun.elapsed() < PATIENCE, "gave up waiting: {what}");
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_map_that_is_held_up_holds_up_no_display() {
    let (go_on, held) = mpsc::channel::<()>();
    let mut held = Some(held);
    let [ground, _other] = OpenGround::drawn_by_blocking(move || {
        let held = held.take().expect("made once");
        Ok(Fake(move |_, views: &[MapView]| {
            held.recv()
                .map_err(|_| Lost("the test is over".to_owned()))?;
            Ok(drawn(views, Progress::Whole))
        }))
    });
    let begun = Instant::now();
    for step in 0..100 {
        let finished = ground.ask(&[map(f64::from(step))], 1.0);
        assert!(finished.grounds.is_empty());
        assert!(finished.again_after.is_some(), "there is ground to come");
    }
    assert!(begun.elapsed() < AT_ONCE, "{:?}", begun.elapsed());
    // The first picture is of what was asked for when it began, and says so.
    go_on.send(()).expect("the engine waits");
    until("a first picture", || {
        latitude(&ground.ask(&[map(99.0)], 1.0)).is_some()
    });
    // The next one is of the last thing asked, and not of what came between.
    go_on.send(()).expect("the engine waits");
    until("the picture of now", || {
        latitude(&ground.ask(&[map(99.0)], 1.0)) == Some(99.0)
    });
}

#[test]
fn a_display_that_stands_still_looks_again_for_ground_that_is_being_drawn() {
    let (go_on, held) = mpsc::channel::<()>();
    let (begins, began) = mpsc::channel::<()>();
    let mut ends = Some((held, begins));
    let [ground, _other] = OpenGround::drawn_by_blocking(move || {
        let (held, begins) = ends.take().expect("made once");
        Ok(Fake(move |_, views: &[MapView]| {
            begins.send(()).ok();
            held.recv()
                .map_err(|_| Lost("the test is over".to_owned()))?;
            Ok(drawn(views, Progress::Whole))
        }))
    });
    // The same map is asked for before it is drawn, and while it is.
    ground.ask(&[map(1.0)], 1.0);
    began.recv_timeout(PATIENCE).expect("it is being drawn");
    let finished = ground.ask(&[map(1.0)], 1.0);
    assert_eq!(finished.again_after, Some(SOON));
    assert_eq!(finished.progress, Some(Progress::Coming));
    // It is whole, and drawn once more. Another place is nothing of that.
    go_on.send(()).expect("the engine waits");
    began.recv_timeout(PATIENCE).expect("it is drawn once more");
    go_on.send(()).expect("the engine waits");
    until("nothing more to come", || {
        ground.ask(&[map(1.0)], 1.0).again_after.is_none()
    });
    ground.ask(&[map(2.0)], 1.0);
    began.recv_timeout(PATIENCE).expect("it is being drawn");
    let finished = ground.ask(&[map(2.0)], 1.0);
    assert_eq!(finished.again_after, Some(SOON));
    assert_eq!(finished.progress, Some(Progress::Coming), "not whole yet");
}

/// Ground whose engine says `progress`, and how often it has drawn.
fn counted(progress: Progress) -> (OpenGround, Arc<AtomicUsize>) {
    let times = Arc::new(AtomicUsize::new(0));
    let counts = Arc::clone(&times);
    let [ground, _other] = OpenGround::drawn_by_blocking(move || {
        let counts = Arc::clone(&counts);
        Ok(Fake(move |_, views: &[MapView]| {
            counts.fetch_add(1, Ordering::SeqCst);
            Ok(drawn(views, progress))
        }))
    });
    (ground, times)
}

#[test]
fn a_map_whose_tiles_arrive_is_drawn_on_without_being_asked() {
    let (ground, times) = counted(Progress::Coming);
    ground.ask(&[map(1.0)], 1.0);
    until("more pictures", || times.load(Ordering::SeqCst) >= 5);
    let finished = ground.ask(&[map(1.0)], 1.0);
    assert_eq!(finished.progress, Some(Progress::Coming));
    assert_eq!(finished.again_after, Some(SOON));
}

#[test]
fn a_whole_map_is_drawn_once_more_and_then_stands() {
    let (ground, times) = counted(Progress::Whole);
    ground.ask(&[map(1.0)], 1.0);
    until("two pictures", || times.load(Ordering::SeqCst) == 2);
    until("nothing more to come", || {
        ground.ask(&[map(1.0)], 1.0).again_after.is_none()
    });
    thread::sleep(ONCE_MORE + AT_ONCE);
    assert_eq!(times.load(Ordering::SeqCst), 2);
    ground.ask(&[map(2.0)], 1.0);
    until("a picture of another place", || {
        times.load(Ordering::SeqCst) == 3
    });
}

#[test]
fn the_engine_says_when_it_asks_again_for_what_it_lacks() {
    let pause = Duration::from_millis(2_500);
    let (ground, times) = counted(Progress::Lacking(pause));
    let begun = Instant::now();
    ground.ask(&[map(1.0)], 1.0);
    until("what came of it", || {
        ground.ask(&[map(1.0)], 1.0).progress == Some(Progress::Lacking(pause))
    });
    let again = ground.ask(&[map(1.0)], 1.0).again_after;
    let again = again.expect("the display looks again");
    // The engine may have put something off, so the first look is not after the whole pause.
    assert!(again <= ONCE_MORE + SOON, "{again:?}");
    until("a second picture", || times.load(Ordering::SeqCst) == 2);
    assert!(begun.elapsed() < pause, "{:?}", begun.elapsed());
    let second = Instant::now();
    until("a third picture", || times.load(Ordering::SeqCst) == 3);
    let between = second.elapsed();
    assert!(between + AT_ONCE >= pause, "{between:?}");
}

/// An engine that is lost by `lose` at its first map makes room for another, which draws that map
/// without being asked again.
fn comes_back(lose: fn() -> Result<Drawn, Lost>) {
    let made = Arc::new(AtomicUsize::new(0));
    let counts = Arc::clone(&made);
    let [ground, _other] = OpenGround::drawn_by_blocking(move || {
        let number = counts.fetch_add(1, Ordering::SeqCst);
        Ok(Fake(move |_, views: &[MapView]| match number {
            0 => lose(),
            _ => Ok(drawn(views, Progress::Whole)),
        }))
    });
    ground.ask(&[map(1.0)], 1.0);
    until("a second engine", || made.load(Ordering::SeqCst) == 2);
    until("its ground", || {
        latitude(&ground.ask(&[map(1.0)], 1.0)) == Some(1.0)
    });
}

#[test]
fn a_lost_engine_makes_room_for_another() {
    comes_back(|| Err(Lost("the device is gone".to_owned())));
}

#[test]
fn an_engine_that_panics_makes_room_for_another() {
    comes_back(|| panic!("the device is gone"));
}

/// An engine that is lost at its first map, and panics when it is given up.
struct Brittle(usize);

impl Draws for Brittle {
    fn draw(&mut self, _: usize, views: &[MapView], _: f64) -> Result<Drawn, Lost> {
        match self.0 {
            0 => Err(Lost("the device is gone".to_owned())),
            _ => Ok(drawn(views, Progress::Whole)),
        }
    }
}

impl Drop for Brittle {
    fn drop(&mut self) {
        assert!(self.0 > 0, "nothing can be given back to a lost device");
    }
}

#[test]
fn an_engine_that_panics_when_it_goes_makes_room_for_another() {
    let mut made = 0..;
    let [ground, _other] = OpenGround::drawn_by_blocking(move || {
        let number = made.next();
        Ok(Brittle(number.expect("there is no end of them")))
    });
    ground.ask(&[map(1.0)], 1.0);
    until("ground from another engine", || {
        latitude(&ground.ask(&[map(1.0)], 1.0)) == Some(1.0)
    });
}

#[test]
fn a_display_that_stands_still_looks_again_while_no_engine_runs() {
    let (lose, lost) = mpsc::channel::<()>();
    let mut lost = Some(lost);
    let [ground, other] = OpenGround::drawn_by_blocking(move || {
        let lost = lost.take();
        Ok(Fake(move |which, views: &[MapView]| {
            if let (1, Some(lost)) = (which, &lost) {
                lost.recv().ok();
                return Err(Lost("the device is gone".to_owned()));
            }
            Ok(drawn(views, Progress::Whole))
        }))
    });
    ground.ask(&[map(1.0)], 1.0);
    until("nothing more to come", || {
        ground.ask(&[map(1.0)], 1.0).again_after.is_none()
    });
    // The engine is lost over the map of the other display.
    other.ask(&[map(2.0)], 1.0);
    lose.send(()).expect("the engine waits");
    until("the loss", || {
        let finished = ground.ask(&[map(1.0)], 1.0);
        assert!(finished.progress.is_some() || finished.again_after.is_some());
        finished.progress.is_none()
    });
    until("the return", || {
        let finished = ground.ask(&[map(1.0)], 1.0);
        finished.progress == Some(Progress::Whole) && finished.again_after.is_none()
    });
}

type Nothing = fn(usize, &[MapView]) -> Result<Drawn, Lost>;

#[test]
fn an_engine_that_cannot_be_made_leaves_displays_without_ground() {
    let [ground, _other] =
        OpenGround::drawn_by_blocking(|| Err::<Fake<Nothing>, _>(Lost("no device".to_owned())));
    let finished = ground.ask(&[map(1.0)], 1.0);
    assert!(finished.grounds.is_empty());
    assert_eq!(finished.progress, None);
}

#[test]
fn one_engine_draws_for_both_displays() {
    let made = Arc::new(AtomicUsize::new(0));
    let threads = Arc::new(Mutex::new(Vec::<(usize, ThreadId)>::new()));
    let (counts, notes) = (Arc::clone(&made), Arc::clone(&threads));
    let grounds = OpenGround::drawn_by_blocking(move || {
        counts.fetch_add(1, Ordering::SeqCst);
        let notes = Arc::clone(&notes);
        Ok(Fake(move |which, views: &[MapView]| {
            let mut notes = notes.lock().expect("no panic");
            notes.push((which, thread::current().id()));
            Ok(drawn(views, Progress::Coming))
        }))
    });
    // The maps of both have the same name, and each display has its own.
    for (ground, lat) in grounds.iter().zip([10.0, 20.0]) {
        ground.ask(&[map(lat)], 1.0);
    }
    for (ground, lat) in grounds.iter().zip([10.0, 20.0]) {
        until("ground", || {
            latitude(&ground.ask(&[map(lat)], 1.0)) == Some(lat)
        });
    }
    // Both go on, though neither ever has all its tiles.
    let turns = |which| {
        let threads = threads.lock().expect("no panic");
        threads.iter().filter(|(of, _)| *of == which).count()
    };
    until("turns of both", || turns(0) > 5 && turns(1) > 5);
    assert_eq!(made.load(Ordering::SeqCst), 1);
    let threads = threads.lock().expect("no panic");
    assert!(threads.iter().all(|(_, thread)| *thread == threads[0].1));
    assert_ne!(threads[0].1, thread::current().id());
}

/// Counts that it is gone.
struct Guard(Arc<AtomicUsize>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn a_map_that_fails_takes_its_old_ground_with_it() {
    let (go_on, held) = mpsc::channel::<()>();
    let mut held = Some(held);
    let [ground, _other] = OpenGround::drawn_by_blocking(move || {
        let held = held.take().expect("made once");
        let mut has_drawn = false;
        Ok(Fake(move |_, views: &[MapView]| {
            if !std::mem::replace(&mut has_drawn, true) {
                return Ok(drawn(views, Progress::Coming));
            }
            held.recv()
                .map_err(|_| Lost("the test is over".to_owned()))?;
            // Neither has new ground: one could not be drawn, the other is not ready.
            Ok(Drawn {
                grounds: Vec::new(),
                failed: vec!["map".to_owned()],
                progress: Progress::Coming,
            })
        }))
    });
    let views = [
        map(1.0),
        MapView {
            id: "other".to_owned(),
            ..map(2.0)
        },
    ];
    let there = || {
        let grounds = ground.ask(&views, 1.0).grounds;
        grounds.iter().map(|ground| ground.id.clone()).collect()
    };
    let is_there = |ids: &[&str]| {
        let there: Vec<String> = there();
        there == ids
    };
    until("ground for both", || is_there(&["map", "other"]));
    go_on.send(()).expect("the engine waits");
    until("the end of the old ground", || is_there(&["other"]));
}

#[test]
fn the_engine_is_gone_with_the_last_display() {
    let gone = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&gone);
    let [left, right] = OpenGround::drawn_by_blocking(move || {
        let guard = Guard(Arc::clone(&count));
        Ok(Fake(move |_, views: &[MapView]| {
            let _held = &guard;
            Ok(drawn(views, Progress::Coming))
        }))
    });
    left.ask(&[map(1.0)], 1.0);
    drop(left);
    assert_eq!(gone.load(Ordering::SeqCst), 0);
    drop(right);
    assert_eq!(gone.load(Ordering::SeqCst), 1);
}

#[test]
fn without_ground_there_is_nothing_to_wait_for_and_nobody_to_credit() {
    let ground = OpenGround::none();
    let finished = ground.ask(&[map(1.0)], 1.0);
    assert!(finished.grounds.is_empty());
    assert_eq!(finished.again_after, None);
    assert!(ground.credits().is_empty());
    let (ground, _) = counted(Progress::Whole);
    assert_eq!(ground.credits(), CREDITS);
}
