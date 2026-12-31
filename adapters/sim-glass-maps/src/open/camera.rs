// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Pictures in memory of frames with maps of open data.

use std::{
    mem,
    sync::Arc,
    time::{Duration, Instant},
};

use sim_glass::{CanvasBuffers, Faces, MapContent, MapView, UnitFrame};
use sim_glass_view::{GlassViewError, MapPicture, UnitPicture, UnitView};
use sim_render::{
    CompositorPass, CompositorTarget, OverlayQuad, VECTOR_COLOUR_FORMAT, ViewportRect,
};

use super::{
    CreditPlace, OpenGround, OpenMapError,
    credit::{Letterer, Plate},
    laying::{Laid, Layer, has_conformal, has_place, upload},
    painter::{Finished, Ground, GroundView, Progress},
};
use crate::camera::picture_size;

/// How long the camera goes without ground after the display's device could not draw it, and how
/// long it keeps a view before it makes another.
const REST: Duration = Duration::from_secs(1);

/// What a map shows of the ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum GroundState {
    /// All there is: no request for it is open, none has failed, and its names have come up. A tile
    /// that a server says it does not have counts as empty, and so do the places in it.
    Whole,
    /// More of it is on its way.
    Coming,
    /// Some of it, or none, because the servers do not answer or the engine is lost.
    Lacking,
    /// None: there is no picture of it yet, or the engine failed, or [`OpenGround::none`].
    Absent,
    /// None, though it is there: the deck names no place for the credit with room for it.
    NoCredit,
    /// None, though it is there: this display's device could not draw it. It is tried again.
    Failed,
}

/// A frame as a picture in memory.
#[derive(Debug)]
pub struct OpenPicture {
    /// The picture.
    pub picture: UnitPicture,
    /// What each map of the frame shows of the ground, by its name.
    pub grounds: Vec<(String, GroundState)>,
    /// How long after this the same frame is worth another picture; `None` when it would be the
    /// same. It is what a screen's camera answers when it is asked for that time.
    pub again_after: Option<Duration>,
}

/// A map with ground.
struct OnGround<'a> {
    asked: &'a MapView,
    ground: Arc<Ground>,
    laid: Laid,
    plate: Plate,
}

/// Draws the frames of one display into pictures, with maps of open data below the symbols.
///
/// It takes the ground that is finished, and never waits for more. The ground lies where the
/// projection of the frame puts it, whatever the aircraft has done since it was drawn. The credit
/// that the owners of the data ask for is drawn over everything else; there is no ground without
/// it.
///
/// When the ground cannot be drawn, the picture is taken without. But a lack of memory on the
/// graphics card can take the whole device, and with it every picture; the host then has to begin
/// anew, with another device and another camera.
pub struct OpenMapCamera {
    view: UnitView,
    faces: Faces,
    film: wgpu::Texture,
    film_view: wgpu::TextureView,
    copier: CompositorPass,
    layer: Layer,
    letterer: Letterer,
    ground: OpenGround,
    /// The pictures of the ground that this device has.
    brought: Vec<(Arc<Ground>, wgpu::TextureView)>,
    /// When the ground could last not be drawn.
    failed_at: Option<Instant>,
    /// When the view was last made anew.
    renewed_at: Option<Instant>,
}

/// The maps of `frame`, if all of them are of open data (from above or ahead).
fn open_maps(frame: &UnitFrame) -> Result<Vec<MapView>, OpenMapError> {
    let open = |view: &MapView| match view.content {
        MapContent::TopDown(_) | MapContent::Conformal(_) => Ok(view.clone()),
        MapContent::Chart(_) => Err(OpenMapError::NotOpen {
            id: view.id.clone(),
        }),
    };
    frame.maps().map(open).collect()
}

/// Whether `view` says where it is.
fn is_somewhere(view: &MapView) -> bool {
    match &view.content {
        MapContent::TopDown(content) => has_place(&content.projection, view.rect),
        MapContent::Conformal(content) => has_conformal(content, view.rect),
        MapContent::Chart(_) => false,
    }
}

const fn state(progress: Option<Progress>) -> GroundState {
    match progress {
        Some(Progress::Whole) => GroundState::Whole,
        Some(Progress::Coming) => GroundState::Coming,
        Some(Progress::Lacking(_)) | None => GroundState::Lacking,
    }
}

const fn conformal_state(progress: Option<Progress>, whole: bool) -> GroundState {
    match (progress, whole) {
        (Some(Progress::Whole), true) => GroundState::Whole,
        (Some(Progress::Whole | Progress::Coming), false) | (Some(Progress::Coming), true) => {
            GroundState::Coming
        }
        (Some(Progress::Lacking(_)) | None, _) => GroundState::Lacking,
    }
}

/// What is left of the rest after `then`.
fn rest_after(then: Option<Instant>) -> Option<Duration> {
    Some(REST.saturating_sub(then?.elapsed()))
}

fn film(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("open map picture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: VECTOR_COLOUR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

impl OpenMapCamera {
    /// A camera whose pictures are `size` pixels large, lettered in `faces`, with maps on
    /// `ground`. The device is the display's own; that of the ground is another.
    pub async fn new(
        device: &wgpu::Device,
        faces: Faces,
        size: [u32; 2],
        ground: OpenGround,
    ) -> Result<Self, OpenMapError> {
        let view = UnitView::new(device, faces, size).await?;
        let copier = CompositorPass::new(device, VECTOR_COLOUR_FORMAT).await;
        let film = film(device, size);
        Ok(Self {
            view,
            faces,
            film_view: film.create_view(&wgpu::TextureViewDescriptor::default()),
            film,
            copier: copier.map_err(GlassViewError::from)?,
            layer: Layer::new(device),
            letterer: Letterer::new(CanvasBuffers::new(faces)),
            ground,
            brought: Vec::new(),
            failed_at: None,
            renewed_at: None,
        })
    }

    /// The picture of `frame` with the ground that is finished, once the graphics device has drawn
    /// it. Each map has its credit where `places` says.
    ///
    /// A frame with a published chart is refused before anything is drawn. If the ground or its
    /// credit cannot be drawn, the picture is the same frame without them, and says
    /// [`GroundState::Failed`]. Errors of the device do not reach the host's own handler; those
    /// that are not of the ground become this one's.
    ///
    /// # Panics
    ///
    /// As [`UnitPicture::taken_blocking`].
    pub fn picture_blocking(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        frame: &UnitFrame,
        places: &[CreditPlace<'_>],
    ) -> Result<OpenPicture, OpenMapError> {
        let maps = open_maps(frame)?;
        let [width, height] = frame.size;
        if frame.size.contains(&0) {
            return Err(GlassViewError::EmptyFrame { width, height }.into());
        }
        let scale = f64::from(self.film.width()) / f64::from(width);
        let known: Vec<MapView> = maps
            .iter()
            .filter(|map| is_somewhere(map))
            .cloned()
            .collect();
        let finished = self.ground.ask(&known, scale);
        let (mut grounds, laid) = self.on_ground(&maps, &finished, places);
        let taken = self.try_ground_blocking((device, queue), frame, &laid, scale);
        let mut again_after = finished.again_after;
        if taken.is_none() && !laid.is_empty() {
            for (id, state) in &mut grounds {
                if laid.iter().any(|map| map.asked.id == *id) {
                    *state = GroundState::Failed;
                }
            }
            again_after = again_after.into_iter().chain(self.rests_for()).min();
        }
        let picture = match taken {
            Some(picture) => picture,
            None => self.without_ground_blocking((device, queue), frame, scale)?,
        };
        Ok(OpenPicture {
            picture,
            grounds,
            again_after,
        })
    }

    /// The picture of `frame` with its symbols alone.
    fn without_ground_blocking(
        &mut self,
        at: (&wgpu::Device, &wgpu::Queue),
        frame: &UnitFrame,
        scale: f64,
    ) -> Result<UnitPicture, GlassViewError> {
        let error = match self.take_blocking(at, frame, &[], scale) {
            Ok(picture) => return Ok(picture),
            Err(error) => error,
        };
        // A view keeps its buffers. One that it got when there was no memory is good for nothing,
        // and would spoil every picture after this one. But the frame may be at fault, or memory
        // still be short, and then another view at every picture would only make it worse.
        if rest_after(self.renewed_at).is_some_and(|rest| !rest.is_zero()) {
            return Err(error);
        }
        self.renewed_at = Some(Instant::now());
        tracing::warn!(error = %error, "a picture without ground failed, and is taken anew");
        self.with_new_view_blocking(at, frame, scale)
    }

    /// The picture of `frame` with its symbols alone, drawn by another view. The camera keeps that
    /// one only if the picture is good.
    fn with_new_view_blocking(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        frame: &UnitFrame,
        scale: f64,
    ) -> Result<UnitPicture, GlassViewError> {
        let film = self.film.clone();
        let size = [film.width(), film.height()];
        let mut old = None;
        // The view is made where errors of the device are watched for. Elsewhere they would reach
        // the host's handler, and that of wgpu panics.
        let taken = UnitPicture::taken_blocking(device, queue, &film, |encoder| {
            let new = pollster::block_on(UnitView::new(device, self.faces, size))?;
            old = Some(mem::replace(&mut self.view, new));
            self.record((device, queue), encoder, (frame, &[]), scale)
        });
        if let (Err(_), Some(old)) = (&taken, old) {
            self.view = old;
        }
        taken
    }

    /// How long the ground is not tried yet, if it failed.
    fn rests_for(&self) -> Option<Duration> {
        rest_after(self.failed_at)
    }

    /// The picture of `frame` with the ground of `laid`, if there is any and it can be drawn.
    fn try_ground_blocking(
        &mut self,
        at: (&wgpu::Device, &wgpu::Queue),
        frame: &UnitFrame,
        laid: &[OnGround<'_>],
        scale: f64,
    ) -> Option<UnitPicture> {
        if laid.is_empty() || self.rests_for().is_some_and(|rest| !rest.is_zero()) {
            return None;
        }
        match self.with_ground_blocking(at, frame, laid, scale) {
            Ok(picture) => {
                self.failed_at = None;
                Some(picture)
            }
            Err(error) => {
                tracing::warn!(error = %error, "the ground of the maps cannot be drawn here");
                self.failed_at = Some(Instant::now());
                None
            }
        }
    }

    /// The picture of `frame` with the ground of `laid` and its credits.
    fn with_ground_blocking(
        &mut self,
        at: (&wgpu::Device, &wgpu::Queue),
        frame: &UnitFrame,
        laid: &[OnGround<'_>],
        scale: f64,
    ) -> Result<UnitPicture, OpenMapError> {
        let plates: Vec<Plate> = laid.iter().map(|map| map.plate).collect();
        let credit = self.letterer.scene(frame.size, &plates);
        let mut credited = frame.clone();
        let [.., last] = &mut credited.sheets;
        last.scenes.push(credit.map_err(OpenMapError::Credit)?);
        Ok(self.take_blocking(at, &credited, laid, scale)?)
    }

    /// What each of `maps` shows, and those that have ground.
    fn on_ground<'a>(
        &self,
        maps: &'a [MapView],
        finished: &Finished,
        places: &[CreditPlace<'_>],
    ) -> (Vec<(String, GroundState)>, Vec<OnGround<'a>>) {
        let mut laid = Vec::new();
        let states = maps.iter().filter_map(|asked| {
            let (there, ground_state) = match asked.content {
                MapContent::TopDown(now) => {
                    // A ground that shows other things than the deck asks for now would mislead.
                    let found = finished
                        .grounds
                        .iter()
                        .find_map(|ground| match ground.view {
                            GroundView::TopDown(drawn)
                                if ground.id == asked.id && drawn.detail == now.detail =>
                            {
                                let then = (&drawn.projection, ground.rect);
                                Some((ground, Laid::new((&now.projection, asked.rect), then)?))
                            }
                            _ => None,
                        });
                    (found, state(finished.progress))
                }
                MapContent::Conformal(now) => {
                    let valid = has_conformal(&now, asked.rect);
                    let found = valid.then_some(()).and_then(|()| {
                        finished
                            .grounds
                            .iter()
                            .find_map(|ground| match ground.view {
                                GroundView::Conformal { whole } if ground.id == asked.id => {
                                    Some((ground, Laid::IDENTITY, whole))
                                }
                                _ => None,
                            })
                    });
                    let reported = found.as_ref().map_or(GroundState::Absent, |(_, _, whole)| {
                        conformal_state(finished.progress, *whole)
                    });
                    (found.map(|(ground, place, _)| (ground, place)), reported)
                }
                MapContent::Chart(_) => return None,
            };
            let state = match (there, self.letterer.place(asked, places)) {
                (None, _) => GroundState::Absent,
                (Some(_), None) => GroundState::NoCredit,
                (Some((ground, place)), Some(plate)) => {
                    laid.push(OnGround {
                        asked,
                        ground: Arc::clone(ground),
                        laid: place,
                        plate,
                    });
                    ground_state
                }
            };
            Some((asked.id.clone(), state))
        });
        (states.collect(), laid)
    }

    /// Brings the pictures of the ground to the device that it does not have, and forgets others. So
    /// a picture without ground also gives up a texture that is no good.
    fn bring(&mut self, at: (&wgpu::Device, &wgpu::Queue), laid: &[OnGround<'_>]) {
        let is_laid =
            |ground: &Arc<Ground>| laid.iter().any(|map| Arc::ptr_eq(&map.ground, ground));
        self.brought.retain(|(ground, _)| is_laid(ground));
        for OnGround { ground, .. } in laid {
            if !self.brought.iter().any(|(had, _)| Arc::ptr_eq(had, ground)) {
                let view = upload(at, &ground.rgba, ground.size);
                self.brought.push((Arc::clone(ground), view));
            }
        }
    }

    fn take_blocking(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        frame: &UnitFrame,
        laid: &[OnGround<'_>],
        scale: f64,
    ) -> Result<UnitPicture, GlassViewError> {
        let film = self.film.clone();
        UnitPicture::taken_blocking(device, queue, &film, |encoder| {
            self.record((device, queue), encoder, (frame, laid), scale)
        })
    }

    /// Records the drawing of `frame` on the ground of `laid` into the film.
    fn record(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        encoder: &mut wgpu::CommandEncoder,
        (frame, laid): (&UnitFrame, &[OnGround<'_>]),
        scale: f64,
    ) -> Result<(), GlassViewError> {
        self.bring((device, queue), laid);
        let mut drawn = Vec::with_capacity(laid.len());
        for map in laid {
            let brought = self.brought.iter();
            let mut same = brought.filter(|(ground, _)| Arc::ptr_eq(ground, &map.ground));
            let Some((_, picture)) = same.next() else {
                continue;
            };
            let size = picture_size(map.asked.rect, scale);
            let at = (device, queue);
            let view = self.layer.draw(at, encoder, (picture, map.laid), size)?;
            drawn.push((map.asked.id.as_str(), view));
        }
        let pictures: Vec<_> = drawn
            .iter()
            .map(|(id, view)| MapPicture { id, view })
            .collect();
        self.view.encode(device, queue, encoder, frame, &pictures)?;
        let screen = OverlayQuad::vector_overlay(ViewportRect::FULL, self.view.screen());
        let target = CompositorTarget {
            view: &self.film_view,
            clear: Some(wgpu::Color::BLACK),
            size_px: [self.film.width(), self.film.height()],
        };
        self.copier
            .encode(device, queue, encoder, target, &[screen]);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
