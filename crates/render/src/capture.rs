//! Headless capture of a game frame: render a draw list offscreen at a size, with no window, and describe it.

use crate::compose::{Composer, FrameReport, GameFrame};
#[cfg(feature = "d3")]
pub use crate::d3::{CapturePass3d, DepthReadback, IdReadback, draw_id_to_rgb};
use crate::draw_list::camera_for_view;
use crate::frame::{Frame, build_frame_on, screen_camera_in};
use crate::gpu::Gpu;
use crate::pipeline::{CLEAR_COLOR, OFFSCREEN_FORMAT, render_frame_offscreen};
use crate::plan::{pass_text, scale_name};
use crate::readback::{Readback, RgbaImage};
use crate::video::VideoDraw;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{
    AmbientScale, HudResolution, PostStage, Quality, RenderPlan, Resolution, ShaderSource,
};
use game::text::Align;
use game::video::VideoSet;
use game::{DrawItem, DrawList, OccluderShape, Space, View};
use render_core::present::units;

/// Bytes per pixel row of the readback buffer, padded to the copy alignment.
const ROW_ALIGN: u64 = 256;

/// Fails with a clear message when `size` is empty or more than the GPU can render or read back.
pub fn check_size(
    size: [u32; 2],
    max_texture_dimension: u32,
    max_buffer_bytes: u64,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        size.iter().all(|&n| n > 0),
        "capture size {}x{} is empty; both sides must be at least 1",
        size[0],
        size[1]
    );
    anyhow::ensure!(
        size.iter().all(|&n| n <= max_texture_dimension),
        "capture size {}x{} is larger than this GPU's maximum texture size of {max_texture_dimension}",
        size[0],
        size[1]
    );
    let row = (u64::from(size[0]) * 4).div_ceil(ROW_ALIGN) * ROW_ALIGN;
    let bytes = row * u64::from(size[1]);
    anyhow::ensure!(
        bytes <= max_buffer_bytes,
        "capture size {}x{} needs a {bytes} byte readback buffer, more than this GPU's maximum of {max_buffer_bytes}",
        size[0],
        size[1]
    );
    Ok(())
}

// A single slot bounds retained GPU memory. Only cache successfully unmapped targets.
struct CaptureTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: Readback,
}

/// A headless GPU and composer, opened once and kept for any number of captures.
pub struct Capturer {
    gpu: Gpu,
    composer: Composer,
    screen: game::ScreenSetup,
    target: Option<CaptureTarget>,
}

impl Capturer {
    fn take_target(&mut self, size: [u32; 2], format: wgpu::TextureFormat) -> CaptureTarget {
        if let Some(slot) = self.target.take()
            && slot.texture.format() == format
            && [slot.texture.width(), slot.texture.height()] == size
        {
            return slot;
        }
        #[cfg(feature = "crowd-profile")]
        crate::crowd_profile::record(|c| c.capture_targets += 1);
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());

        CaptureTarget {
            texture,
            view,
            readback: Readback::new(&self.gpu, size),
        }
    }

    fn finish_capture(
        &mut self,
        mut target: CaptureTarget,
        mut encoder: wgpu::CommandEncoder,
    ) -> anyhow::Result<RgbaImage> {
        target.readback.encode_copy(&mut encoder, &target.texture);
        self.gpu.queue.submit([encoder.finish()]);
        let image = target.readback.read(&self.gpu)?;
        self.target = Some(target);
        Ok(image)
    }

    /// Places the game's screen in every capture from now on (E5 rule 5); the landscape screen by default.
    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.screen = setup;
        self.composer.set_screen(setup);
    }

    /// Fails with a clear message when `size` exceeds this GPU's capture limits.
    pub fn check_capture_size(&self, size: [u32; 2]) -> anyhow::Result<()> {
        let limits = self.gpu.device.limits();
        check_size(
            size,
            limits.max_texture_dimension_2d,
            limits.max_buffer_size,
        )
    }

    /// The composer every capture draws through.
    pub fn composer(&mut self) -> &mut Composer {
        &mut self.composer
    }

    /// Opens a headless GPU and builds the offscreen composer on it, for a game without shaders.
    pub fn new() -> anyhow::Result<Capturer> {
        Capturer::with_shaders(&[], None)
    }

    /// `new` for a game's shaders, at `quality` (`Full` when `None`, as headless captures default to).
    pub fn with_shaders(
        shaders: &[ShaderSource],
        quality: Option<Quality>,
    ) -> anyhow::Result<Capturer> {
        Ok(Capturer::on(Gpu::new_headless()?, shaders, quality))
    }

    /// Builds a headless capturer over an already opened `gpu` (e.g. for feature-restricted tests).
    pub fn with_gpu(gpu: Gpu) -> Capturer {
        Capturer::on(gpu, &[], None)
    }

    fn on(gpu: Gpu, shaders: &[ShaderSource], quality: Option<Quality>) -> Capturer {
        let quality = Some(quality.unwrap_or(Quality::Full));
        #[allow(unused_mut)]
        let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, shaders, quality);
        #[cfg(feature = "d3")]
        composer.d3_mut().stream_at_once(true);
        #[cfg(feature = "d3")]
        composer.d3_mut().keep_lamp_maps(false);
        Capturer {
            gpu,
            composer,
            screen: game::ScreenSetup::default(),
            target: None,
        }
    }

    /// Renders `draw` through the camera for `view` offscreen at `size`, on the default background.
    pub fn capture(
        &mut self,
        draw: &DrawList,
        view: &View,
        size: [u32; 2],
    ) -> anyhow::Result<RgbaImage> {
        self.capture_clear(draw, view, size, CLEAR_COLOR)
    }

    /// `capture` with a chosen clear colour (linear RGBA), for a game's own background.
    pub fn capture_clear(
        &mut self,
        draw: &DrawList,
        view: &View,
        size: [u32; 2],
        clear: [f64; 4],
    ) -> anyhow::Result<RgbaImage> {
        self.capture_with_ambient(draw, view, size, clear, 255)
    }

    /// Captures a game with its chosen clear colour (linear RGBA) and ambient light level.
    pub fn capture_with_ambient(
        &mut self,
        draw: &DrawList,
        view: &View,
        size: [u32; 2],
        clear: [f64; 4],
        ambient: u8,
    ) -> anyhow::Result<RgbaImage> {
        self.legacy([draw, draw], 1.0, view, size, clear, ambient)
    }

    /// Captures `list_3d` (with optional 2D `list_2d` overlay) offscreen at `size`.
    #[cfg(feature = "d3")]
    pub fn capture_3d(
        &mut self,
        list_3d: &game::d3::DrawList3d,
        list_2d: &DrawList,
        size: [u32; 2],
    ) -> anyhow::Result<RgbaImage> {
        let plan = RenderPlan::default();
        let view = View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        };
        let frame = GameFrame::still_3d(list_2d, list_3d, &plan, view, None, 255, 0, 60);
        Ok(self.capture_frame(&frame, size)?.0)
    }

    #[cfg(feature = "d3")]
    pub fn capture_pass_3d(
        &mut self,
        list_3d: &game::d3::DrawList3d,
        list_2d: &DrawList,
        size: [u32; 2],
        pass: CapturePass3d,
    ) -> anyhow::Result<RgbaImage> {
        match pass {
            CapturePass3d::Color => self.capture_3d(list_3d, list_2d, size),
            CapturePass3d::ObjectId => Ok(self.capture_ids_3d(list_3d, size)?.image),
            other => self.capture_aov_raw(list_3d, size, other),
        }
    }

    #[cfg(feature = "d3")]
    pub fn capture_depth_3d(
        &mut self,
        list_3d: &game::d3::DrawList3d,
        size: [u32; 2],
    ) -> anyhow::Result<DepthReadback> {
        let (near, far) = crate::d3::aov::cam_near_far(list_3d);
        let img = self.capture_aov_raw(list_3d, size, CapturePass3d::Depth)?;
        Ok(crate::d3::aov::decode_depth(img, near, far))
    }

    #[cfg(feature = "d3")]
    pub fn capture_ids_3d(
        &mut self,
        list_3d: &game::d3::DrawList3d,
        size: [u32; 2],
    ) -> anyhow::Result<IdReadback> {
        anyhow::ensure!(
            list_3d.items().len() <= (1 << 24),
            "too many 3D items for 24-bit ObjectId"
        );
        let img = self.capture_aov_raw(list_3d, size, CapturePass3d::ObjectId)?;
        Ok(crate::d3::aov::decode_ids(img, list_3d))
    }

    #[cfg(feature = "d3")]
    fn capture_aov_raw(
        &mut self,
        list_3d: &game::d3::DrawList3d,
        size: [u32; 2],
        pass: CapturePass3d,
    ) -> anyhow::Result<RgbaImage> {
        let limits = self.gpu.device.limits();
        check_size(
            size,
            limits.max_texture_dimension_2d,
            limits.max_buffer_size,
        )?;
        let target = self.take_target(size, wgpu::TextureFormat::Rgba8Unorm);
        self.composer
            .d3_mut()
            .render_aov(&self.gpu, list_3d, &target.view, size, pass);
        let enc = self.gpu.device.create_command_encoder(&Default::default());
        self.finish_capture(target, enc)
    }

    /// Captures `frame` at `size` through the composer into an `OFFSCREEN_FORMAT` texture that is read back, and
    /// reports how it was drawn. A legacy frame (Fixed rule 2) draws exactly as `capture_with_ambient` does.
    pub fn capture_frame(
        &mut self,
        frame: &GameFrame,
        size: [u32; 2],
    ) -> anyhow::Result<(RgbaImage, FrameReport)> {
        let limits = self.gpu.device.limits();
        check_size(
            size,
            limits.max_texture_dimension_2d,
            limits.max_buffer_size,
        )?;
        let target = self.take_target(size, OFFSCREEN_FORMAT);
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        let report = self
            .composer
            .draw(&self.gpu, &mut encoder, &target.view, size, frame);
        Ok((self.finish_capture(target, encoder)?, report))
    }

    /// Capture a sequence in order, overlapping the next draw with readback.
    /// At most two copies are in flight. A callback error stops delivery, but
    /// the next frame may already have been drawn. The last image is delivered
    /// before success returns. Only one staging buffer is retained afterward.
    pub fn capture_frames(
        &mut self,
        frames: &[GameFrame<'_>],
        size: [u32; 2],
        mut deliver: impl FnMut(RgbaImage, FrameReport) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        match frames {
            [] => return Ok(()),
            [frame] => {
                let (image, report) = self.capture_frame(frame, size)?;
                return deliver(image, report);
            }
            _ => {}
        }
        let limits = self.gpu.device.limits();
        check_size(
            size,
            limits.max_texture_dimension_2d,
            limits.max_buffer_size,
        )?;
        let mut target = self.take_target(size, OFFSCREEN_FORMAT);
        let mut previous = Readback::new(&self.gpu, size);
        let mut pending = None;
        for frame in frames {
            let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
            let report = self
                .composer
                .draw(&self.gpu, &mut encoder, &target.view, size, frame);
            // GPU queue order protects the shared texture. Only the staging
            // buffers must remain separate until CPU access has ended.
            target.readback.encode_copy(&mut encoder, &target.texture);
            let index = self.gpu.queue.submit([encoder.finish()]);
            let mapping = target.readback.map();
            if let Some((index, mapping, report)) = pending.replace((index, mapping, report)) {
                deliver(previous.collect(&self.gpu, Some(index), mapping)?, report)?;
            }
            std::mem::swap(&mut previous, &mut target.readback);
        }
        if let Some((index, mapping, report)) = pending {
            deliver(previous.collect(&self.gpu, Some(index), mapping)?, report)?;
        }
        self.target = Some(target);
        Ok(())
    }

    /// Draws `frame` at `size` as `capture_frame` does and reads back the light pass's normal buffer
    /// (`Rgba8Unorm`, the target's size, CL contract rule 13) instead of the picture: per pixel the normal's x and y
    /// (byte 128 is 0), 255 in `b` where a normal-mapped item drew, and the coverage in `a`. A frame without normal
    /// maps, or in full daylight, reads back the flat clear, `(128, 128, 0, 0)`.
    pub fn capture_normals(
        &mut self,
        frame: &GameFrame,
        size: [u32; 2],
    ) -> anyhow::Result<RgbaImage> {
        let limits = self.gpu.device.limits();
        check_size(
            size,
            limits.max_texture_dimension_2d,
            limits.max_buffer_size,
        )?;
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.composer.renderer().lighting_mut().keep_normals = true;
        self.composer
            .draw(&self.gpu, &mut encoder, &view, size, frame);
        let lighting = self.composer.renderer().lighting_mut();
        lighting.keep_normals = false;
        let normals = lighting.normals_for_capture(&self.gpu, &mut encoder, size);
        let readback = Readback::new(&self.gpu, size);
        readback.encode_copy(&mut encoder, normals);
        self.gpu.queue.submit([encoder.finish()]);
        readback.finish(&self.gpu)
    }

    /// The legacy path: `lists` (previous and current) interpolated at `alpha` through the camera for `view`.
    fn legacy(
        &mut self,
        lists: [&DrawList; 2],
        alpha: f32,
        view: &View,
        size: [u32; 2],
        clear: [f64; 4],
        ambient: u8,
    ) -> anyhow::Result<RgbaImage> {
        let limits = self.gpu.device.limits();
        check_size(
            size,
            limits.max_texture_dimension_2d,
            limits.max_buffer_size,
        )?;
        let camera = camera_for_view(view, size[0] as f32 / size[1] as f32);
        let mut frame = Frame::default();
        let (screen, _) = screen_camera_in(&self.screen, size);
        build_frame_on(lists[0], lists[1], alpha, [&camera, &screen], &mut frame);
        frame.ambient = ambient;
        let (gpu, renderer) = (&self.gpu, self.composer.renderer());
        render_frame_offscreen(gpu, renderer, size, &camera, &frame, clear)
    }
}

/// Renders `draw` through the camera for `view` offscreen at `size`, on a fresh headless GPU.
pub fn capture_game(draw: &DrawList, view: &View, size: [u32; 2]) -> anyhow::Result<RgbaImage> {
    capture_game_clear(draw, view, size, CLEAR_COLOR)
}

/// `capture_game` with a chosen clear colour (linear RGBA).
pub fn capture_game_clear(
    draw: &DrawList,
    view: &View,
    size: [u32; 2],
    clear: [f64; 4],
) -> anyhow::Result<RgbaImage> {
    Capturer::new()?.capture_clear(draw, view, size, clear)
}

fn fx(v: Fx) -> f64 {
    f64::from(v.0) / 65536.0
}

/// The text box of a text item as `[x0, x1, y0, y1]` (a point at `pos` when it does not lay out): `pos` is its top,
/// and y grows down on screen and up in the world.
fn text_box(item: &DrawItem, space: Space) -> Option<[f64; 4]> {
    let (DrawItem::Text {
        pos,
        text,
        font,
        px,
        align,
        max_width,
        ..
    }
    | DrawItem::StyledText {
        pos,
        text,
        font,
        px,
        align,
        max_width,
        ..
    }) = item
    else {
        return None;
    };
    let (x, y) = (units(*pos, 0), units(*pos, 1));
    let Some((laid, size)) = font.scaled_layout(*px, text, *max_width, *align) else {
        return Some([x, x, y, y]);
    };
    let k = f64::from(*px) / f64::from(size);
    let room = max_width.map_or(fx(laid.width) * k, fx);
    let x0 = x - room
        * match align {
            Align::Left => 0.0,
            Align::Center => 0.5,
            Align::Right => 1.0,
        };
    let h = fx(laid.height) * k;
    let (y0, y1) = if space == Space::Screen {
        (y, y + h)
    } else {
        (y - h, y)
    };
    Some([x0, x0 + room, y0, y1])
}

/// `; text id 3 (screen): 16 px, "the text" in 2 lines: "the" 21.50, "text" 30.00`, the widths in layout pixels.
fn describe_text(id: u32, tag: &str, item: &DrawItem, r: &dyn Fn(f64) -> String) -> String {
    let (DrawItem::Text {
        text,
        font,
        px,
        align,
        max_width,
        ..
    }
    | DrawItem::StyledText {
        text,
        font,
        px,
        align,
        max_width,
        ..
    }) = item
    else {
        return String::new();
    };
    let head = format!("; text id {id}{tag}: {px} px, {text:?}");
    let Some((laid, size)) = font.scaled_layout(*px, text, *max_width, *align) else {
        return format!("{head} not drawn: the font has no size to draw {px} px from");
    };
    let k = f64::from(*px) / f64::from(size);
    let chars: Vec<char> = text.chars().collect();
    let lines: Vec<String> = laid
        .lines
        .iter()
        .map(|l| {
            let line: String = chars[l.start..l.end].iter().collect();
            format!("{line:?} {}", r(fx(l.width) * k))
        })
        .collect();
    let n = lines.len();
    let plural = if n == 1 { "" } else { "s" };
    let scaled = match size == *px {
        true => String::new(),
        false => format!(" (scaled from {size} px)"),
    };
    format!("{head} in {n} line{plural}{scaled}: {}", lines.join(", "))
}

/// The centre and half extents of an item in world units, matching how `build_draw_list` lays it out.
fn extent(item: &DrawItem) -> (WorldPos, [f64; 2]) {
    match item {
        DrawItem::Rect { center, half, .. }
        | DrawItem::RectEx { center, half, .. }
        | DrawItem::Sprite { center, half, .. }
        | DrawItem::SpriteRect { center, half, .. }
        | DrawItem::SpriteEx { center, half, .. }
        | DrawItem::Fill { center, half, .. }
        | DrawItem::Target { center, half, .. }
        | DrawItem::Video { center, half, .. } => (*center, [fx(half.x), fx(half.y)]),
        DrawItem::Circle { center, radius, .. }
        | DrawItem::Light { center, radius, .. }
        | DrawItem::LightEx { center, radius, .. } => (*center, [fx(*radius), fx(*radius)]),
        DrawItem::Number {
            pos,
            value,
            digit_height,
            ..
        } => {
            let h = fx(*digit_height);
            let digits = f64::from(value.checked_ilog10().unwrap_or(0) + 1);
            (*pos, [h * 0.4 * (digits - 1.0) + h * 0.3, h * 0.5])
        }
        DrawItem::Text { pos, .. } | DrawItem::StyledText { pos, .. } => (*pos, [0.0; 2]),
        DrawItem::Polygon { origin, points, .. } | DrawItem::Mesh { origin, points, .. } => {
            let reach =
                |f: fn(&Vec2Fx) -> Fx| points.iter().map(|p| fx(f(p)).abs()).fold(0.0, f64::max);
            (*origin, [reach(|p| p.x), reach(|p| p.y)])
        }
        DrawItem::Polyline { origin, rings, .. } => {
            let points = rings.iter().flat_map(|ring| &ring.points);
            let reach =
                |f: fn(&Vec2Fx) -> Fx| points.clone().map(|p| fx(f(p)).abs()).fold(0.0, f64::max);
            (*origin, [reach(|p| p.x), reach(|p| p.y)])
        }
        DrawItem::Occluder { origin, shape } => {
            let mut rx = 0.0f64;
            let mut ry = 0.0f64;
            let visit = |p: &Vec2Fx| {
                rx = rx.max(fx(p.x).abs());
                ry = ry.max(fx(p.y).abs());
            };
            match shape {
                OccluderShape::Polygon(points) => points.iter().for_each(visit),
                OccluderShape::Segments(segs) => segs.iter().flatten().for_each(visit),
            }
            (*origin, [rx, ry])
        }
    }
}

/// A plain-text summary of a draw list: the item count, then each distinct item id with its bounds in world units,
/// to two decimal places, as `id 3: x -1.25..1.25, y 4.00..6.00`. Screen items are in virtual screen pixels and
/// marked `id 3 (screen): ..`. A text item's bounds are its text box; after the bounds, each text item is listed
/// in list order with its pixel size, text and laid-out lines (see `describe_text`).
pub fn describe(draw: &DrawList) -> String {
    let mut bounds: Vec<(u32, Space, [f64; 4])> = Vec::new();
    for (index, (id, _, item)) in draw.items().iter().enumerate() {
        let space = draw.space(index);
        let (center, half) = extent(item);
        let (x, y) = (units(center, 0), units(center, 1));
        let b =
            text_box(item, space).unwrap_or([x - half[0], x + half[0], y - half[1], y + half[1]]);
        match bounds.iter_mut().find(|(i, s, _)| i == id && *s == space) {
            Some((_, _, a)) => {
                *a = [
                    a[0].min(b[0]),
                    a[1].max(b[1]),
                    a[2].min(b[2]),
                    a[3].max(b[3]),
                ]
            }
            None => bounds.push((*id, space, b)),
        }
    }
    let count = draw.items().len();
    let mut out = format!("{count} draw item{}", if count == 1 { "" } else { "s" });
    let tag = |space: Space| {
        if space == Space::Screen {
            " (screen)"
        } else {
            ""
        }
    };
    // Rounding to hundredths first and adding zero turns a tiny negative into "0.00", never "-0.00".
    let r = |v: f64| format!("{:.2}", (v * 100.0).round() / 100.0 + 0.0);
    for (id, space, [x0, x1, y0, y1]) in bounds {
        let tag = tag(space);
        out.push_str(&format!(
            "; id {id}{tag}: x {}..{}, y {}..{}",
            r(x0),
            r(x1),
            r(y0),
            r(y1)
        ));
    }
    for (index, (id, _, item)) in draw.items().iter().enumerate() {
        out.push_str(&describe_text(*id, tag(draw.space(index)), item, &r));
    }
    out
}

/// `describe` and then one line for each omitted video item of `videos` (`Composer::videos`), named through the
/// game's `set`: `video <name> frame <n>: <reason>`.
pub fn describe_with(draw: &DrawList, set: &VideoSet, videos: &[VideoDraw]) -> String {
    let mut out = describe(draw);
    for v in videos {
        let Some(why) = &v.omitted else { continue };
        let name = match set.get(v.video) {
            Some(meta) => meta.name.to_string(),
            None => format!("<unknown #{}>", v.video.0),
        };
        if !out.is_empty() {
            out.push('\n');
        }
        out += &format!("video {name} frame {}: {why}", v.frame);
    }
    out
}

/// A summary of a frame's render plan and of what drawing it reported, for `game-capture` and agents:
/// `plan: cameras 0, 1; targets 1 192x192; world: bloom ..; final: crt ..; resolution 320x180 integer, hud native;
/// quality reduced`, then `; warning: ..` for each warning and `; fallback: <shader>` for each shader drawn with
/// its fallback. A default plan is `plan: default`.
pub fn describe_plan(plan: &RenderPlan, report: &FrameReport) -> String {
    let mut parts = Vec::new();
    let mut cams: Vec<u8> = plan.cameras().iter().map(|c| c.0.0).collect();
    cams.sort_unstable();
    if !cams.is_empty() {
        let ids: Vec<String> = cams.iter().map(u8::to_string).collect();
        parts.push(format!("cameras {}", ids.join(", ")));
    }
    let mut targets: Vec<_> = plan.targets().iter().collect();
    targets.sort_by_key(|t| t.0);
    if !targets.is_empty() {
        let t = targets
            .iter()
            .map(|(id, d, _)| format!("{} {}x{}", id.0, d.size[0], d.size[1]));
        parts.push(format!("targets {}", t.collect::<Vec<_>>().join(", ")));
    }
    for (name, stage) in [("world", PostStage::World), ("final", PostStage::Final)] {
        let passes: Vec<String> = plan.passes(stage).iter().map(pass_text).collect();
        if !passes.is_empty() {
            parts.push(format!("{name}: {}", passes.join(", ")));
        }
    }
    if let Resolution::Fixed { size, scale, hud } = plan.resolution_mode() {
        let hud = match hud {
            HudResolution::Native => "native",
            HudResolution::Fixed => "fixed",
        };
        let (w, h, s) = (size[0], size[1], scale_name(scale));
        parts.push(format!("resolution {w}x{h} {s}, hud {hud}"));
    }
    if plan.ambient_scale_mode() == AmbientScale::Perceptual {
        parts.push("ambient perceptual".to_string());
    }
    if plan.light_height_fraction() != game::render::DEFAULT_LIGHT_HEIGHT {
        parts.push(format!(
            "light height {}",
            crate::plan::uniforms::fx_to_f32(plan.light_height_fraction())
        ));
    }
    if let Some(q) = plan.quality_override() {
        let q = if q == Quality::Full {
            "full"
        } else {
            "reduced"
        };
        parts.push(format!("quality {q}"));
    }
    let mut out = match parts.is_empty() {
        true => "plan: default".to_string(),
        false => format!("plan: {}", parts.join("; ")),
    };
    for w in &report.warnings {
        out.push_str(&format!("; warning: {w}"));
    }
    for f in &report.fallbacks {
        out.push_str(&format!("; fallback: {f}"));
    }
    out
}
