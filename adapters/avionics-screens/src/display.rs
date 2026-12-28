// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! One display on its screen.

use std::error::Error;

use sim_avionics_panel::{CockpitScreen, ScreenPicture, ScreenPlace};
use sim_glass::{Faces, GlassError, UnitFrame};
use sim_glass_screen::Offer;
use sim_glass_view::{GlassViewError, MapPicture, UnitView};
use tracing::error;

use crate::Fitting;

/// Why a screen of the cockpit is dark though its unit has something to show.
#[derive(Debug, thiserror::Error)]
pub enum DisplayError {
    /// The letters in the build cannot be read.
    #[error("the letters cannot be read")]
    Faces(#[source] GlassError),
    /// The graphics card has not drawn it.
    #[error(transparent)]
    View(#[from] GlassViewError),
}

/// A display of a deck, on the screen that the model of the aircraft has for it. It keeps nothing of
/// the flight, so a host can throw it away and begin with another.
///
/// It never leaves a picture standing that is over: without power, without a frame and after a
/// drawing that failed the screen is dark.
///
/// It goes on by itself with another device of the same [`wgpu::Instance`]. Devices of two instances
/// can compare as equal, so a host that makes another instance begins with another display.
pub struct CockpitDisplay {
    name: &'static str,
    view: Fitting<UnitView, DisplayError>,
    /// The device it draws on. One that was lost is followed by another.
    device: Option<wgpu::Device>,
    lit: Option<Lit>,
    /// The number of the last picture. It goes on when the screen has been dark.
    drawing: u64,
    /// Why it is dark, until it is lit again.
    failure: Option<DisplayError>,
}

/// What the screen shows.
struct Lit {
    offer: Offer,
    size_px: [u32; 2],
}

impl CockpitDisplay {
    /// A dark one, on the screen that aircraft call `name`.
    #[must_use]
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            view: Fitting::default(),
            device: None,
            lit: None,
            drawing: 0,
            failure: None,
        }
    }

    /// Shows what its unit has to `offer`, with the pictures of the `maps` that the frame asks for, if
    /// the screen is among `places`. Without an offer, as from a unit without power, it is dark.
    ///
    /// The same frame is not drawn again, but for one with maps, whose pictures change meanwhile.
    /// In a browser the first picture comes some frames later.
    pub fn show(
        &mut self,
        gpu: (&wgpu::Device, &wgpu::Queue),
        places: &[ScreenPlace],
        offer: Option<Offer>,
        maps: &[MapPicture<'_>],
    ) {
        let place = places.iter().find(|place| place.name == self.name);
        let Some((size_px, offer)) = place.map(|place| place.size_px).zip(offer) else {
            self.go_dark();
            return;
        };
        match self.draw(gpu, size_px, &offer.frame, maps) {
            Ok(true) => {
                self.lit = Some(Lit { offer, size_px });
                self.failure = None;
            }
            Ok(false) => self.lit = None,
            Err(why) => {
                self.lit = None;
                if self.failure.is_none() {
                    error!(error = &why as &dyn Error, "{} is dark", self.name);
                }
                self.failure = Some(why);
            }
        }
    }

    /// Has the picture of `frame` on the texture. Says whether it is there, which it is not while
    /// the device makes ready for the first one.
    fn draw(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        size_px: [u32; 2],
        frame: &UnitFrame,
        maps: &[MapPicture<'_>],
    ) -> Result<bool, DisplayError> {
        if self.device.as_ref() != Some(device) {
            self.device = Some(device.clone());
            self.view = Fitting::default();
            self.lit = None;
        }
        let of = device.clone();
        self.view.ask(|| async move {
            let faces = Faces::load().map_err(DisplayError::Faces)?;
            Ok(UnitView::new(&of, faces, size_px).await?)
        })?;
        let Some(view) = self.view.ready_mut() else {
            return Ok(false);
        };
        let is_drawn = |lit: &Lit| lit.size_px == size_px && lit.offer.frame == *frame;
        if frame.maps().next().is_none() && self.lit.as_ref().is_some_and(is_drawn) {
            return Ok(true);
        }
        view.resize(device, size_px)?;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some(self.name),
        });
        view.encode(device, queue, &mut encoder, frame, maps)?;
        queue.submit([encoder.finish()]);
        self.drawing = self.drawing.wrapping_add(1);
        Ok(true)
    }

    /// Makes the screen dark.
    pub fn go_dark(&mut self) {
        self.lit = None;
        self.failure = None;
    }

    /// What the cockpit is to show on it; none when it is dark.
    #[must_use]
    pub fn screen(&self) -> Option<CockpitScreen<'_>> {
        let (lit, view) = self.lit.as_ref().zip(self.view.ready())?;
        Some(CockpitScreen {
            name: self.name,
            primary: lit.offer.is_flown_by,
            steps: lit.offer.steps,
            picture: ScreenPicture::Texture {
                texture: view.screen().texture(),
                drawing: self.drawing,
            },
        })
    }

    /// Why the last frame could not be drawn, while the screen is dark for that.
    #[must_use]
    pub const fn failure(&self) -> Option<&DisplayError> {
        self.failure.as_ref()
    }
}
