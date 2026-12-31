// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! One map's surface in the map engine.

use std::{f64::consts::SQRT_2, time::Duration};

use sim_glass::{Chart, ChartFromAbove, MapContent, MapView, Rect, TopDownView};
use sim_maplibre::{
    ChartFrameOutcome, ConformalMapFrame, InstrumentMapMode, InstrumentMapSpec,
    InstrumentMapSurface, SharedMapRuntime,
};

use crate::{
    GlassMapError, MapSources, Pacing, camera,
    clock::Clock,
    ground::{self, Ground},
    style::{self, Subject},
};

/// How long a picture goes on changing after its last tile has arrived, the engine had work ready,
/// or a vector view changed: names are placed and fade in, and fine ground takes the place of
/// coarse over a few frames.
const REFINES_FOR: Duration = Duration::from_millis(700);
/// Longest a picture stands before it is drawn again, though nothing in its view has changed.
/// The engine puts part of its work off to its next frame, and waits before it asks again for
/// a tile it was refused, without a word of either: a map no longer drawn would keep the hole.
const STANDS_FOR: Duration = Duration::from_secs(1);

/// One map, from the first frame that asked for it.
pub(crate) struct Map {
    surface: InstrumentMapSurface,
    subject: Subject,
    /// Whether its style has the vector tiles.
    vectors: bool,
    /// What was last drawn, unless the picture is of an older style.
    drawn: Option<(MapContent, Rect)>,
    drawn_at: Option<Duration>,
    /// When the engine last drew a frame of a map from above. It skips those that would change
    /// nothing as far as it knows.
    engine_drew_at: Option<Duration>,
    /// When tiles were last on their way into the picture.
    busy_at: Duration,
    /// When a frame last asked for it, and which.
    asked_at: Duration,
    asked_in: u64,
    /// What its pictures have shown of the ground, on a map of the ground ahead.
    ground: Ground,
}

/// What the maps of one [`crate::GlassMaps`] have in common.
#[derive(Clone, Copy)]
pub(crate) struct Common<'a> {
    pub(crate) runtime: &'a SharedMapRuntime,
    pub(crate) sources: &'a MapSources,
    pub(crate) pacing: &'a Pacing,
    /// Physical pixels of a map's picture for each pixel of the unit.
    pub(crate) scale: f64,
    /// Whether the vector tiles can be drawn.
    pub(crate) vectors: bool,
    pub(crate) clock: &'a Clock,
}

impl Common<'_> {
    /// Whether a map of `subject` is drawn with vector tiles.
    const fn vectors_of(&self, subject: Subject) -> bool {
        self.vectors && subject.has_vectors()
    }

    /// What a map of `content` shows.
    fn subject(&self, content: &MapContent) -> Subject {
        match content {
            MapContent::TopDown(view) => Subject::Above(view.detail),
            MapContent::Conformal(_) => Subject::Ahead,
            MapContent::Chart(view) => Subject::Chart {
                chart: view.chart,
                night: view.night,
                // Nearer to two pixels a pixel than to one.
                fine: self.scale >= SQRT_2,
            },
        }
    }
}

fn nowhere(id: &str, detail: &'static str) -> GlassMapError {
    GlassMapError::View {
        id: id.to_owned(),
        detail,
    }
}

impl Map {
    /// A map for `view`, with nothing drawn yet.
    pub(crate) fn new(view: &MapView, common: Common<'_>) -> Result<Self, GlassMapError> {
        let engine = |source| GlassMapError::Engine {
            id: view.id.clone(),
            source,
        };
        let subject = common.subject(&view.content);
        let vectors = common.vectors_of(subject);
        let mode = match subject {
            Subject::Above(_) => InstrumentMapMode::Chart2d {
                min_interval: Duration::ZERO,
                labels: common.sources.glyphs.is_some(),
            },
            Subject::Chart { .. } => InstrumentMapMode::Chart2d {
                min_interval: Duration::ZERO,
                labels: false,
            },
            Subject::Ahead => InstrumentMapMode::Conformal3d {
                initial_reference_altitude_m: None,
            },
        };
        let size = camera::picture_size(view.rect, common.scale);
        if size.contains(&0) {
            return Err(nowhere(&view.id, "it has no area"));
        }
        let spec = InstrumentMapSpec {
            id: view.id.clone(),
            style: style::style(subject, common.sources, vectors).map_err(engine)?,
            mode,
            size,
        };
        let mut surface = InstrumentMapSurface::new(common.runtime, spec).map_err(engine)?;
        surface.set_pixel_ratio(common.scale);
        Ok(Self {
            surface,
            subject,
            vectors,
            drawn: None,
            drawn_at: None,
            engine_drew_at: None,
            busy_at: common.clock.now(),
            asked_at: common.clock.now(),
            asked_in: common.clock.frame(),
            ground: Ground::default(),
        })
    }

    pub(crate) const fn surface(&self) -> &InstrumentMapSurface {
        &self.surface
    }

    pub(crate) const fn asked_at(&self) -> Duration {
        self.asked_at
    }

    /// The number of the frame that last asked for it.
    pub(crate) const fn asked_in(&self) -> u64 {
        self.asked_in
    }

    pub(crate) const fn drawn_at(&self) -> Option<Duration> {
        self.drawn_at
    }

    /// When the engine last drew a frame of a map from above.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) const fn engine_drew_at(&self) -> Option<Duration> {
        self.engine_drew_at
    }

    /// What its pictures have shown of the ground, if it is a map of the ground ahead.
    pub(crate) fn ground(&self) -> Option<&Ground> {
        (self.subject == Subject::Ahead).then_some(&self.ground)
    }

    /// The published chart it shows, if it shows one.
    pub(crate) const fn chart(&self) -> Option<Chart> {
        match self.subject {
            Subject::Chart { chart, .. } => Some(chart),
            Subject::Above(_) | Subject::Ahead => None,
        }
    }

    /// Notes that the frame of `clock` asks for `view`; whether this map can draw it.
    pub(crate) fn asked(&mut self, view: &MapView, clock: &Clock) -> bool {
        self.asked_at = clock.now();
        self.asked_in = clock.frame();
        matches!(
            (&view.content, self.subject),
            (MapContent::TopDown(_), Subject::Above(_))
                | (MapContent::Conformal(_), Subject::Ahead)
                | (MapContent::Chart(_), Subject::Chart { .. })
        )
    }

    /// Whether drawing the same view again would leave the picture as it is, as far as the
    /// engine tells. The ground ahead must be whole besides. With all its tiles the engine may
    /// still have names to place, and to let come up over some drawings.
    pub(crate) fn settled(&self) -> bool {
        let whole = self.ground().is_none_or(Ground::is_whole);
        whole
            && !self.surface.has_ready_work()
            && self.drawn_at.is_some_and(|at| {
                !self.surface.awaits_tiles() && at.saturating_sub(self.busy_at) >= REFINES_FOR
            })
    }

    /// Whether tiles are on their way, and drawing brings none of them nearer until one comes.
    #[cfg(test)]
    pub(crate) fn awaits_an_answer(&self) -> bool {
        self.surface.awaits_tiles() && !self.surface.has_ready_work()
    }

    /// Brings the picture up to `view`. When that fails there is no picture any more: the last
    /// one is of another moment, or of another chart, and nothing in it tells so.
    pub(crate) fn draw(&mut self, view: &MapView, common: Common<'_>) -> Result<(), GlassMapError> {
        let drawn = self.bring_up_to(view, common);
        if drawn.is_err() {
            self.drawn = None;
            self.drawn_at = None;
            self.ground = Ground::default();
            // The engine may have begun to draw over it, and would take it for whole.
            self.surface.invalidate();
        }
        drawn
    }

    fn bring_up_to(&mut self, view: &MapView, common: Common<'_>) -> Result<(), GlassMapError> {
        let id = &view.id;
        let engine = |source| GlassMapError::Engine {
            id: id.clone(),
            source,
        };
        let size = camera::picture_size(view.rect, common.scale);
        let [width, height] = size;
        if size.contains(&0) {
            return Err(nowhere(id, "it has no area"));
        }
        self.restyle(view, common)?;
        self.surface.set_pixel_ratio(common.scale);
        self.surface.resize(width, height).map_err(engine)?;
        let view_drawn = Some((view.content, view.rect));
        if self.surface.awaits_tiles()
            || self.surface.has_ready_work()
            || (self.vectors && self.drawn != view_drawn)
        {
            self.busy_at = common.clock.now();
        }
        let shortest = match view.content {
            MapContent::TopDown(_) | MapContent::Chart(_) => common.pacing.top_down,
            MapContent::Conformal(_) => common.pacing.conformal,
        };
        if let Some(at) = self.drawn_at {
            let stood = common.clock.now().saturating_sub(at);
            let early = stood < shortest;
            let stands = stood < STANDS_FOR && self.drawn == view_drawn && self.settled();
            if early || stands {
                return Ok(());
            }
        }
        self.render(view, size, common)?;
        self.drawn = view_drawn;
        self.drawn_at = Some(common.clock.now());
        Ok(())
    }

    /// Has the engine draw `view` into a picture of `size` pixels.
    fn render(
        &mut self,
        view: &MapView,
        size: [u32; 2],
        common: Common<'_>,
    ) -> Result<(), GlassMapError> {
        let (id, now) = (&view.id, common.clock.now());
        let engine = |source| GlassMapError::Engine {
            id: id.clone(),
            source,
        };
        match &view.content {
            MapContent::TopDown(TopDownView { projection, .. })
            | MapContent::Chart(ChartFromAbove { projection, .. }) => {
                let camera = camera::above(projection, view.rect)
                    .ok_or_else(|| nowhere(id, "its middle is not a place"))?;
                // Only in a frame that it draws does the engine see that the pause of a tile
                // it was refused is over.
                let stood = |at| now.saturating_sub(at) >= STANDS_FOR;
                if self.engine_drew_at.is_none_or(stood) {
                    self.surface.invalidate();
                }
                let outcome = self
                    .surface
                    .render_chart_if_dirty(now, camera, None)
                    .map_err(engine)?;
                if outcome == ChartFrameOutcome::Rendered {
                    self.engine_drew_at = Some(now);
                }
            }
            MapContent::Conformal(ahead) => {
                self.surface
                    .render_conformal(ConformalMapFrame {
                        timestamp: now,
                        stamp: camera::ahead(ahead, view.rect, size).map_err(engine)?,
                        ownship_msl_m: ahead.height_msl_m as f32,
                        runway: None,
                        entities: &[],
                    })
                    .map_err(engine)?;
                self.engine_drew_at = Some(now);
                let here = [ahead.lat_deg, ahead.lon_deg];
                let finest = common.sources.endpoints.dem_maxzoom;
                let is_there = |tile| {
                    let heights = self.surface.resident_terrain_patch(tile);
                    heights.is_some_and(|heights| ground::is_ground(heights.dem_coords, finest))
                };
                let tiles = ground::looked_at(ahead, f64::from(view.rect.w));
                let awaits = self.surface.awaits_tiles();
                self.ground = self.ground.seen((here, now), awaits, &tiles, is_there);
            }
        }
        Ok(())
    }

    /// Changes the style when the view shows something else than the last did, or the
    /// vector tiles have become available.
    fn restyle(&mut self, view: &MapView, common: Common<'_>) -> Result<(), GlassMapError> {
        let subject = common.subject(&view.content);
        let vectors = common.vectors_of(subject);
        if subject == self.subject && vectors == self.vectors {
            return Ok(());
        }
        style::style(subject, common.sources, vectors)
            .and_then(|style| self.surface.set_style(style))
            .map_err(|source| GlassMapError::Engine {
                id: view.id.clone(),
                source,
            })?;
        self.subject = subject;
        self.vectors = vectors;
        self.drawn = None;
        self.busy_at = common.clock.now();
        self.ground = Ground::default();
        Ok(())
    }
}
