//! The window surface and the GPU objects that draw to it.

use anyhow::Context;
use game::render::{Quality, ShaderSource};
use render::compose::{Composer, GameFrame};
use render::frame::Frame;
use render::gpu::Gpu;
use render::instance::SpriteInstance;
use render::pipeline::CLEAR_COLOR;
use render::present::Camera;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;
use winit::event_loop::ControlFlow;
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

/// What the event loop should do between frames: poll while the window can be drawn, but when it is minimized
/// (`hidden`) sleep until the next tick is due, so ticks keep running without spinning the CPU.
pub fn idle_control_flow(hidden: bool, now: Instant, tick_period: Duration) -> ControlFlow {
    if hidden {
        ControlFlow::WaitUntil(now + tick_period)
    } else {
        ControlFlow::Poll
    }
}

/// The limits to ask the window device for: wgpu's defaults when `offered` meets them, else the downlevel defaults
/// with the adapter's own texture sizes and alignments. The renderer also runs on WebGL2, so it needs no more than
/// that; the iOS simulator is one adapter below the defaults (F-140).
pub fn device_limits(offered: &wgpu::Limits) -> wgpu::Limits {
    let defaults = wgpu::Limits::default();
    if defaults.check_limits(offered) {
        return defaults;
    }
    let downlevel = wgpu::Limits::downlevel_defaults()
        .using_resolution(offered.clone())
        .using_alignment(offered.clone());
    if downlevel.check_limits(offered) {
        return downlevel;
    }
    wgpu::Limits::downlevel_webgl2_defaults()
        .using_resolution(offered.clone())
        .using_alignment(offered.clone())
}

pub struct Gfx {
    pub window: Arc<Window>,
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub gpu: Gpu,
    /// Draws every frame; its legacy renderer draws `present` and `present_frame`.
    pub composer: Composer,
    /// Window size in pixels; a zero side means minimized, and drawing is skipped.
    pub size: [u32; 2],
    pub lost: LostStreak,
    /// The clear colour (linear RGBA), `CLEAR_COLOR` unless a game asks for its own background.
    pub clear: [f64; 4],
    /// How long the last frame waited for the screen to take another, in nanoseconds.
    pub waited_ns: u64,
}

/// The surface format to configure and, when it is linear, the sRGB view to draw through, so the palette (linear
/// values from the shader) is encoded for display. An sRGB format in `available` is used directly (desktop, WebGL2);
/// a WebGPU canvas offers only linear formats but allows an sRGB view of `default`.
pub fn canvas_formats(
    available: &[wgpu::TextureFormat],
    default: wgpu::TextureFormat,
) -> (wgpu::TextureFormat, Option<wgpu::TextureFormat>) {
    if let Some(f) = available.iter().copied().find(|f| f.is_srgb()) {
        return (f, None);
    }
    let srgb = default.add_srgb_suffix();
    (default, (srgb != default).then_some(srgb))
}

impl Gfx {
    pub fn new(window: Arc<Window>, uncapped: bool) -> anyhow::Result<Gfx> {
        Gfx::with_shaders(window, uncapped, &[], None)
    }

    /// `new` with a composer for a game's shaders and its quality override.
    pub fn with_shaders(
        window: Arc<Window>,
        uncapped: bool,
        shaders: &[ShaderSource],
        quality: Option<Quality>,
    ) -> anyhow::Result<Gfx> {
        Gfx::open(window, uncapped, shaders, quality, false)
    }

    /// `with_shaders`, capped, on a device whose composer times the GPU where it can (`Composer::take_gpu_times`).
    pub fn timed(
        window: Arc<Window>,
        shaders: &[ShaderSource],
        quality: Option<Quality>,
    ) -> anyhow::Result<Gfx> {
        Gfx::open(window, false, shaders, quality, true)
    }

    fn open(
        window: Arc<Window>,
        uncapped: bool,
        shaders: &[ShaderSource],
        quality: Option<Quality>,
        timed: bool,
    ) -> anyhow::Result<Gfx> {
        let desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(window.clone()));
        // `VK_EXT_debug_utils` (`vkSetDebugUtilsObjectNameEXT`) crashes inside Android's `vulkan.ranchu.so`
        // and some vendor Vulkan drivers when labeling objects.
        #[cfg(target_os = "android")]
        let desc = wgpu::InstanceDescriptor {
            flags: wgpu::InstanceFlags::empty(),
            ..desc
        };
        let instance = wgpu::Instance::new(desc);
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .context("no GPU adapter can draw to the window")?;
        let descriptor = wgpu::DeviceDescriptor {
            required_features: render::gpu::compressed_features_for(&adapter)
                | match timed {
                    true => render::gpu_time::features(adapter.features()),
                    false => wgpu::Features::empty(),
                },
            required_limits: device_limits(&adapter.limits()),
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&descriptor))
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
        let mode_msg = format!(
            "present mode {:?}, surface format {:?}",
            config.present_mode, config.format
        );
        eprintln!("{mode_msg}");
        #[cfg(target_os = "android")]
        android_native::app::log_info(&mode_msg);
        surface.configure(&device, &config);
        let gpu = Gpu {
            instance,
            adapter,
            device,
            queue,
        };
        let adapter_msg = format!("adapter {}", gpu.adapter_summary());
        eprintln!("{adapter_msg}");
        #[cfg(target_os = "android")]
        android_native::app::log_info(&adapter_msg);
        let mut composer = Composer::new(&gpu, config.format, shaders, quality);
        composer.renderer().target_size = [config.width, config.height];
        if timed {
            composer.time_frames(&gpu);
        }
        Ok(Gfx {
            window,
            surface,
            config,
            gpu,
            composer,
            size: [size.width, size.height],
            lost: LostStreak::default(),
            clear: CLEAR_COLOR,
            waited_ns: 0,
        })
    }

    /// The window is minimized (a zero side): nothing can be drawn.
    pub fn is_hidden(&self) -> bool {
        self.size.contains(&0)
    }

    pub fn aspect(&self) -> f32 {
        self.size[0] as f32 / self.size[1] as f32
    }

    /// The control flow to set after a frame; see `idle_control_flow`.
    pub fn idle_flow(&self, now: Instant, tick_period: Duration) -> ControlFlow {
        idle_control_flow(self.is_hidden(), now, tick_period)
    }

    /// Draws `instances` to the window and presents; see `present_frame`.
    pub fn present(
        &mut self,
        camera: &Camera,
        instances: &[SpriteInstance],
    ) -> anyhow::Result<bool> {
        self.present_with(|c, gpu, encoder, view, clear, _| {
            c.renderer()
                .draw(gpu, encoder, view, camera, instances, clear)
        })
    }

    /// Draws `frame` to the window and presents. Returns whether a frame was presented: false for a minimized
    /// window or a surface that was outdated, lost (it is recreated, and errors after repeated losses) or busy.
    pub fn present_frame(&mut self, camera: &Camera, frame: &Frame) -> anyhow::Result<bool> {
        self.present_with(|c, gpu, encoder, view, clear, _| {
            c.renderer()
                .draw_frame(gpu, encoder, view, camera, frame, clear)
        })
    }

    /// Draws a game frame through the composer to the window and presents; returns as `present_frame` does.
    pub fn present_game(&mut self, frame: &GameFrame) -> anyhow::Result<bool> {
        self.present_with(|c, gpu, encoder, view, _, size| {
            c.draw(gpu, encoder, view, size, frame);
        })
    }

    fn present_with(
        &mut self,
        draw: impl FnOnce(
            &mut Composer,
            &Gpu,
            &mut wgpu::CommandEncoder,
            &wgpu::TextureView,
            [f64; 4],
            [u32; 2],
        ),
    ) -> anyhow::Result<bool> {
        if self.is_hidden() {
            return Ok(false);
        }
        let asked = Instant::now();
        let taken = self.surface.get_current_texture();
        self.waited_ns = u64::try_from(asked.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let (frame, suboptimal) = match taken {
            wgpu::CurrentSurfaceTexture::Success(f) => (f, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => (f, true),
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.gpu.device, &self.config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.recreate_surface()?;
                return Ok(false);
            }
            _ => {
                // A browser cannot sleep a thread; it simply tries again on the next frame.
                #[cfg(not(target_arch = "wasm32"))]
                std::thread::sleep(Duration::from_millis(1));
                return Ok(false);
            }
        };
        self.lost.reset();
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: self.config.view_formats.first().copied(),
            ..Default::default()
        });
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        let size = [self.config.width, self.config.height];
        draw(
            &mut self.composer,
            &self.gpu,
            &mut encoder,
            &view,
            self.clear,
            size,
        );
        self.gpu.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.gpu.queue.present(frame);
        if suboptimal {
            self.surface.configure(&self.gpu.device, &self.config);
        }
        Ok(true)
    }

    pub fn resize(&mut self, size: [u32; 2]) {
        self.size = size;
        if size[0] > 0 && size[1] > 0 {
            self.config.width = size[0];
            self.config.height = size[1];
            self.surface.configure(&self.gpu.device, &self.config);
            self.composer.renderer().target_size = size;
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
