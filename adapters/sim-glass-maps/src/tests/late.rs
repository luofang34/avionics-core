// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a map shows when tiles come late.

use std::{
    collections::HashMap,
    future::poll_fn,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    task::{Poll, Waker},
    thread,
    time::{Duration, Instant},
};

use sim_glass::{MapContent, MapDetail, MapProjection, Rect};
use sim_maplibre::maplibre::io::{
    resource_loader::SharedLoader,
    source_client::{ByteRange, HttpClient, SourceFetchError},
};

use super::{
    FRAMES, Picture, above, finish_frame, frame_of, gpu,
    lifecycle::{HERE, shown_after, windscreen, windscreen_from},
    maps,
    world::{World, mercator},
};
use crate::GlassMaps;

const RECT: Rect = Rect::new(0.0, 0.0, 546.0, 170.0);
/// The place whose heights are refused at first, east of the middle of the map.
const REFUSED: [f64; 2] = [38.95, -75.80];
/// How often each tile with its heights is refused.
const TIMES: u32 = 3;
/// Between two frames.
const FRAME: Duration = Duration::from_millis(50);

/// A server that is too busy for some of its tiles at first.
#[derive(Clone)]
struct Busy {
    world: SharedLoader,
    asked: Arc<Mutex<HashMap<String, u32>>>,
}

/// Whether `url` is of the heights of the place that is refused, at any zoom.
fn is_refused(url: &str) -> bool {
    let numbers = url.split_once("/heights/").map(|(_, tile)| tile);
    let numbers = numbers.map(|tile| tile.trim_end_matches(".png").split('/'));
    let tile: Option<Vec<f64>> = numbers.and_then(|n| n.map(|n| n.parse().ok()).collect());
    tile.is_some_and(|tile| {
        let [x, y] = mercator(REFUSED).map(|part| (part * tile[0].exp2()).floor());
        tile[1..] == [x, y]
    })
}

#[async_trait::async_trait]
impl HttpClient for Busy {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, SourceFetchError> {
        if is_refused(url) {
            let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
            let times = asked.entry(url.to_owned()).or_default();
            *times += 1;
            if *times <= TIMES {
                let busy = std::io::Error::other("busy");
                return Err(SourceFetchError::http_response(url, 503, busy));
            }
        }
        self.world.fetch(url).await
    }

    async fn fetch_range(&self, url: &str, _: ByteRange) -> Result<Vec<u8>, SourceFetchError> {
        Err(SourceFetchError::not_found(url))
    }
}

/// The share of the picture that shows the bare ground colour, darker than any land.
fn bare(maps: &GlassMaps) -> f64 {
    let picture = Picture::of(maps, "above", RECT);
    let places = (0..picture.height).flat_map(|y| (0..picture.width).map(move |x| (x, y)));
    let dark = places.filter(|(x, y)| picture.at(*x, *y).iter().all(|part| *part < 25.0));
    dark.count() as f64 / (picture.width * picture.height) as f64
}

/// A tile that was refused is asked for again after a pause, longer each time, and the engine
/// asks only while it draws. A map nobody moves must fill its hole all the same.
///
/// The engine leaves a server that is too busy alone by the clock on the wall, whatever time the
/// frames tell. So these frames tell that time: thousands could be over before the first pause.
#[test]
fn a_still_map_fills_a_hole_once_its_tiles_can_be_had() {
    let gpu = gpu();
    let world = World {
        name: "busy",
        plain_m: 100.0,
        no_vectors: true,
        ..World::default()
    };
    let busy = Busy {
        world: world.loader(),
        asked: Arc::default(),
    };
    let mut maps = maps(&gpu, SharedLoader::new(busy), world.sources());
    let projection = MapProjection {
        lat_deg: 38.95,
        lon_deg: -75.97,
        zoom: 9.7,
        up_true_deg: 0.0,
        rect: RECT,
    };
    let frame = frame_of(vec![above(RECT, projection, MapDetail::default())]);
    let begun = Instant::now();
    let mut holed = false;
    for _ in 0..FRAMES {
        thread::sleep(FRAME);
        maps.draw(begun.elapsed(), &frame, 1.0)
            .expect("the map draws");
        finish_frame(&gpu, &maps);
        if maps.settled() {
            let bare = bare(&maps);
            holed |= bare > 0.1;
            if holed && bare < 0.01 {
                return;
            }
        }
    }
    panic!("holed {holed}, and {:.2} still bare", bare(&maps));
}

/// A server that has every height at once and keeps those who ask for what stands on the
/// ground waiting.
#[derive(Clone)]
struct Slow {
    world: SharedLoader,
    /// Those who wait, until it answers them all.
    waiting: Arc<Mutex<Option<Vec<Waker>>>>,
}

impl Slow {
    fn answer_all(&self) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.take().into_iter().flatten().for_each(Waker::wake);
    }
}

#[async_trait::async_trait]
impl HttpClient for Slow {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, SourceFetchError> {
        if url.contains("/plan/") {
            poll_fn(|context| {
                let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(waiting) = waiting.as_mut() else {
                    return Poll::Ready(());
                };
                waiting.push(context.waker().clone());
                Poll::Pending
            })
            .await;
        }
        self.world.fetch(url).await
    }

    async fn fetch_range(&self, url: &str, _: ByteRange) -> Result<Vec<u8>, SourceFetchError> {
        Err(SourceFetchError::not_found(url))
    }
}

/// The heights alone do not make the picture whole: water and runways may still be missing.
/// But some of it may never come, and the ground is not kept back for that for ever.
#[test]
fn the_ground_ahead_is_not_whole_for_a_while_when_some_of_it_is_awaited() {
    let gpu = gpu();
    for (name, comes) in [("slow", true), ("stuck", false)] {
        let world = World {
            name,
            plain_m: 100.0,
            ..World::default()
        };
        let slow = Slow {
            world: world.loader(),
            waiting: Arc::new(Mutex::new(Some(Vec::new()))),
        };
        let mut maps = maps(&gpu, SharedLoader::new(slow.clone()), world.sources());
        let (view, mut now) = (windscreen("ahead"), Duration::ZERO);
        let mut shown = |frames| shown_after((&gpu, &mut maps), &mut now, &view, HERE, frames);
        // Twenty seconds.
        assert_eq!(shown(400), None, "{name}");
        if comes {
            slow.answer_all();
        }
        assert!(shown(200).is_some(), "{name}");
    }
}

/// A server that never has what stands on the ground: it is too busy for that.
#[derive(Clone)]
struct Refusing {
    world: SharedLoader,
    refused: Arc<AtomicU32>,
}

#[async_trait::async_trait]
impl HttpClient for Refusing {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, SourceFetchError> {
        if url.contains("/plan/") {
            self.refused.fetch_add(1, Ordering::Relaxed);
            let busy = std::io::Error::other("busy");
            return Err(SourceFetchError::http_response(url, 503, busy));
        }
        self.world.fetch(url).await
    }

    async fn fetch_range(&self, url: &str, _: ByteRange) -> Result<Vec<u8>, SourceFetchError> {
        Err(SourceFetchError::not_found(url))
    }
}

/// What is refused for ever does not have the ground ahead drawn in every frame: the view settles,
/// and stays settled for as long as the picture of a view that stands still is kept.
#[test]
fn a_view_ahead_that_stands_still_settles_while_some_of_it_is_refused() {
    let gpu = gpu();
    let world = World {
        name: "refused",
        plain_m: 100.0,
        ..World::default()
    };
    let refused = Arc::new(AtomicU32::new(0));
    let refusing = Refusing {
        world: world.loader(),
        refused: Arc::clone(&refused),
    };
    let mut maps = maps(&gpu, SharedLoader::new(refusing), world.sources());
    let frame = frame_of(vec![windscreen("ahead")]);
    let begun = Instant::now();
    let mut settled = 0;
    for _ in 0..FRAMES {
        thread::sleep(FRAME);
        maps.draw(begun.elapsed(), &frame, 1.0)
            .expect("the map draws");
        finish_frame(&gpu, &maps);
        settled = if maps.settled() { settled + 1 } else { 0 };
        if settled == 5 {
            assert!(refused.load(Ordering::Relaxed) > 0);
            return;
        }
    }
    panic!("it is still not settled");
}

/// A server with heights of the whole world, but only from afar.
#[derive(Clone)]
struct Coarse {
    world: SharedLoader,
    /// East of this longitude it has them all.
    all_east_of: f64,
}

/// The zoom of its finest tiles of heights. Two heights are four kilometres apart there.
const FROM_AFAR: u8 = 5;

#[async_trait::async_trait]
impl HttpClient for Coarse {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, SourceFetchError> {
        let tile = url.split_once("/heights/").map(|(_, tile)| tile);
        let mut numbers = tile.into_iter().flat_map(|tile| tile.split('/'));
        let mut number = || numbers.next()?.parse::<f64>().ok();
        if let (Some(zoom), Some(x)) = (number(), number()) {
            let east_edge = (x + 1.0) / zoom.exp2() * 360.0 - 180.0;
            if zoom > f64::from(FROM_AFAR) && east_edge <= self.all_east_of {
                return Err(SourceFetchError::not_found(url));
            }
        }
        self.world.fetch(url).await
    }

    async fn fetch_range(&self, url: &str, _: ByteRange) -> Result<Vec<u8>, SourceFetchError> {
        Err(SourceFetchError::not_found(url))
    }
}

/// Where a tile of heights is not found, those of the tiles above it are drawn. Heights
/// kilometres apart leave the hills between them out, and are no ground to fly by.
#[test]
fn heights_from_afar_do_not_make_the_ground_ahead_whole() {
    let gpu = gpu();
    let world = World {
        name: "afar",
        plain_m: 100.0,
        no_vectors: true,
        ..World::default()
    };
    let coarse = Coarse {
        world: world.loader(),
        all_east_of: 180.0,
    };
    let mut maps = maps(&gpu, SharedLoader::new(coarse), world.sources());
    let view = windscreen("ahead");
    let mut now = Duration::ZERO;
    let took = shown_after((&gpu, &mut maps), &mut now, &view, HERE, 400);
    assert_eq!(took, None);
}

/// A turn brings ground into view that is known from afar only. After a moment it counts no
/// more, and it does again when the aircraft has turned back.
#[test]
fn the_ground_ahead_is_lost_in_a_turn_towards_heights_from_afar() {
    let gpu = gpu();
    let world = World {
        name: "half",
        plain_m: 100.0,
        no_vectors: true,
        ..World::default()
    };
    // An edge of the tiles from zoom 7 on, four kilometres to the west.
    let edge = -75.937_5;
    let place = [39.68, edge + 0.05];
    let coarse = Coarse {
        world: world.loader(),
        all_east_of: edge,
    };
    let mut maps = maps(&gpu, SharedLoader::new(coarse), world.sources());
    let mut now = Duration::ZERO;
    let mut shown = |heading_true_deg, frames| {
        let mut view = windscreen_from("ahead", place);
        if let MapContent::Conformal(ahead) = &mut view.content {
            ahead.heading_true_deg = heading_true_deg;
        }
        shown_after((&gpu, &mut maps), &mut now, &view, place, frames)
    };
    assert!(shown(90.0, FRAMES).is_some());
    let lost = (1..=400).find(|frame| {
        let turned = f64::from(*frame) * 3.0;
        shown(90.0 + turned.min(180.0), 1).is_none()
    });
    // Two seconds from the first hole in view.
    assert!(
        lost.is_some_and(|frames| (40..120).contains(&frames)),
        "{lost:?}"
    );
    assert_eq!(shown(270.0, 200), None);
    assert!(shown(90.0, FRAMES).is_some());
}
