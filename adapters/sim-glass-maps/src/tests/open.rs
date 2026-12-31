// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The maps of open data with the engine, over a tile server in memory. None of these tests asks
//! a server of the network.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use sim_glass::{Faces, MapDetail, MapProjection, MapView, Point, Rect, UnitFrame, pt};
use sim_maplibre::maplibre::io::{
    resource_loader::SharedLoader,
    source_client::{HttpClient, SourceFetchError},
};
use sim_render::HeadlessGpu;

use super::{
    above, engine, finish_frame, frame_of,
    from_above::{colour, nothing_but},
    gpu,
    world::{World, mercator},
};
use crate::{
    Corner, CreditPlace, GlassMaps, GroundState, OpenGround, OpenMapCamera, OpenPicture, OpenTiles,
    TilesInMemory,
    open::{Drawn, Draws, Engine, Progress, Shares, Supply},
    palette,
};

mod conformal;
mod date_line;
mod refined;
mod signs;

const RECT: Rect = Rect::new(0.0, 0.0, 400.0, 300.0);
const SIZE: [u32; 2] = [1280, 800];
/// Longest that ground may take, with the engine's pauses and on a processor.
const PATIENCE: Duration = Duration::from_secs(120);
const PLACE: CreditPlace<'_> = CreditPlace {
    id: "above",
    seen: RECT,
    corner: Corner::LowerLeft,
};
const LAKE: [f64; 2] = [39.695, -75.585];

/// A server that can be cut off.
#[derive(Clone)]
struct Line {
    world: SharedLoader,
    cut: Arc<AtomicBool>,
    /// While it is cut off, it still brings all but the tiles of the plan with this place.
    but_for: Option<[f64; 2]>,
    /// While it is cut off, all it brings is a description that cannot be read.
    is_torn: bool,
    /// The description names another server for the tiles.
    leads_away: bool,
    /// How often each address was asked for.
    asked: Arc<Mutex<BTreeMap<String, usize>>>,
}

/// Whether `url` is a tile of the plan with `place` on it, at any zoom.
fn is_plan_of(url: &str, place: [f64; 2]) -> bool {
    let tile = url.split_once("/plan/").map(|(_, tile)| tile);
    let numbers = tile.map(|tile| tile.trim_end_matches(".pbf").split('/'));
    let tile: Option<Vec<f64>> = numbers.and_then(|n| n.map(|n| n.parse().ok()).collect());
    tile.is_some_and(|tile| {
        let [x, y] = mercator(place).map(|part| (part * tile[0].exp2()).floor());
        tile[1..] == [x, y]
    })
}

impl Line {
    fn note(&self, url: &str) {
        let mut asked = self.asked.lock().expect("no panic");
        *asked.entry(url.to_owned()).or_default() += 1;
    }
}

#[async_trait::async_trait]
impl HttpClient for Line {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, SourceFetchError> {
        self.note(url);
        let is_kept = self.but_for.is_none_or(|place| is_plan_of(url, place));
        let is_cut = self.cut.load(Ordering::SeqCst);
        if is_cut && self.is_torn && url.ends_with("/plan") {
            return Ok(b"{\"tilejson\":".to_vec());
        }
        if is_cut && is_kept {
            let no_net = std::io::Error::other("no network");
            return Err(SourceFetchError::temporary(no_net));
        }
        if self.leads_away && url.ends_with("/plan") {
            let away = br#"{"tilejson":"3.0.0","tiles":["https://away.test/{z}/{x}/{y}.pbf"]}"#;
            return Ok(away.to_vec());
        }
        self.world.fetch(url).await
    }
}

fn looks() -> MapProjection {
    MapProjection {
        lat_deg: 39.68,
        lon_deg: -75.61,
        zoom: 10.6,
        up_true_deg: 57.0,
        rect: RECT,
    }
}

/// A place in each corner of the map, as near to it as the credit leaves free. The first is in the
/// upper left one.
fn corners() -> impl Iterator<Item = [f64; 2]> {
    let (left, right) = (RECT.x + 12.0, RECT.right() - 12.0);
    let (top, low) = (RECT.y + 12.0, RECT.bottom() - 12.0);
    let places = [(left, top), (right, top), (right, low), (left, low - 50.0)];
    places.into_iter().map(|(x, y)| looks().unproject(pt(x, y)))
}

/// Places all over the map, and past it.
fn hills() -> impl Iterator<Item = [f64; 2]> {
    let steps = || (-6..=6).map(|step| f64::from(step) * 0.03);
    steps().flat_map(move |north| steps().map(move |east| [39.68 + north, -75.61 + east]))
}

/// A world with hills and one lake whose server is named `name`, and the line to it.
fn lake_world(name: &'static str, is_cut: bool) -> (World, Line) {
    let world = World {
        name,
        zoom: looks().zoom,
        ponds: corners().chain([LAKE]).collect(),
        hills: hills().collect(),
        ..World::default()
    };
    let line = Line {
        world: world.loader(),
        cut: Arc::new(AtomicBool::new(is_cut)),
        but_for: None,
        is_torn: false,
        leads_away: false,
        asked: Arc::default(),
    };
    (world, line)
}

/// Ground from a server named `name` with one lake, if it is one of `servers`.
fn ground(
    name: &'static str,
    servers: &'static [&'static str],
    is_cut: bool,
) -> (OpenGround, Line) {
    let (world, line) = lake_world(name, is_cut);
    (ground_over(&line, servers, &world), line)
}

fn ground_over(line: &Line, servers: &'static [&'static str], world: &World) -> OpenGround {
    let supply = Supply::of(line.clone(), servers, world.sources(), None);
    let [ground, _other] =
        OpenGround::drawn_by_blocking(move || Engine::new_blocking(supply.clone()));
    ground
}

/// Pictures of one map until `done` with one, as the screen of a parked aircraft takes them: only
/// when the camera says that another one is worth it.
fn pictures_until(
    ground: OpenGround,
    detail: MapDetail,
    done: impl Fn(&OpenPicture, Duration) -> bool,
) -> OpenPicture {
    let gpu = gpu();
    let faces = Faces::load().expect("the faces read");
    let camera = OpenMapCamera::new(&gpu.device, faces, SIZE, ground);
    let mut camera = pollster::block_on(camera).expect("a camera");
    let frame = frame_of(vec![above(RECT, looks(), detail)]);
    let begun = Instant::now();
    loop {
        let picture = camera
            .picture_blocking((&gpu.device, &gpu.queue), &frame, &[PLACE])
            .expect("a picture");
        if done(&picture, begun.elapsed()) {
            return picture;
        }
        assert!(begun.elapsed() < PATIENCE, "{:?}", picture.grounds);
        let again = picture.again_after;
        thread::sleep(again.expect("another picture is worth it until then"));
    }
}

/// Whether there is water at `place`, and none beside it towards the middle of the map.
fn is_lake(picture: &OpenPicture, place: [f64; 2]) -> bool {
    let there = looks().project(place[0], place[1]);
    let water = colour(palette::WATER);
    let is_water = |at: Point| {
        let start = (at.y as usize * SIZE[0] as usize + at.x as usize) * 4;
        let rgba = &picture.picture.rgba()[start..start + 3];
        let mut pairs = rgba.iter().zip(water);
        pairs.all(|(a, b)| (f64::from(*a) - b).abs() < 6.0)
    };
    let inwards = 30.0_f32.copysign(RECT.centre().x - there.x);
    is_water(there) && !is_water(pt(there.x + inwards, there.y))
}

fn shows_the_lake(picture: &OpenPicture) -> bool {
    is_lake(picture, LAKE)
}

/// Which corners show their lake.
fn lakes_in_corners(picture: &OpenPicture) -> Vec<bool> {
    corners().map(|place| is_lake(picture, place)).collect()
}

#[test]
fn a_lake_lies_where_the_frame_puts_it() {
    let (ground, _) = ground("open0", &["https://open0.test/"], false);
    let whole = |picture: &OpenPicture, _| picture.grounds[0].1 == GroundState::Whole;
    let picture = pictures_until(ground, nothing_but(true, false), whole);
    assert!(shows_the_lake(&picture));
    assert_eq!(lakes_in_corners(&picture), [true; 4]);
}

#[test]
fn a_map_without_the_tiles_of_one_corner_is_not_whole() {
    let (world, mut line) = lake_world("open5", true);
    line.but_for = corners().next();
    let ground = ground_over(&line, &["https://open5.test/"], &world);
    let detail = nothing_but(true, false);
    // Another corner can be on the same tile, and lack its lake as well.
    let a_while = |picture: &OpenPicture, begun| {
        assert_ne!(picture.grounds[0].1, GroundState::Whole, "after {begun:?}");
        let is_lacking = picture.grounds[0].1 == GroundState::Lacking;
        is_lacking && !lakes_in_corners(picture)[0] && begun > Duration::from_secs(4)
    };
    pictures_until(ground.clone(), detail, a_while);
    line.cut.store(false, Ordering::SeqCst);
    let whole = |picture: &OpenPicture, _| picture.grounds[0].1 == GroundState::Whole;
    let picture = pictures_until(ground, detail, whole);
    assert_eq!(lakes_in_corners(&picture), [true; 4]);
}

/// The colours of the tops of the hills that are well within the map, and not below the credit.
fn tops(picture: &OpenPicture) -> Vec<[u8; 3]> {
    let looks = looks();
    let places = hills().map(|[lat, lon]| looks.project(lat, lon));
    let clear = places.filter(|at| RECT.inset(20.0).contains(*at) && at.y < RECT.bottom() - 50.0);
    let colour = |at: Point| {
        let start = (at.y as usize * SIZE[0] as usize + at.x as usize) * 4;
        let rgba = picture.picture.rgba();
        [rgba[start], rgba[start + 1], rgba[start + 2]]
    };
    clear.map(colour).collect()
}

/// The engine draws the ground of a coarse tile first, and that of a fine one some frames after it
/// has come.
#[test]
fn a_map_that_is_called_whole_has_nothing_coarse_left() {
    let (ground, _) = ground("open4", &["https://open4.test/"], false);
    let whole = |picture: &OpenPicture, _| picture.grounds[0].1 == GroundState::Whole;
    let picture = pictures_until(ground, nothing_but(false, true), whole);
    let tops = tops(&picture);
    assert!(tops.len() > 10, "{tops:?}");
    let alike = |top: &[u8; 3]| top.iter().zip(tops[0]).all(|(a, b)| a.abs_diff(b) < 12);
    assert!(tops.iter().all(alike), "{tops:?}");
}

#[test]
fn a_map_without_a_network_says_so_and_comes_when_there_is_one() {
    let (ground, line) = ground("open1", &["https://open1.test/"], true);
    let lacking = |picture: &OpenPicture, _| {
        // There is no hurry then.
        let waits = picture.again_after > Some(Duration::from_millis(500));
        picture.grounds[0].1 == GroundState::Lacking && waits
    };
    let picture = pictures_until(ground.clone(), nothing_but(true, false), lacking);
    assert!(!shows_the_lake(&picture));
    assert!(!line.asked.lock().expect("no panic").is_empty());
    line.cut.store(false, Ordering::SeqCst);
    pictures_until(ground, nothing_but(true, false), |picture, _| {
        shows_the_lake(picture)
    });
}

#[test]
fn a_description_that_cannot_be_read_is_not_waited_for() {
    let (world, mut line) = lake_world("open6", true);
    line.is_torn = true;
    let ground = ground_over(&line, &["https://open6.test/"], &world);
    let detail = nothing_but(true, false);
    let lacking = |picture: &OpenPicture, _| picture.grounds[0].1 == GroundState::Lacking;
    pictures_until(ground.clone(), detail, lacking);
    line.cut.store(false, Ordering::SeqCst);
    pictures_until(ground, detail, |picture, _| shows_the_lake(picture));
}

#[test]
fn a_map_is_not_whole_when_its_description_leads_to_another_server() {
    let (world, mut line) = lake_world("open9", false);
    line.leads_away = true;
    let ground = ground_over(&line, &["https://open9.test/"], &world);
    let a_while = |picture: &OpenPicture, begun| {
        assert_ne!(picture.grounds[0].1, GroundState::Whole, "after {begun:?}");
        picture.grounds[0].1 == GroundState::Lacking && begun > Duration::from_secs(4)
    };
    pictures_until(ground, nothing_but(true, false), a_while);
    let asked = line.asked.lock().expect("no panic");
    let is_ours = |url: &String| url.starts_with("https://open9.test/");
    assert!(asked.keys().all(is_ours), "{asked:?}");
}

/// What the tests of a deck do: tiles at hand, by the interfaces that everybody has.
#[test]
fn tiles_in_memory_make_a_whole_map() {
    const ZOOM: u32 = 10;
    let (world, _) = lake_world("open10", false);
    let loader = world.loader();
    let middle = mercator([looks().lat_deg, looks().lon_deg]);
    let [column, row] = middle.map(|part| (part * f64::from(ZOOM).exp2()) as u32);
    let mut tiles = TilesInMemory::new();
    for (x, y) in (0..7).flat_map(|x| (0..7).map(move |y| (column + x - 3, row + y - 3))) {
        let get = |url: String| pollster::block_on(loader.fetch(&url)).expect("a tile");
        let heights = get(format!("https://open10.test/heights/{ZOOM}/{x}/{y}.png"));
        let plan = get(format!("https://open10.test/plan/{ZOOM}/{x}/{y}.pbf"));
        tiles = tiles.with_heights([ZOOM, x, y], heights);
        tiles = tiles.with_plan([ZOOM, x, y], plan);
    }
    let [ground, _other] = OpenGround::both_blocking(OpenTiles::from_memory(tiles));
    let whole = |picture: &OpenPicture, _| picture.grounds[0].1 == GroundState::Whole;
    let picture = pictures_until(ground, nothing_but(true, false), whole);
    assert_eq!(lakes_in_corners(&picture), [true; 4]);
}

/// An engine over a world whose server is named `name`, its server and its maps `views` whole.
fn drawn_whole(name: &'static str, servers: &'static [&'static str], views: &[MapView]) -> Engine {
    let (world, line) = lake_world(name, false);
    let supply = Supply::of(line, servers, world.sources(), None);
    let mut engine = Engine::new_blocking(supply).expect("an engine");
    let begun = Instant::now();
    while engine.draw(0, views, 1.0).expect("it draws").progress != Progress::Whole {
        assert!(begun.elapsed() < PATIENCE, "it is never whole");
        thread::sleep(Duration::from_millis(5));
    }
    engine
}

fn named(id: &str, zoom: f64) -> MapView {
    let looks = MapProjection { zoom, ..looks() };
    MapView {
        id: id.to_owned(),
        ..above(RECT, looks, nothing_but(true, false))
    }
}

fn names(drawn: &Drawn) -> Vec<&str> {
    let mut names: Vec<&str> = drawn
        .grounds
        .iter()
        .map(|ground| ground.id.as_str())
        .collect();
    names.sort_unstable();
    names
}

/// No map of a display stands back for another that takes its time: nobody would see to it that it
/// is drawn before the next change.
#[test]
fn every_map_of_a_display_is_drawn_at_its_turn() {
    // More than are drawn in the time that a cockpit's loop has for them.
    let ids: Vec<String> = (10..70).map(|n| n.to_string()).collect();
    let views = |zoom| {
        let small = |id: &String| MapView {
            rect: Rect::centred(RECT.centre(), 40.0, 40.0),
            ..named(id, zoom)
        };
        ids.iter().map(small).collect::<Vec<_>>()
    };
    let mut engine = drawn_whole("open7", &["https://open7.test/"], &views(10.6));
    let drawn = engine.draw(0, &views(10.4), 1.0).expect("it draws");
    assert_eq!(names(&drawn), ids);
}

#[test]
fn a_page_that_is_opened_again_has_its_ground() {
    let page = [named("page", 10.6)];
    let mut engine = drawn_whole("open8", &["https://open8.test/"], &page);
    assert!(names(&engine.draw(0, &[], 1.0).expect("it draws")).is_empty());
    let drawn = engine.draw(0, &page, 1.0).expect("it draws");
    assert_eq!(names(&drawn), ["page"]);
}

#[test]
fn a_server_that_is_not_on_the_list_is_never_asked() {
    let (ground, line) = ground("open2", &["https://elsewhere.test/"], false);
    let a_while = |picture: &OpenPicture, begun| {
        let drawn = picture.grounds[0].1 != GroundState::Absent;
        drawn && begun > Duration::from_secs(3)
    };
    let picture = pictures_until(ground, nothing_but(true, false), a_while);
    assert!(!shows_the_lake(&picture));
    assert!(line.asked.lock().expect("no panic").is_empty());
}

/// Milliseconds on the clock of the maps of the last test.
static CLOCK: AtomicU64 = AtomicU64::new(0);

fn maps_clock() -> Duration {
    Duration::from_millis(CLOCK.load(Ordering::SeqCst))
}

/// Draws `frames`, one for each of `displays`, from `from` to `to` on the maps' clock: as soon as
/// a tile may have come, and otherwise when the engine says that it asks again.
fn draw_between(
    gpu: &HeadlessGpu,
    displays: &mut [GlassMaps; 2],
    frames: &[UnitFrame; 2],
    [from, to]: [Duration; 2],
) {
    let mut now = from;
    while now < to {
        CLOCK.store(now.as_millis() as u64, Ordering::SeqCst);
        let mut next = to;
        for (maps, frame) in displays.iter_mut().zip(frames) {
            maps.draw(now, frame, 1.0).expect("the maps draw");
            finish_frame(gpu, maps);
            let pause = match maps.asks_again_in() {
                _ if maps.awaits_tiles() => Duration::from_millis(20),
                Some(pause) => pause.max(Duration::from_millis(20)),
                None => to,
            };
            next = next.min(now.saturating_add(pause));
        }
        thread::sleep(Duration::from_millis(1));
        now = next;
    }
}

/// The worst hour there is: the description of the tiles came, so that heights and all else are
/// asked for, and then the network went before a single tile of the place had come.
#[test]
fn an_hour_without_a_network_asks_seldom() {
    const HOUR: Duration = Duration::from_secs(3_600);
    let gpu = gpu();
    let (world, line) = lake_world("open3", false);
    let shares = Shares::new(line.clone(), maps_clock);
    let runtime = engine(&gpu, SharedLoader::new(shares));
    let mut displays =
        [(); 2].map(|()| GlassMaps::new(runtime.clone(), world.sources()).expect("maps"));
    let whole = Rect::new(0.0, 0.0, 1024.0, 768.0);
    let inset = Rect::new(0.0, 0.0, 240.0, 240.0);
    let frames = |zoom| {
        [whole, inset].map(|rect| {
            let looks = MapProjection {
                zoom,
                rect,
                ..looks()
            };
            frame_of(vec![above(rect, looks, MapDetail::default())])
        })
    };
    let minute = Duration::from_secs(60);
    draw_between(&gpu, &mut displays, &frames(0.0), [Duration::ZERO, minute]);
    assert!(displays.iter().all(|maps| !maps.awaits_vectors()));
    line.cut.store(true, Ordering::SeqCst);
    line.asked.lock().expect("no panic").clear();
    let end = minute + HOUR;
    draw_between(&gpu, &mut displays, &frames(10.6), [minute, end]);
    let asked = line.asked.lock().expect("no panic");
    let most = asked.values().max().copied().unwrap_or_default();
    // Six that come closer, and then one each half minute, for both displays together.
    let all: usize = asked.values().sum();
    tracing::info!(all, addresses = asked.len(), most, "asked in an hour");
    assert!(asked.len() > 4, "{asked:?}");
    assert!((100..=126).contains(&most), "{asked:?}");
}
