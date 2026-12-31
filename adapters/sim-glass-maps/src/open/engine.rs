// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The map engine that draws the ground from open tiles.

use std::time::{Duration, Instant};

use sim_glass::{
    MapContent, MapDetail, MapProjection, MapView, Rect, Sheet, TopDownView, UnitFrame,
};
use sim_maplibre::{CockpitDeviceTier, HostGpu, SharedMapRuntime};
use sim_render::HeadlessGpu;

use super::{
    painter::{Drawn, Draws, Ground, GroundView, Lost, Progress},
    tiles::Supply,
};
use crate::{GlassMaps, Pacing, camera::picture_size};

/// How far the ground reaches past the map on each side, pixels of the frame. An aircraft that
/// turns and flies on needs no more of it until the next picture comes.
pub(super) const MARGIN: f32 = 24.0;
/// How long after a map could not be drawn it is tried again.
const FAILED: Duration = Duration::from_secs(1);
/// The side of the first map, pixels.
const FIRST: f32 = 64.0;

/// The maps of one display.
struct Display {
    maps: GlassMaps,
    /// When the pictures that were handed on had been drawn.
    handed_on: Vec<(String, Duration)>,
}

/// The map engine, with a graphics device of its own and the maps of both displays.
pub(crate) struct Engine {
    gpu: HeadlessGpu,
    displays: [Display; 2],
    supply: Supply,
    began: Instant,
}

fn lost(error: &dyn std::error::Error) -> Lost {
    let mut words = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        words = format!("{words}: {error}");
        cause = error.source();
    }
    Lost(words)
}

/// `view` with the ground that its map needs until the next picture. A conformal view uses the
/// exact screen rectangle so its picture aligns pixel for pixel without reprojection.
fn with_margin(view: &MapView) -> MapView {
    let rect = match view.content {
        MapContent::TopDown(_) => view.rect.inset(-MARGIN),
        MapContent::Conformal(_) | MapContent::Chart(_) => view.rect,
    };
    MapView {
        id: view.id.clone(),
        rect,
        content: view.content,
    }
}

fn frame_of(maps: Vec<MapView>) -> UnitFrame {
    let sheet = Sheet {
        maps,
        scenes: Vec::new(),
    };
    UnitFrame {
        size: [1, 1],
        brightness: 1.0,
        sheets: [sheet, Sheet::default()],
    }
}

/// A map of the whole world, which tells the servers nothing.
fn the_world() -> MapView {
    let rect = Rect::new(0.0, 0.0, FIRST, FIRST);
    MapView {
        id: "first".to_owned(),
        rect,
        content: MapContent::TopDown(TopDownView {
            projection: MapProjection {
                lat_deg: 0.0,
                lon_deg: 0.0,
                zoom: 0.0,
                up_true_deg: 0.0,
                rect,
            },
            detail: MapDetail::default(),
        }),
    }
}

impl Engine {
    /// An engine that draws from `supply`, after it has drawn for the first time.
    pub(crate) fn new_blocking(mut supply: Supply) -> Result<Self, Lost> {
        supply.tidy_blocking();
        let gpu = pollster::block_on(HeadlessGpu::new()).map_err(|error| lost(&error))?;
        let host = HostGpu {
            instance: gpu.instance.clone(),
            adapter: gpu.adapter.clone(),
            device: gpu.device.clone(),
            queue: gpu.queue.clone(),
        };
        let runtime = SharedMapRuntime::new(
            host,
            CockpitDeviceTier::Desktop,
            wgpu::TextureFormat::Rgba8Unorm,
            Some(supply.loader.clone()),
        );
        // From here on it takes no configuration of imagery that may only be looked at.
        let runtime = runtime.map_err(|error| lost(&error))?.for_open_tiles();
        // Nobody waits for this thread, so no map has to stand back for another.
        let pacing = Pacing {
            budget: Duration::MAX,
            ..Pacing::default()
        };
        let display = || {
            let maps = GlassMaps::new(runtime.clone(), supply.sources.clone());
            Ok(Display {
                maps: maps.map_err(|error| lost(&error))?.with_pacing(pacing),
                handed_on: Vec::new(),
            })
        };
        let mut engine = Self {
            displays: [display()?, display()?],
            gpu,
            supply,
            began: Instant::now(),
        };
        engine.draw(0, &[the_world()], 1.0)?;
        Ok(engine)
    }
}

impl Display {
    /// The pictures that have been drawn since they were last handed on.
    fn take_blocking(&mut self, views: &[MapView], scale: f64) -> Result<Vec<Ground>, Lost> {
        // The pictures of a map that is not asked for are given up, and it needs one when it is
        // asked for again.
        let is_asked = |id: &str| views.iter().any(|view| view.id == id);
        self.handed_on.retain(|(known, _)| is_asked(known));
        let mut grounds = Vec::new();
        for MapView { id, rect, content } in views {
            let ground_view = match content {
                MapContent::TopDown(view) => GroundView::TopDown(*view),
                MapContent::Conformal(view) => GroundView::Conformal {
                    whole: self.maps.shows_ground_from(view.lat_deg, view.lon_deg),
                },
                MapContent::Chart(_) => continue,
            };
            let drew_at = self.maps.engine_drew_at(id);
            let before = self.handed_on.iter().find(|(known, _)| known == id);
            let Some(drew_at) = drew_at.filter(|at| before.is_none_or(|(_, then)| then != at))
            else {
                continue;
            };
            let Some(rgba) = self.maps.read_rgba_blocking(id) else {
                continue;
            };
            grounds.push(Ground {
                id: id.clone(),
                view: ground_view,
                rect: *rect,
                size: picture_size(*rect, scale),
                rgba: rgba.map_err(|error| lost(&error))?,
            });
            self.handed_on.retain(|(known, _)| known != id);
            self.handed_on.push((id.clone(), drew_at));
        }
        Ok(grounds)
    }

    /// How far the maps are, by what the engine says itself: it knows when it asks again.
    fn progress(&self, description_failed: bool) -> Progress {
        if self.maps.failed().next().is_some() {
            return Progress::Lacking(FAILED);
        }
        let coming = !self.maps.is_fine() || (self.maps.awaits_vectors() && !description_failed);
        match self.maps.asks_again_in() {
            _ if coming => Progress::Coming,
            Some(pause) => Progress::Lacking(pause),
            None => Progress::Whole,
        }
    }
}

impl Draws for Engine {
    fn draw(&mut self, which: usize, views: &[MapView], scale: f64) -> Result<Drawn, Lost> {
        let Some(display) = self.displays.get_mut(which) else {
            return Err(Lost(format!("there is no display {which}")));
        };
        let views: Vec<MapView> = views.iter().map(with_margin).collect();
        let frame = frame_of(views.clone());
        if let Err(error) = display.maps.draw(self.began.elapsed(), &frame, scale) {
            tracing::warn!(error = %lost(&error), "a map cannot be drawn");
        }
        let grounds = display.take_blocking(&views, scale)?;
        // Pictures that were not taken must be over too, or they would pile up.
        self.gpu
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| lost(&error))?;
        self.gpu.check_device().map_err(|error| lost(&error))?;
        self.supply.tidy_blocking();
        Ok(Drawn {
            grounds,
            failed: display.maps.failed().map(str::to_owned).collect(),
            progress: display.progress(self.supply.news.description_failed()),
        })
    }
}
