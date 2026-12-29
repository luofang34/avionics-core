// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The signs of the roads on a map that has all its tiles.

use super::super::world::{Feature, Said};
use super::*;

/// The zoom from which the range is changed, and that to which it is.
const FAR: f64 = 10.6;
const NEAR: f64 = 10.95;

/// How long the map stands before each change of its range.
const LEFT_STANDING: Duration = Duration::from_secs(2);

fn at_zoom(zoom: f64) -> MapView {
    let detail = MapDetail {
        roads: true,
        ..nothing_but(false, false)
    };
    above(RECT, MapProjection { zoom, ..looks() }, detail)
}

fn road(at: Point, number: &'static str) -> Feature {
    let far = MapProjection {
        zoom: FAR,
        ..looks()
    };
    Feature {
        part: "transportation_name",
        at: far.unproject(at),
        is_line: true,
        says: vec![
            ("class", Said::Word("trunk")),
            ("network", Said::Word("us-highway")),
            ("ref", Said::Word(number)),
            ("ref_length", Said::Number(2)),
        ],
    }
}

/// How much of the picture is the white of a sign.
fn signs(rgba: &[u8]) -> usize {
    let is_white = |pixel: &&[u8]| pixel[..3].iter().all(|part| *part > 235);
    rgba.chunks(4).filter(is_white).count()
}

/// Pairs of roads, one beside the other, from near to far: a pair that has room for one sign from
/// far has room for two from near.
fn pairs() -> Vec<Feature> {
    let apart = [14.0, 20.0, 26.0, 32.0, 38.0, 44.0, 50.0, 56.0];
    let places = [40.0, 110.0, 180.0, 250.0].map(|y| [110.0, 290.0].map(|x| pt(x, y)));
    let pairs = places.into_iter().flatten().zip(apart);
    pairs
        .flat_map(|(at, apart)| [road(at, "13"), road(pt(at.x + apart, at.y), "14")])
        .collect()
}

/// The signs that a display has once it is not to look again, at one zoom after the other.
fn signs_at_rest(name: &'static str, server: &'static [&'static str], zooms: &[f64]) -> Vec<usize> {
    let world = World {
        name,
        zoom: FAR,
        features: pairs(),
        ..World::default()
    };
    let line = Line {
        world: world.loader(),
        cut: Arc::default(),
        but_for: None,
        is_torn: false,
        leads_away: false,
        asked: Arc::default(),
    };
    let supply = Supply::of(line, server, world.sources(), None);
    let engine = move || Engine::new_blocking(supply.clone());
    let [ground, _] = OpenGround::drawn_by_blocking(engine);
    let gpu = gpu();
    let faces = Faces::load().expect("the faces read");
    let camera = OpenMapCamera::new(&gpu.device, faces, SIZE, ground);
    let mut camera = pollster::block_on(camera).expect("a camera");
    let mut at_rest = |zoom: &f64| {
        // The crew leaves the map standing longer than the engine takes a name for one that it has
        // shown just now.
        thread::sleep(LEFT_STANDING);
        let frame = frame_of(vec![at_zoom(*zoom)]);
        let begun = Instant::now();
        loop {
            let picture = camera
                .picture_blocking((&gpu.device, &gpu.queue), &frame, &[PLACE])
                .expect("a picture");
            let Some(again) = picture.again_after else {
                return signs(picture.picture.rgba());
            };
            assert!(begun.elapsed() < PATIENCE, "{:?}", picture.grounds);
            thread::sleep(again);
        }
    };
    zooms.iter().map(&mut at_rest).collect()
}

/// The engine places them some drawings after the range has changed, and lets them come up slowly.
#[test]
fn a_map_has_all_its_signs_after_a_change_of_the_range() {
    let near = signs_at_rest("open13", &["https://open13.test/"], &[NEAR])[0];
    let turned = signs_at_rest("open14", &["https://open14.test/"], &[FAR, NEAR, FAR]);
    assert!(near > 0, "no sign is drawn");
    assert_eq!(turned[1], near);
    assert_eq!(turned[2], turned[0]);
}
