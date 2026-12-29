// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A display on its screen, on a graphics card.

mod fitting;
mod readback;

use std::sync::LazyLock;

use sim_avionics_panel::{ScreenPicture, ScreenPlace};
use sim_glass::{
    CanvasBuffers, ConformalView, Faces, Keep, MapContent, MapView, Rect, SceneSlot, Theme,
    UnitFrame,
};
use sim_glass_screen::Offer;
use sim_glass_view::MapPicture;
use sim_render::HeadlessGpu;

use super::*;

const NAME: &str = "main_display";
/// What the unit draws, and what the cockpit has for it.
const FRAME_PX: [u32; 2] = [200, 100];
const PLACE_PX: [u32; 2] = [100, 50];

/// Straight ahead; the map itself is of one colour.
const AHEAD: ConformalView = ConformalView {
    lat_deg: 0.0,
    lon_deg: 0.0,
    height_msl_m: 0.0,
    heading_true_deg: 0.0,
    pitch_deg: 0.0,
    bank_deg: 0.0,
    pixels_per_degree: 1.0,
    boresight: [50.0, 50.0],
};

/// The left half of it is red or green, the right is black.
fn half(is_red: bool) -> UnitFrame {
    let faces = Faces::load().expect("the faces read");
    let colour = if is_red { Theme::RED } else { Theme::GREEN };
    let scene = CanvasBuffers::new(faces)
        .scene(|c| c.fill(Rect::new(0.0, 0.0, 100.0, 100.0), colour))
        .expect("the scene fits");
    let mut frame = UnitFrame {
        size: FRAME_PX,
        brightness: 1.0,
        ..UnitFrame::default()
    };
    frame.sheets[0].scenes.push(SceneSlot {
        rect: Rect::new(0.0, 0.0, 200.0, 100.0),
        scene,
        keep: Keep::Always,
    });
    frame
}

fn unreadable() -> UnitFrame {
    let mut frame = half(true);
    frame.sheets[0].scenes[0].scene = vec![0xff; 8];
    frame
}

const fn offer(frame: UnitFrame, steps: u64) -> Option<Offer> {
    Some(Offer {
        frame,
        steps,
        is_flown_by: true,
    })
}

fn places(size_px: [u32; 2]) -> Vec<ScreenPlace> {
    ["another", NAME]
        .map(|name| ScreenPlace {
            name: name.to_owned(),
            size_px,
            in_view: true,
            in_view_ahead: true,
        })
        .to_vec()
}

/// The one connection to the graphics card, for all tests and until the process ends: the Vulkan
/// loader of Linux crashes when several threads open and close theirs at the same time.
static GPU: LazyLock<HeadlessGpu> =
    LazyLock::new(|| pollster::block_on(HeadlessGpu::new()).expect("a GPU"));

struct Bench {
    device: wgpu::Device,
    queue: wgpu::Queue,
    display: CockpitDisplay,
}

impl Bench {
    fn new() -> Self {
        Self {
            device: GPU.device.clone(),
            queue: GPU.queue.clone(),
            display: CockpitDisplay::new(NAME),
        }
    }

    fn show(&mut self, offer: Option<Offer>) {
        self.show_at(&places(PLACE_PX), offer);
    }

    fn show_at(&mut self, places: &[ScreenPlace], offer: Option<Offer>) {
        let gpu = (&self.device, &self.queue);
        self.display.show(gpu, places, offer, &[]);
    }

    /// The number of the picture that is handed over; none when the screen is dark.
    fn drawing(&self) -> Option<u64> {
        match self.display.screen()?.picture {
            ScreenPicture::Texture { drawing, .. } => Some(drawing),
            _ => None,
        }
    }

    /// The colours left and right of the middle.
    fn colours(&self) -> [[u8; 3]; 2] {
        let screen = self.display.screen().expect("it is lit");
        let ScreenPicture::Texture { texture, .. } = screen.picture else {
            panic!("another picture");
        };
        let size_px = [texture.width(), texture.height()];
        let view = texture.create_view(&Default::default());
        let rows = readback::rgba((&self.device, &self.queue), &view, size_px);
        [1, 3].map(|quarter| {
            let [width, height] = size_px.map(|px| px as usize);
            let at = (height / 2 * width + width * quarter / 4) * 4;
            [rows[at], rows[at + 1], rows[at + 2]]
        })
    }
}

#[test]
fn a_screen_shows_the_frame_of_its_unit_at_its_own_size() {
    let mut bench = Bench::new();
    assert!(bench.display.screen().is_none(), "nobody has offered yet");
    bench.show(offer(half(true), 7));
    let screen = bench.display.screen().expect("it is lit");
    assert_eq!((screen.name, screen.primary, screen.steps), (NAME, true, 7));
    let ScreenPicture::Texture { texture, .. } = screen.picture else {
        panic!("another picture");
    };
    assert_eq!([texture.width(), texture.height()], PLACE_PX);
    let [left, right] = bench.colours();
    assert!(left[0] > 150 && left[1] < 60, "{left:?} is not red");
    assert_eq!(right, [0; 3]);
}

/// The host takes a picture over again only when its number is another.
#[test]
fn only_what_has_changed_is_drawn_again() {
    let mut bench = Bench::new();
    bench.show(offer(half(true), 1));
    assert_eq!(bench.drawing(), Some(1));
    bench.show(offer(half(true), 2));
    assert_eq!(bench.drawing(), Some(1), "the same frame");
    let steps = bench.display.screen().map(|screen| screen.steps);
    assert_eq!(steps, Some(2), "but the unit goes on");
    bench.show(offer(half(false), 3));
    assert_eq!(bench.drawing(), Some(2));
    let [left, _] = bench.colours();
    assert!(left[1] > left[0], "{left:?} is not green");
    let larger = places([150, 75]);
    bench.show_at(&larger, offer(half(false), 4));
    assert_eq!(bench.drawing(), Some(3), "another size");
}

/// A map is filled with tiles while its view stays the same.
#[test]
fn a_frame_with_a_map_is_drawn_each_time() {
    let mut bench = Bench::new();
    let mut frame = half(true);
    let rect = Rect::new(100.0, 0.0, 100.0, 100.0);
    frame.sheets[0].maps.push(MapView {
        id: String::from("map"),
        rect,
        content: MapContent::Conformal(AHEAD),
    });
    for drawing in 1..=2 {
        let green = readback::plain((&bench.device, &bench.queue), [0.0, 1.0, 0.0]);
        let maps = [MapPicture {
            id: "map",
            view: &green,
        }];
        let gpu = (&bench.device, &bench.queue);
        let offer = offer(frame.clone(), 1);
        bench.display.show(gpu, &places(PLACE_PX), offer, &maps);
        assert!(bench.display.failure().is_none());
        assert_eq!(bench.drawing(), Some(drawing));
    }
    let [left, right] = bench.colours();
    assert!(left[0] > 150, "{left:?} is not red");
    assert!(right[1] > 150, "{right:?} is not the map");
}

#[test]
fn without_power_or_without_a_place_it_is_dark() {
    let mut bench = Bench::new();
    bench.show(offer(half(true), 1));
    bench.show(None);
    assert_eq!(bench.drawing(), None, "a unit without power");
    bench.show(offer(half(true), 2));
    assert_eq!(bench.drawing(), Some(2), "it is a new picture for the host");
    bench.show_at(&[], offer(half(true), 3));
    assert_eq!(bench.drawing(), None, "an aircraft without the screen");
    bench.show(offer(half(true), 4));
    bench.display.go_dark();
    assert_eq!(bench.drawing(), None);
}

/// The old picture would look like a working instrument.
#[test]
fn a_frame_that_cannot_be_drawn_leaves_no_old_picture() {
    let mut bench = Bench::new();
    bench.show(offer(half(true), 1));
    bench.show(offer(unreadable(), 2));
    assert_eq!(bench.drawing(), None);
    assert!(matches!(
        bench.display.failure(),
        Some(DisplayError::View(_))
    ));
    bench.show(offer(half(true), 3));
    assert!(bench.display.failure().is_none());
    assert_eq!(bench.drawing(), Some(2));
}

#[test]
fn it_goes_on_with_another_device() {
    let mut bench = Bench::new();
    bench.show(offer(half(true), 1));
    let another = wgpu::DeviceDescriptor {
        required_limits: bench.device.limits(),
        ..Default::default()
    };
    let another = GPU.adapter.request_device(&another);
    (bench.device, bench.queue) = pollster::block_on(another).expect("another device");
    bench.show(offer(half(true), 2));
    assert_eq!(bench.drawing(), Some(2));
    assert!(bench.colours()[0][0] > 150);
}
