//! The composer: draws a game frame and its render plan. A legacy frame (Fixed rule 2) draws straight to the output
//! as the sprite renderer always has; any other frame draws pass by pass into an `Rgba8UnormSrgb` scene texture,
//! which the last pass copies into the output (a window surface or a texture to read back).

use crate::chain::Chain;
use crate::draw_list::camera_for_view_in;
use crate::frame::{
    Frame, build_frame_items_on_with, build_frame_on_with, draw_order, screen_camera,
    screen_camera_in,
};
use crate::gpu::Gpu;
use crate::gpu_time::GpuTimer;
use crate::light::begin_timed;
use crate::material::Materials;
use crate::pipeline::{OFFSCREEN_FORMAT, SpriteRenderer, clear_color, make_pipeline};
use crate::plan::uniforms::{fx_to_f32, rgba_linear_premultiplied};
use crate::plan::{
    BackendKind, DeviceCaps, Owner, Pass, PlanWarning, WarnOnce, default_quality, frame_runs,
    items, lights_in, occluders, resolve_for, target_lists,
};
use crate::pool::{Pool, Slot, copy_rect, slot};
use crate::present::Camera;
use crate::scope::Made;
use crate::shader::{ShaderError, ShaderSet, ShaderState};
use crate::video::{VideoDraw, VideoSlots, video_slots};
use game::render::{Detail, Filter, Quality, ShaderSource, TargetContent, TargetId};
use game::{DrawList, Fx, Screen, ScreenSetup, WorldPos};
pub use render_core::game_frame::{FrameReport, GameFrame};
use wgpu::util::DeviceExt;

/// What plan resolution needs to know about `gpu`'s device.
pub fn device_caps(gpu: &Gpu) -> DeviceCaps {
    let backend = backend_kind(gpu.adapter.get_info().backend);
    let float = gpu
        .adapter
        .get_texture_format_features(wgpu::TextureFormat::Rgba16Float);
    let float_render = float_renders(&float);
    let max_texture_side = gpu.device.limits().max_texture_dimension_2d;
    DeviceCaps {
        max_texture_side,
        float_render,
        backend,
    }
}

/// The kind of a wgpu backend, as quality defaults read it: `Gl` is WebGL2 in a browser (and OpenGL ES elsewhere).
pub fn backend_kind(backend: wgpu::Backend) -> BackendKind {
    use wgpu::Backend as B;
    match backend {
        B::Metal => BackendKind::Metal,
        B::Vulkan => BackendKind::Vulkan,
        B::Dx12 => BackendKind::Dx12,
        B::Gl => BackendKind::Gl,
        B::BrowserWebGpu => BackendKind::BrowserWebGpu,
        _ => BackendKind::Other,
    }
}

/// Whether a format with `features` can hold the light buffer and a post chain's steps: the light pass blends into
/// it, and bloom filters it as well as rendering to it.
pub fn float_renders(features: &wgpu::TextureFormatFeatures) -> bool {
    let flags =
        wgpu::TextureFormatFeatureFlags::FILTERABLE | wgpu::TextureFormatFeatureFlags::BLENDABLE;
    features
        .allowed_usages
        .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        && features.flags.contains(flags)
}

/// The format of the light buffer and of a post chain's steps: half floats, or `Rgba8Unorm` on a device that cannot
/// render to them (WebGL2 without `EXT_color_buffer_float`).
pub fn effect_format(caps: &DeviceCaps) -> wgpu::TextureFormat {
    if caps.float_render {
        wgpu::TextureFormat::Rgba16Float
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    }
}

/// Draws game frames into one output format: a window's surface format, or `OFFSCREEN_FORMAT` for captures.
pub struct Composer {
    format: wgpu::TextureFormat,
    quality: Quality,
    /// The override it was made with.
    #[cfg(feature = "d3")]
    asked: Option<Quality>,
    detail: Detail,
    caps: DeviceCaps,
    /// Draws legacy frames straight to the output, and everything else when the output is `OFFSCREEN_FORMAT`.
    renderer: SpriteRenderer,
    #[cfg(feature = "d3")]
    d3: crate::d3::Renderer3d,
    /// Draws into the composer's textures when the output format differs, made on the first frame that needs it.
    scene_renderer: Option<SpriteRenderer>,
    /// The atlas pages last swapped in (`replace_atlas_pages`) and the atlas they replace, for a scene renderer made
    /// after the swap.
    swap: Option<(&'static game::Atlas, Vec<Vec<u8>>)>,
    copy: wgpu::RenderPipeline,
    /// The same nearest copy into a pool texture, for `Resolution::Fixed`.
    upscale: wgpu::RenderPipeline,
    copy_layout: wgpu::BindGroupLayout,
    scene: Option<Slot>,
    /// Target textures, and the area-sized copies a post chain runs on.
    pool: Pool,
    chain: Chain,
    /// The game's material pipelines.
    materials: Materials,
    frame: Frame,
    warned: WarnOnce,
    shaders: ShaderSet,
    /// The video textures of the frame last drawn.
    video: VideoSlots,
    /// Shader failures already printed, so each prints once for the life of the composer.
    printed: Vec<String>,
    /// On the web, where stderr goes nowhere, what was printed since the player last took it for the console.
    unread: Vec<String>,
    #[cfg(not(feature = "d3"))]
    said_no_3d: bool,
    /// The covered fraction of the output at the left, top, right and bottom (`set_safe_area`).
    safe: [f32; 4],
    /// The game's screen and the device's insets (`set_screen`).
    screen: ScreenSetup,
    timer: Option<GpuTimer>,
}

impl Composer {
    /// A composer drawing into `output_format`. `quality` is the game's or player's override; without one the
    /// device decides (`default_quality`).
    pub fn new(
        gpu: &Gpu,
        output_format: wgpu::TextureFormat,
        shaders: &[ShaderSource],
        quality: Option<Quality>,
    ) -> Composer {
        let caps = device_caps(gpu);
        #[cfg(feature = "d3")]
        let asked = quality;
        let quality = quality.unwrap_or_else(|| default_quality(&caps, std::env::consts::OS));
        let device = &gpu.device;
        let copy_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composer copy"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&copy_layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/compose.wgsl"));
        let copy = make_pipeline(device, &layout, &shader, 0, &[], output_format.into());
        let upscale = make_pipeline(device, &layout, &shader, 0, &[], OFFSCREEN_FORMAT.into());
        let mut composer = Composer {
            format: output_format,
            quality,
            #[cfg(feature = "d3")]
            asked,
            detail: Detail::Full,
            caps,
            renderer: SpriteRenderer::new(gpu, output_format),
            #[cfg(feature = "d3")]
            d3: crate::d3::Renderer3d::new(gpu, OFFSCREEN_FORMAT),
            scene_renderer: None,
            swap: None,
            copy,
            upscale,
            copy_layout,
            scene: None,
            pool: Pool::default(),
            chain: Chain::new(gpu),
            materials: Materials::new(gpu),
            frame: Frame::default(),
            warned: WarnOnce::default(),
            shaders: ShaderSet::new(shaders),
            video: VideoSlots::default(),
            printed: Vec::new(),
            unread: Vec::new(),
            #[cfg(not(feature = "d3"))]
            said_no_3d: false,
            safe: [0.0; 4],
            screen: ScreenSetup::default(),
            timer: None,
        };
        composer.renderer.set_quality(quality);
        composer.chain.sync(gpu, &composer.shaders);
        composer.materials.sync(gpu, &composer.shaders);
        for (_, state) in composer.status() {
            if let ShaderState::FellBack(e) = state {
                composer.note(&e);
            }
        }
        composer
    }

    /// Every registered shader and where it stands, sorted by name: a shader whose pipeline failed has fallen back.
    pub fn status(&self) -> Vec<(String, ShaderState)> {
        let mut status = self.shaders.status();
        for (name, state) in &mut status {
            let material = self.materials.pipelines.get(name.as_str());
            let custom = self.chain.custom.get(name.as_str());
            let error = custom.and_then(Made::error);
            if let Some(e) = error.or(material.and_then(|r| r.as_ref().err())) {
                *state = ShaderState::FellBack(e.clone());
            } else if custom.is_some_and(Made::is_pending)
                || self.materials.pending.contains_key(name.as_str())
            {
                *state = ShaderState::Pending;
            }
        }
        status
    }

    /// Makes every built-in post pipeline now and reports where each stands, sorted by name: on the web a pipeline
    /// is `Pending` until its error scope resolves.
    pub fn engine_status(&mut self, gpu: &Gpu) -> Vec<(String, ShaderState)> {
        self.chain.builtin_status(gpu)
    }

    /// The game's shaders; pipelines follow a replaced or reverted shader from the next frame.
    pub fn shaders_mut(&mut self) -> &mut ShaderSet {
        &mut self.shaders
    }

    /// Test hook: from now on the pipeline of shader `name` fails inside its error scope, as a driver's refusal
    /// would, and the game's pipelines are made again.
    pub fn force_pipeline_error(&mut self, gpu: &Gpu, name: &str) {
        self.chain.break_pipeline(gpu, &self.shaders, name);
        self.materials.break_pipeline(gpu, &self.shaders, name);
    }

    /// Whether materials that are unknown or failed draw with the engine's magenta error material instead of
    /// plainly, from the next frame on (Fixed rule 10). Hot reload turns it on while its `ShaderWatch` is active (R-5).
    pub fn show_material_errors(&mut self, on: bool) {
        self.materials.show_errors = on;
    }

    /// Prints a shader failure the first time this composer meets it, and gives its text.
    fn note(&mut self, error: &ShaderError) -> String {
        let text = error.to_string();
        if !self.printed.contains(&text) {
            self.print(format!("render: {text}"));
            self.printed.push(text.clone());
        }
        text
    }

    /// Fits the game's view inside the safe part of the output from the next frame on, `safe` being the covered
    /// fraction at the left, top, right and bottom, such as a phone's camera housing and home indicator. The world
    /// still fills the output. It moves the implicit camera only (`Pass::projection_in`); the pointer maps through
    /// the same camera with `plan::pointer_camera_in`. Zero, the default, draws as before.
    pub fn set_safe_area(&mut self, safe: [f32; 4]) {
        self.safe = safe;
    }

    /// Times the GPU's work on each frame from now on, except legacy frames. Reads the times with
    /// [`Composer::take_gpu_times`]. Does nothing on a device without timestamps (`gpu_time::features`).
    pub fn time_frames(&mut self, gpu: &Gpu) {
        self.timer = GpuTimer::new(gpu);
    }

    /// Moves the GPU times of the frames that have finished since the last call into `into`, oldest first, in
    /// nanoseconds. False when this composer does not time frames.
    pub fn take_gpu_times(&mut self, gpu: &Gpu, into: &mut Vec<u64>) -> bool {
        if let Some(timer) = self.timer.as_mut() {
            timer.take(gpu, into);
        }
        self.timer.is_some()
    }

    #[cfg(feature = "d3")]
    pub fn d3(&self) -> &crate::d3::Renderer3d {
        &self.d3
    }

    #[cfg(feature = "d3")]
    pub fn d3_mut(&mut self) -> &mut crate::d3::Renderer3d {
        &mut self.d3
    }

    /// Output pixels per virtual pixel in a texture of `out` belonging to an output of `size` (`LnFrame::virtual_px`):
    /// its height over 720 for the landscape screen, the placed frame's height over the screen's otherwise (E5
    /// rule 6).
    fn virtual_px(&self, size: [u32; 2], out: [u32; 2]) -> f32 {
        let screen = self.screen.screen;
        if screen == Screen::LANDSCAPE {
            return (f64::from(out[1]) / 720.0) as f32;
        }
        let frame = self.screen.scaled(size, out).place(out).rect;
        (f64::from(frame[3]) / f64::from(screen.size[1])) as f32
    }

    /// Places the game's screen from the next frame on (E5 rule 5), with the device's insets in output pixels. Both
    /// renderers get it; the landscape screen with no insets, the default, draws as before.
    pub fn set_screen(&mut self, setup: ScreenSetup) {
        self.screen = setup;
        self.renderer.set_screen(setup);
        if let Some(r) = self.scene_renderer.as_mut() {
            r.set_screen(setup);
        }
    }

    /// Every video item of the frame last drawn, in draw order, with its texture slot or why it drew nothing.
    pub fn videos(&self) -> &[VideoDraw] {
        &self.video.draws
    }

    /// What plan resolution knows about this composer's device.
    pub fn caps(&self) -> DeviceCaps {
        self.caps
    }

    /// How much of the 3D picture to draw from the next frame on. `Full` until this is called.
    pub fn set_detail(&mut self, detail: Detail) {
        self.detail = detail;
        #[cfg(feature = "d3")]
        {
            self.d3.detail = detail;
        }
    }

    pub fn detail(&self) -> Detail {
        self.detail
    }

    /// The quality tier chosen when the composer was made.
    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// Swaps the drawing atlas's pages (`SpriteRenderer::replace_atlas_pages`), checked against the atlas the
    /// legacy renderer drew (the scene renderer's before the legacy one has drawn). Both renderers, the scene renderer
    /// included when it is made later, draw them whenever they draw that atlas. An error when no atlas has drawn yet
    /// or the pages do not fit it, keeping the pages drawing.
    pub fn replace_atlas_pages(&mut self, pages: Vec<Vec<u8>>) -> anyhow::Result<()> {
        let checker = match self.scene_renderer.as_mut() {
            Some(scene) if self.renderer.atlas().is_none() => scene,
            _ => &mut self.renderer,
        };
        checker.replace_atlas_pages(pages.clone())?;
        let Some(atlas) = checker.atlas() else {
            anyhow::bail!("no atlas has drawn yet");
        };
        self.renderer.adopt_pages(atlas, pages.clone());
        if let Some(scene) = self.scene_renderer.as_mut() {
            scene.adopt_pages(atlas, pages.clone());
        }
        self.swap = Some((atlas, pages));
        Ok(())
    }

    /// The renderer that draws legacy frames straight to the output.
    pub fn renderer(&mut self) -> &mut SpriteRenderer {
        &mut self.renderer
    }

    /// Records `frame` for `output`, a view of `size` pixels in the composer's format, and reports how it was drawn.
    /// A legacy frame records `SpriteRenderer::draw_frame` into `encoder`. Otherwise each pass is submitted as it is
    /// drawn and only the copy into `output` goes into `encoder`, so submit it after. Never fails: whatever the plan
    /// asks for that cannot be drawn is a warning.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        output: &wgpu::TextureView,
        size: [u32; 2],
        frame: &GameFrame,
    ) -> FrameReport {
        let clear = clear_color(frame.background);
        self.video = video_slots(frame.curr, frame.videos);
        #[cfg(feature = "d3")]
        if !frame.has_3d() {
            self.d3.finish_generated_frame();
            self.d3.release_lighting();
        }
        if frame.is_legacy() {
            let aspect = size[0] as f32 / size[1] as f32;
            let camera = camera_for_view_in(&frame.view, aspect, self.safe);
            let (screen, _) = screen_camera_in(&self.screen, size);
            let (prev, curr) = (frame.prev, frame.curr);
            build_frame_on_with(
                prev,
                curr,
                frame.alpha,
                [&camera, &screen],
                frame.videos,
                &mut self.frame,
            );
            let undrawn = std::mem::take(&mut self.frame.undrawn_text);
            self.report_undrawn(&undrawn);
            self.frame.ambient = frame.ambient;
            self.frame.ambient_scale = frame.plan.ambient_scale_mode();
            self.frame.light_height = fx_to_f32(frame.plan.light_height_fraction());
            let quality = frame.plan.quality_override().unwrap_or(self.quality);
            self.renderer.set_quality(quality);
            self.renderer.target_size = size;
            if self.past_frame(gpu, output, size, frame, &camera) {
                return FrameReport {
                    legacy_path: true,
                    ..FrameReport::default()
                };
            }
            let f = &self.frame;
            self.renderer
                .draw_frame(gpu, encoder, output, &camera, f, clear);
            return FrameReport {
                legacy_path: true,
                ..FrameReport::default()
            };
        }
        let quality = frame.plan.quality_override().unwrap_or(self.quality);
        let (resolved, mut warnings) =
            resolve_for(frame.plan, size, &self.caps, quality, &self.screen);
        self.chain.sync(gpu, &self.shaders);
        self.materials.sync(gpu, &self.shaders);
        self.chain.quality = quality;
        let scene_size = resolved.scene();
        let out_px = size;
        if self.scene.as_ref().is_none_or(|s| s.size != scene_size) {
            self.scene = Some(slot(gpu, scene_size));
        }
        let Some(scene) = self.scene.clone() else {
            return FrameReport::default();
        };
        if let Some(timer) = self.timer.as_mut() {
            timer.begin(gpu);
        }
        let first = self.timer.as_ref().and_then(GpuTimer::first);
        fill_timed(gpu, &scene.view, clear, first);
        #[cfg(not(feature = "d3"))]
        if frame.has_3d() && !std::mem::replace(&mut self.said_no_3d, true) {
            self.print(
                "render: 3D is left out, since this build is without the d3 feature".to_owned(),
            );
        }
        #[cfg(feature = "d3")]
        if frame.has_3d() {
            let asked = frame.plan.quality_override().or(self.asked);
            let reduced = asked == Some(Quality::Reduced);
            self.d3
                .render_game_frame(gpu, &scene.view, scene_size, frame, reduced);
            let mut lines = self.d3.take_generated_messages();
            lines.append(&mut self.d3.take_lighting_messages());
            lines.append(&mut self.d3.take_model_messages());
            lines.append(&mut self.d3.take_splat_messages());
            for line in lines {
                self.print(line);
            }
        }
        let mut current = scene.clone();
        let out_size = [i64::from(size[0]), i64::from(size[1]), 0, 0];
        self.pool.recycle();
        let mut drawn: Vec<(TargetId, Slot, Filter)> = Vec::new();
        for chain in resolved.passes().chunk_by(same_chain) {
            let pass = &chain[0];
            match pass {
                Pass::Target {
                    id,
                    size,
                    content,
                    ambient,
                    clear,
                    filter,
                    ..
                } => {
                    let target = self.pool.take(gpu, *size);
                    fill(
                        gpu,
                        &target.view,
                        rgba_linear_premultiplied(*clear).map(f64::from),
                    );
                    let lists = match content {
                        TargetContent::Layers(_) => Some((frame.prev, frame.curr)),
                        TargetContent::List => target_lists(frame.prev_plan, frame.plan, *id),
                    };
                    if let (Some((prev, curr)), Some(camera)) =
                        (lists, pass.projection_in(&frame.view, self.safe))
                    {
                        let mut idx = items(&resolved, pass, curr, &mut warnings);
                        idx.extend(lights_in(pass, curr, &frame.view, self.safe));
                        idx.extend(occluders(curr));
                        let [w, h] = *size;
                        let pixels = Camera {
                            // The target's centre: `w * 32768` is `w / 2` units in 16.16 fixed point.
                            center: WorldPos::from_units(
                                Fx(w as i32 * 32768),
                                Fx(h as i32 * 32768),
                            ),
                            half_extent_units: [w as f32 / 2.0, h as f32 / 2.0],
                        };
                        let ambient = ambient.unwrap_or(frame.ambient);
                        let job = Job {
                            lists: [prev, curr],
                            idx,
                            cameras: [camera, pixels],
                            areas: [[0, 0, w, h]; 2],
                            clip_frame: None,
                            ambient,
                        };
                        let game = (frame, self.virtual_px(out_px, scene_size));
                        self.world(gpu, &target, job, game, &drawn);
                    }
                    drawn.push((*id, target, *filter));
                }
                Pass::Camera {
                    rect,
                    ambient,
                    clear,
                    ..
                } => {
                    let Some(camera) = pass.projection_in(&frame.view, self.safe) else {
                        continue;
                    };
                    let mut idx = items(&resolved, pass, frame.curr, &mut warnings);
                    if frame.has_3d() && idx.is_empty() {
                        continue;
                    }
                    if let Some(c) = clear {
                        // A clear replaces the rectangle: a pool texture of its size cleared, then copied in.
                        let fill_tex = self.pool.take(gpu, [rect[2], rect[3]]);
                        fill(
                            gpu,
                            &fill_tex.view,
                            rgba_linear_premultiplied(*c).map(f64::from),
                        );
                        let mut enc = gpu.device.create_command_encoder(&Default::default());
                        copy_rect(
                            &mut enc,
                            &fill_tex,
                            [0, 0, rect[2], rect[3]],
                            &scene,
                            [rect[0], rect[1]],
                        );
                        gpu.queue.submit([enc.finish()]);
                    }
                    idx.extend(lights_in(pass, frame.curr, &frame.view, self.safe));
                    idx.extend(occluders(frame.curr));
                    let lists = [frame.prev, frame.curr];
                    let ambient = ambient.unwrap_or(frame.ambient);
                    let job = Job {
                        lists,
                        idx,
                        cameras: [camera, screen_camera()],
                        areas: [*rect; 2],
                        clip_frame: None,
                        ambient,
                    };
                    let game = (frame, self.virtual_px(out_px, scene_size));
                    self.world(gpu, &scene, job, game, &drawn);
                }
                Pass::Screen { rect } => {
                    let idx = items(&resolved, pass, frame.curr, &mut warnings);
                    let runs = self.runs(frame.curr, idx, size);
                    for (past, idx) in runs {
                        if idx.is_empty() || rect[2] == 0 || rect[3] == 0 {
                            continue;
                        }
                        let hud = current.size;
                        let mut setup = self.screen.scaled(size, hud);
                        setup.screen.bleed |= past;
                        let (screen, viewport) = screen_camera_in(&setup, hud);
                        let bleed = setup.screen.bleed.then_some([0, 0, hud[0], hud[1]]);
                        let areas = match bleed {
                            Some(all) => [all, viewport],
                            None => [*rect; 2],
                        };
                        let job = Job {
                            lists: [frame.prev, frame.curr],
                            idx,
                            cameras: [screen; 2],
                            areas,
                            clip_frame: Some((*rect, setup.screen.size, bleed)),
                            ambient: 255,
                        };
                        let game = (frame, self.virtual_px(out_px, current.size));
                        self.world(gpu, &current, job, game, &drawn);
                    }
                }
                Pass::Upscale { rect, .. } => {
                    let out = self.pool.take(gpu, size);
                    let mut enc = gpu.device.create_command_encoder(&Default::default());
                    let [r, g, b, a] = clear;
                    let (pipeline, bars) = (&self.upscale, wgpu::Color { r, g, b, a });
                    let place = [*rect, out_size];
                    let to = (&out.view, None);
                    self.copy_into(gpu, &mut enc, pipeline, to, &current, place, bars);
                    gpu.queue.submit([enc.finish()]);
                    current = out;
                }
                Pass::Post { owner, area, .. } => {
                    // Camera, World and Final chains run on the texture being drawn (the scene, or the output
                    // sized texture after an upscale), a target's on that target.
                    let (on, out) = match owner {
                        Owner::Target(id) => match drawn.iter().rfind(|d| d.0 == *id) {
                            Some(d) => (d.1.clone(), scene_size),
                            None => continue,
                        },
                        _ => (current.clone(), current.size),
                    };
                    let px = self.virtual_px(out_px, out);
                    let setup = self.screen.scaled(out_px, out);
                    let placed = setup.screen != Screen::LANDSCAPE;
                    self.chain.screen = placed.then_some((setup, out));
                    let (pool, at) = (&mut self.pool, (&on, *area));
                    self.chain.run(gpu, pool, at, chain, (frame, px), &drawn);
                }
                Pass::Output { .. } => {
                    let whole = [[0, 0, out_size[0], out_size[1]], out_size];
                    let black = wgpu::Color::BLACK;
                    let to = (output, self.timer.as_ref().and_then(GpuTimer::last));
                    self.copy_into(gpu, encoder, &self.copy, to, &current, whole, black);
                    if let Some(timer) = self.timer.as_mut() {
                        timer.finish();
                    }
                }
            }
        }
        let dropped = self.materials.dropped.drain(..);
        warnings.extend(dropped.map(PlanWarning::MaterialDropped));
        let mut report = self.report(warnings);
        let mut failed = std::mem::take(&mut self.chain.fallbacks);
        failed.append(&mut self.materials.fallbacks);
        for e in failed {
            let text = self.note(&e);
            if !report.fallbacks.contains(&text) {
                report.fallbacks.push(text);
            }
        }
        report
    }

    /// Draws `job` of `game` into `target`, with the targets `drawn` so far, and submits. `game` carries the height of
    /// the output `target` belongs to, which sets the virtual pixel size of materials.
    fn world(
        &mut self,
        gpu: &Gpu,
        target: &Slot,
        job: Job,
        (game, out_height): (&GameFrame, f32),
        drawn: &[(TargetId, Slot, Filter)],
    ) {
        let mut f = std::mem::take(&mut self.frame);
        let cameras = [&job.cameras[0], &job.cameras[1]];
        build_frame_items_on_with(
            job.lists,
            &job.idx,
            game.alpha,
            cameras,
            game.videos,
            &mut f,
        );
        let undrawn = std::mem::take(&mut f.undrawn_text);
        self.report_undrawn(&undrawn);
        let chain = &mut self.chain;
        let mut extra = |t| chain.texture(gpu, t, drawn);
        let shade = self
            .materials
            .shade(gpu, &f, (game, out_height), &mut extra);
        f.ambient = job.ambient;
        f.ambient_scale = game.plan.ambient_scale_mode();
        f.light_height = fx_to_f32(game.plan.light_height_fraction());
        let r = match self.format == OFFSCREEN_FORMAT {
            true => &mut self.renderer,
            false => self.scene_renderer.get_or_insert_with(|| {
                let mut r = SpriteRenderer::new(gpu, OFFSCREEN_FORMAT);
                if let Some((atlas, pages)) = &self.swap {
                    r.adopt_pages(atlas, pages.clone());
                }
                r
            }),
        };
        let views: Vec<_> = drawn.iter().map(|(id, s, f)| (*id, &s.view, *f)).collect();
        r.set_quality(self.chain.quality);
        r.set_targets(gpu, &views);
        r.set_video_sharp(game.videos.is_some_and(|v| v.sharp()));
        r.set_video_textures(gpu, &self.video.frames);
        r.shade = Some(shade);
        r.target_size = target.size;
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        r.clip_frame = job.clip_frame;
        r.draw_in(
            gpu,
            &mut enc,
            &target.view,
            &job.cameras[0],
            &f,
            None,
            job.areas,
        );
        gpu.queue.submit([enc.finish()]);
        self.frame = f;
    }

    /// The runs `order` is drawn in on an output of `size` (`frame_runs`): one when the game's frame ends nowhere
    /// that shows, because it bleeds or fills the output.
    fn runs(&self, list: &DrawList, order: Vec<usize>, size: [u32; 2]) -> Vec<(bool, Vec<usize>)> {
        let whole = self.screen.place(size).rect == [0, 0, size[0], size[1]];
        if self.screen.screen.bleed || whole {
            return vec![(false, order)];
        }
        frame_runs(list, order, self.screen.screen.size)
    }

    /// Draws a legacy frame whose touch controls leave the game's frame, each run submitted by itself because they
    /// share the renderer's buffers. False, with nothing drawn, for any other frame.
    fn past_frame(
        &mut self,
        gpu: &Gpu,
        output: &wgpu::TextureView,
        size: [u32; 2],
        frame: &GameFrame,
        camera: &Camera,
    ) -> bool {
        let list = frame.curr;
        if !(0..list.items().len()).any(|i| list.is_past_frame(i)) {
            return false;
        }
        let runs = self.runs(list, draw_order(list), size);
        if runs.len() < 2 {
            return false;
        }
        let whole = [0, 0, size[0], size[1]];
        for (n, (past, idx)) in runs.into_iter().enumerate() {
            let mut setup = self.screen;
            setup.screen.bleed |= past;
            let (screen, viewport) = screen_camera_in(&setup, size);
            let (lists, cameras) = ([frame.prev, list], [camera, &screen]);
            let f = &mut self.frame;
            build_frame_items_on_with(lists, &idx, frame.alpha, cameras, frame.videos, f);
            let undrawn = std::mem::take(&mut f.undrawn_text);
            f.ambient = if n == 0 { frame.ambient } else { 255 };
            f.ambient_scale = frame.plan.ambient_scale_mode();
            f.light_height = fx_to_f32(frame.plan.light_height_fraction());
            self.report_undrawn(&undrawn);
            let clear = (n == 0).then(|| clear_color(frame.background));
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            let (r, f) = (&mut self.renderer, &self.frame);
            r.clip_frame = Some((
                setup.place(size).rect,
                setup.screen.size,
                past.then_some(whole),
            ));
            r.draw_in(gpu, &mut enc, output, camera, f, clear, [whole, viewport]);
            gpu.queue.submit([enc.finish()]);
        }
        true
    }

    /// Records `source` drawn nearest into `rect` (`[x, y, w, h]`, which may reach past the edges) of `output`,
    /// a view of `size` (`[w, h, 0, 0]`), over `clear`. A rectangle of the source's own size at the origin
    /// is the copy into the window surface or the readback (Fixed rule 14).
    #[allow(clippy::too_many_arguments)]
    fn copy_into(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        (output, times): (
            &wgpu::TextureView,
            Option<wgpu::RenderPassTimestampWrites<'_>>,
        ),
        source: &Slot,
        [rect, size]: [[i64; 4]; 2],
        clear: wgpu::Color,
    ) {
        let place = rect.map(|n| n as f32);
        let buffer = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("composer copy"),
                contents: bytemuck::bytes_of(&place),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.copy_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&source.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: buffer.as_entire_binding(),
                },
            ],
        });
        let load = wgpu::LoadOp::Clear(clear);
        let mut pass = begin_timed(encoder, output, load, "copy", times);
        // Only the part of the rectangle inside the output draws.
        let [x0, y0] = [rect[0].clamp(0, size[0]), rect[1].clamp(0, size[1])];
        let [x1, y1] = [
            (rect[0] + rect[2]).clamp(0, size[0]),
            (rect[1] + rect[3]).clamp(0, size[1]),
        ];
        if x1 > x0 && y1 > y0 {
            pass.set_scissor_rect(x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Reports each text item a frame could not draw (`Frame::undrawn_text`), once for the life of the composer.
    fn report_undrawn(&mut self, undrawn: &[(game::text::FontId, u16)]) {
        for &(font, px) in undrawn {
            let line = crate::frame::undrawn_text_message(font, px);
            if !self.printed.contains(&line) {
                self.printed.push(line.clone());
                self.print(line);
            }
        }
    }

    /// Prints `line` to stderr, or keeps it for `take_messages` on the web.
    fn print(&mut self, line: String) {
        if cfg!(target_arch = "wasm32") {
            self.unread.push(line);
        } else {
            eprintln!("{line}");
        }
    }

    /// On the web, the shader failures and plan warnings printed since the last call, for the browser console
    /// (render contract, error behavior). Always empty elsewhere, where they go to stderr.
    pub fn take_messages(&mut self) -> Vec<String> {
        std::mem::take(&mut self.unread)
    }

    /// The frame's report: each warning once, in the order found; one this composer has not seen before is printed.
    fn report(&mut self, warnings: Vec<PlanWarning>) -> FrameReport {
        let mut seen: Vec<PlanWarning> = Vec::new();
        for w in warnings {
            if self.warned.first(&w) {
                self.print(format!("render: {w}"));
            }
            if !seen.contains(&w) {
                seen.push(w);
            }
        }
        FrameReport {
            warnings: seen,
            ..FrameReport::default()
        }
    }
}

/// Items `idx` of `lists` (previous and current) drawn into `rect`: world items through `cameras[0]`, lit at
/// `ambient`, and screen items through `cameras[1]`.
struct Job<'a> {
    lists: [&'a DrawList; 2],
    idx: Vec<usize>,
    cameras: [Camera; 2],
    /// The world and screen areas `SpriteRenderer::draw_in` takes.
    areas: [[u32; 4]; 2],
    /// The screen pass's frame, screen size and bleed bounds, which its clips map through.
    clip_frame: Option<crate::pipeline::ClipFrame>,
    ambient: u8,
}

/// Whether `b` continues `a`'s post chain: both post passes of one owner.
fn same_chain(a: &Pass, b: &Pass) -> bool {
    matches!((a, b), (Pass::Post { owner: x, .. }, Pass::Post { owner: y, .. }) if x == y)
}

/// Clears `view` to `c` (linear RGBA) and submits.
pub(crate) fn fill(gpu: &Gpu, view: &wgpu::TextureView, c: [f64; 4]) {
    fill_timed(gpu, view, c, None);
}

fn fill_timed(
    gpu: &Gpu,
    view: &wgpu::TextureView,
    c: [f64; 4],
    times: Option<wgpu::RenderPassTimestampWrites<'_>>,
) {
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    let [r, g, b, a] = c;
    let clear = wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a });
    drop(begin_timed(&mut enc, view, clear, "clear", times));
    gpu.queue.submit([enc.finish()]);
}
