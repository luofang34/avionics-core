// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A display unit's picture on the CPU.
//!
//! What the program shows is for the screen alone, so the display offers no copy of its picture.
//! A test shows it to a camera that can be read.

use sim_core::SensorIntrinsics;
use sim_render::{
    APERTURE_COLOUR_FORMAT, CompositorPass, CompositorTarget, OffscreenAperture, OverlayQuad,
    PinholeProjection, ViewportRect,
};

/// The device of a test and its queue.
type Gpu<'a> = (&'a wgpu::Device, &'a wgpu::Queue);

/// The tightly packed RGBA rows of `screen`, which is `size` pixels large, top first.
pub(super) fn rgba(
    (device, queue): Gpu<'_>,
    screen: &wgpu::TextureView,
    size: [u32; 2],
) -> Vec<u8> {
    let [width, height] = size;
    let intrinsics = SensorIntrinsics {
        width,
        height,
        fx: f64::from(width),
        fy: f64::from(width),
        cx: f64::from(width) / 2.0,
        cy: f64::from(height) / 2.0,
    };
    let projection = PinholeProjection::new(intrinsics, 1.0).expect("a camera");
    let camera = OffscreenAperture::new(device, projection).expect("a target");
    let pass = pollster::block_on(CompositorPass::new(device, APERTURE_COLOUR_FORMAT));
    let mut encoder = device.create_command_encoder(&Default::default());
    // Only frames the target, for the reader copies its depth too.
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: camera.depth_view(),
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    });
    pass.expect("a compositor").encode(
        device,
        queue,
        &mut encoder,
        CompositorTarget {
            view: camera.colour_view(),
            clear: Some(wgpu::Color::BLACK),
            size_px: size,
        },
        &[OverlayQuad::vector_overlay(ViewportRect::FULL, screen)],
    );
    queue.submit([encoder.finish()]);
    let image = camera.read_blocking(device, queue).expect("it reads back");
    image.rgba8
}

/// A map's picture of one `colour`.
pub(super) fn plain((device, queue): Gpu<'_>, [r, g, b]: [f64; 3]) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("a map"),
        size: wgpu::Extent3d {
            width: 8,
            height: 8,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    queue.submit([encoder.finish()]);
    view
}
