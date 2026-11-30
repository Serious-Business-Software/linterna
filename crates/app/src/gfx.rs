//! The window surface and the GPU objects that draw to it.

use anyhow::Context;
use render::gpu::Gpu;
use render::pipeline::SpriteRenderer;
use std::sync::Arc;
use winit::window::Window;

/// `Immediate` if the display offers it, else `Mailbox`, else `Fifo`; always `Fifo` when capped.
pub fn pick_present_mode(offered: &[wgpu::PresentMode], uncapped: bool) -> wgpu::PresentMode {
    [wgpu::PresentMode::Immediate, wgpu::PresentMode::Mailbox]
        .into_iter()
        .find(|m| uncapped && offered.contains(m))
        .unwrap_or(wgpu::PresentMode::Fifo)
}

/// Consecutive frames the surface came back `Lost`; recreating it is tried a few times before giving up.
#[derive(Default)]
pub struct LostStreak(u32);

impl LostStreak {
    const MAX: u32 = 3;

    /// Counts one more `Lost` and returns true once it has happened more than 3 times in a row.
    pub fn hit(&mut self) -> bool {
        self.0 += 1;
        self.0 > Self::MAX
    }

    pub fn reset(&mut self) {
        self.0 = 0;
    }
}

pub struct Gfx {
    pub window: Arc<Window>,
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub gpu: Gpu,
    pub renderer: SpriteRenderer,
    /// Window size in pixels; a zero side means minimized, and drawing is skipped.
    pub size: [u32; 2],
    pub lost: LostStreak,
}

impl Gfx {
    pub fn new(window: Arc<Window>, uncapped: bool) -> anyhow::Result<Gfx> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .context("no GPU adapter can draw to the window")?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .context("could not open a GPU device")?;
        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("the surface is not supported by the adapter")?;
        if let Some(f) = caps.formats.iter().copied().find(|f| f.is_srgb()) {
            config.format = f;
        }
        config.present_mode = pick_present_mode(&caps.present_modes, uncapped);
        eprintln!(
            "present mode {:?}, surface format {:?}",
            config.present_mode, config.format
        );
        surface.configure(&device, &config);
        let gpu = Gpu {
            instance,
            adapter,
            device,
            queue,
        };
        eprintln!("adapter {}", gpu.adapter_summary());
        let mut renderer = SpriteRenderer::new(&gpu, config.format);
        renderer.target_size = [config.width, config.height];
        Ok(Gfx {
            window,
            surface,
            config,
            gpu,
            renderer,
            size: [size.width, size.height],
            lost: LostStreak::default(),
        })
    }

    pub fn resize(&mut self, size: [u32; 2]) {
        self.size = size;
        if size[0] > 0 && size[1] > 0 {
            self.config.width = size[0];
            self.config.height = size[1];
            self.surface.configure(&self.gpu.device, &self.config);
            self.renderer.target_size = size;
        }
    }

    /// The surface was lost: makes a new one for the window and configures it. Errors after 4 losses in a row.
    pub fn recreate_surface(&mut self) -> anyhow::Result<()> {
        anyhow::ensure!(!self.lost.hit(), "the window surface was lost repeatedly");
        self.surface = self.gpu.instance.create_surface(self.window.clone())?;
        self.surface.configure(&self.gpu.device, &self.config);
        Ok(())
    }
}
