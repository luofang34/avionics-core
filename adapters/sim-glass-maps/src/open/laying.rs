// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Lays a picture of the ground under a map that looks from somewhere else by now.
//!
//! The ground is drawn beside the loop that draws the symbols, so it is of a moment ago. Two maps
//! from above differ by a turn, a size and a shift, and with them each place of the ground comes
//! to lie where the projection of now puts it. What the old picture does not reach stays black.

use sim_glass::{ConformalView, MapProjection, Rect};
use sim_glass_view::GlassViewError;

/// The format of a map's picture: sRGB-encoded colour that nobody decodes.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Whether every number of a map that shows `looks` within `rect` is one. A place at infinity
/// would be drawn at a pole.
pub(super) fn has_place(looks: &MapProjection, rect: Rect) -> bool {
    let place = [looks.lat_deg, looks.lon_deg, looks.zoom, looks.up_true_deg];
    let is_there = |rect: Rect| [rect.x, rect.y, rect.w, rect.h].map(f32::is_finite) == [true; 4];
    place.map(f64::is_finite) == [true; 4] && is_there(looks.rect) && is_there(rect)
}

/// Whether every number of a conformal view within `rect` is finite and usable.
pub(super) fn has_conformal(view: &ConformalView, rect: Rect) -> bool {
    let scalars = [
        view.lat_deg,
        view.lon_deg,
        view.height_msl_m,
        view.heading_true_deg,
        view.pitch_deg,
        view.bank_deg,
        view.pixels_per_degree,
        view.boresight[0],
        view.boresight[1],
    ];
    let is_rect = [rect.x, rect.y, rect.w, rect.h].map(f32::is_finite) == [true; 4];
    scalars.into_iter().all(f64::is_finite) && view.pixels_per_degree > 0.0 && is_rect
}

/// Where in the picture of the ground each point of a map is.
///
/// Both are given in fractions of their sides: the point `[x, y]` of the map is at the sums of
/// `[x, y, 1]`, weighed by each row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Laid([[f32; 3]; 2]);

impl Laid {
    /// Leaves a conformal picture unshifted and unrotated, pixel for pixel over its view.
    pub(super) const IDENTITY: Self = Self([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    /// For a map that shows `now` within `rect`, over a picture of `drawn` within `ground`.
    ///
    /// There is none if a number of it is not finite: where the ground is cannot be said then.
    pub(super) fn new(
        (now, rect): (&MapProjection, Rect),
        (drawn, ground): (&MapProjection, Rect),
    ) -> Option<Self> {
        if !has_place(now, rect) || !has_place(drawn, ground) {
            return None;
        }
        let size = (drawn.zoom - now.zoom).exp2();
        let (sin, cos) = (now.up_true_deg - drawn.up_true_deg).to_radians().sin_cos();
        let turned = |x: f64, y: f64| [(x * cos - y * sin) * size, (x * sin + y * cos) * size];
        let middle = now.rect.centre();
        let there = drawn.project(now.lat_deg, now.lon_deg);
        let [away_x, away_y] = turned(f64::from(rect.x - middle.x), f64::from(rect.y - middle.y));
        let [across_x, across_y] = turned(f64::from(rect.w), 0.0);
        let [down_x, down_y] = turned(0.0, f64::from(rect.h));
        let row = |sums: [f64; 3], side: f32| sums.map(|sum| (sum / f64::from(side)) as f32);
        let from_left = f64::from(there.x - ground.x) + away_x;
        let from_top = f64::from(there.y - ground.y) + away_y;
        let rows = [
            row([across_x, down_x, from_left], ground.w),
            row([across_y, down_y, from_top], ground.h),
        ];
        // Finite numbers can still be too much for a sum.
        let is_finite = rows.iter().flatten().all(|sum| sum.is_finite());
        is_finite.then_some(Self(rows))
    }

    /// The rows as the shader reads them.
    fn bytes(self) -> Vec<u8> {
        let rows = self.0.into_iter();
        rows.flat_map(|[x, y, one]| [x, y, one, 0.0])
            .flat_map(f32::to_ne_bytes)
            .collect()
    }
}

/// A texture that is written to or drawn into, and then shown.
fn texture(
    device: &wgpu::Device,
    label: &str,
    [width, height]: [u32; 2],
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// Brings the rows `rgba` of a picture of `size` pixels to the device.
pub(super) fn upload(
    (device, queue): (&wgpu::Device, &wgpu::Queue),
    rgba: &[u8],
    size: [u32; 2],
) -> wgpu::TextureView {
    let ground = texture(device, "open ground", size, wgpu::TextureUsages::COPY_DST);
    queue.write_texture(
        ground.as_image_copy(),
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(ground.width().saturating_mul(4)),
            rows_per_image: None,
        },
        ground.size(),
    );
    ground.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Draws the ground of maps into pictures of them.
pub(super) struct Layer {
    pipeline: wgpu::RenderPipeline,
    smooth: wgpu::Sampler,
}

impl Layer {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("laying.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("open ground"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("corner"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("laid"),
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let smooth = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("open ground"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { pipeline, smooth }
    }

    /// Records the drawing of a map of `size` pixels, with the picture `ground` laid as `laid`
    /// says.
    pub(super) fn draw(
        &self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        encoder: &mut wgpu::CommandEncoder,
        (ground, laid): (&wgpu::TextureView, Laid),
        size: [u32; 2],
    ) -> Result<wgpu::TextureView, GlassViewError> {
        let [width, height] = size;
        if size.contains(&0) {
            return Err(GlassViewError::EmptyFrame { width, height });
        }
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let map = texture(device, "open map", size, usage);
        let map = map.create_view(&wgpu::TextureViewDescriptor::default());
        let bound = self.bound(device, queue, ground, laid);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("open ground"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &map,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bound, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        Ok(map)
    }

    fn bound(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        ground: &wgpu::TextureView,
        laid: Laid,
    ) -> wgpu::BindGroup {
        let bytes = laid.bytes();
        let place = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("open ground place"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&place, 0, &bytes);
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("open ground"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: place.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(ground),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.smooth),
                },
            ],
        })
    }
}

#[cfg(test)]
mod tests;
