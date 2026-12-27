//! Asynchronous GPU setup for a canvas: the browser cannot block on the adapter request.

use anyhow::Context;
use game::render::ShaderSource;
use render::compose::Composer;
use render::gpu::Gpu;
use runtime::gfx::{Gfx, LostStreak};
use std::sync::Arc;
use winit::window::Window;

/// Opens the surface for `window`'s canvas, a device (WebGPU when the browser has it, else WebGL2) and the sprite
/// renderer, as `Gfx::new` does on the desktop.
pub async fn init_gfx(window: Arc<Window>, shaders: &[ShaderSource]) -> anyhow::Result<Gfx> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let surface = instance.create_surface(window.clone())?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .context("no WebGPU or WebGL2 adapter can draw to the canvas")?;
    let required_limits = if adapter.get_info().backend == wgpu::Backend::Gl {
        render::gpu::web_limits(&adapter.limits())
    } else {
        wgpu::Limits::default()
    };
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            required_features: render::gpu::compressed_features_for(&adapter),
            required_limits,
            ..Default::default()
        })
        .await
        .context("could not open a GPU device")?;
    let size = window.inner_size();
    let caps = surface.get_capabilities(&adapter);
    let mut config = surface
        .get_default_config(&adapter, size.width.max(1), size.height.max(1))
        .context("the canvas surface is not supported by the adapter")?;
    let (format, view) = runtime::gfx::canvas_formats(&caps.formats, config.format);
    config.format = format;
    config.view_formats = view.into_iter().collect();
    surface.configure(&device, &config);
    let gpu = Gpu {
        instance,
        adapter,
        device,
        queue,
    };
    let mut composer = Composer::new(&gpu, view.unwrap_or(format), shaders, None);
    composer.renderer().target_size = [config.width, config.height];
    Ok(Gfx {
        window,
        surface,
        config,
        gpu,
        composer,
        size: [size.width, size.height],
        lost: LostStreak::default(),
        clear: render::pipeline::CLEAR_COLOR,
        waited_ns: 0,
    })
}
