// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A conformal view rendered end to end from open tiles held in memory.

use sim_glass::{ConformalView, MapContent};

use super::*;

#[test]
fn conformal_tiles_in_memory_render_and_report_ground_state() {
    const ZOOM: u32 = 10;
    let (world, _) = lake_world("open15", false);
    let loader = world.loader();
    let middle = mercator([looks().lat_deg, looks().lon_deg]);
    let [column, row] = middle.map(|part| (part * f64::from(ZOOM).exp2()) as u32);
    let mut tiles = TilesInMemory::new();
    for (x, y) in (0..7).flat_map(|x| (0..7).map(move |y| (column + x - 3, row + y - 3))) {
        let get = |url: String| pollster::block_on(loader.fetch(&url)).expect("a tile");
        let heights = get(format!("https://open15.test/heights/{ZOOM}/{x}/{y}.png"));
        let plan = get(format!("https://open15.test/plan/{ZOOM}/{x}/{y}.pbf"));
        tiles = tiles.with_heights([ZOOM, x, y], heights);
        tiles = tiles.with_plan([ZOOM, x, y], plan);
    }
    let [ground, _other] = OpenGround::both_blocking(OpenTiles::from_memory(tiles));
    let gpu = gpu();
    let faces = Faces::load().expect("the faces read");
    let camera = OpenMapCamera::new(&gpu.device, faces, SIZE, ground);
    let mut camera = pollster::block_on(camera).expect("a camera");
    let view = MapView {
        id: "above".to_owned(),
        rect: RECT,
        content: MapContent::Conformal(ConformalView {
            lat_deg: looks().lat_deg,
            lon_deg: looks().lon_deg,
            height_msl_m: 1_500.0,
            heading_true_deg: 0.0,
            pitch_deg: -10.0,
            bank_deg: 0.0,
            pixels_per_degree: 10.0,
            boresight: [f64::from(RECT.w) * 0.5, f64::from(RECT.h) * 0.5],
        }),
    };
    let frame = frame_of(vec![view]);
    let begun = Instant::now();
    loop {
        let picture = camera
            .picture_blocking((&gpu.device, &gpu.queue), &frame, &[PLACE])
            .expect("a conformal picture");
        let state = picture.grounds[0].1;
        if state != GroundState::Absent {
            // Pixels were actually drawn and credit fits; state is Whole only if terrain is whole.
            assert!(matches!(state, GroundState::Whole | GroundState::Coming));
            let centre = ((SIZE[1] / 2) * SIZE[0] + SIZE[0] / 2) as usize * 4;
            let rgba = picture.picture.rgba();
            let alpha = rgba[centre + 3];
            assert_eq!(alpha, 255);
            return;
        }
        assert!(begun.elapsed() < PATIENCE, "{:?}", picture.grounds);
        let again = picture.again_after.unwrap_or(Duration::from_millis(50));
        thread::sleep(again.min(Duration::from_millis(100)));
    }
}
