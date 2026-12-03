//! Headless capture of a game frame: render a draw list offscreen at a size, with no window, and describe it.

use crate::draw_list::camera_for_view;
use crate::frame::{Frame, build_frame};
use crate::gpu::Gpu;
use crate::pipeline::{CLEAR_COLOR, OFFSCREEN_FORMAT, SpriteRenderer, render_frame_offscreen};
use crate::readback::RgbaImage;
use fixed::{CHUNK_SHIFT, Fx, WorldPos};
use game::{DrawItem, DrawList, Space, View};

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

/// A headless GPU and sprite renderer, opened once and kept for any number of captures.
pub struct Capturer {
    gpu: Gpu,
    renderer: SpriteRenderer,
}

impl Capturer {
    /// Opens a headless GPU and builds the offscreen renderer on it.
    pub fn new() -> anyhow::Result<Capturer> {
        let gpu = Gpu::new_headless()?;
        let renderer = SpriteRenderer::new(&gpu, OFFSCREEN_FORMAT);
        Ok(Capturer { gpu, renderer })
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
        let limits = self.gpu.device.limits();
        check_size(
            size,
            limits.max_texture_dimension_2d,
            limits.max_buffer_size,
        )?;
        let camera = camera_for_view(view, size[0] as f32 / size[1] as f32);
        let mut frame = Frame::default();
        build_frame(draw, draw, 1.0, &camera, &mut frame);
        let (gpu, renderer) = (&self.gpu, &mut self.renderer);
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

/// One axis of a world position in world units.
fn units(pos: WorldPos, axis: usize) -> f64 {
    let chunk_units = f64::from(1u32 << (CHUNK_SHIFT - 16));
    f64::from(pos.chunk[axis]) * chunk_units + fx(pos.local[axis])
}

fn fx(v: Fx) -> f64 {
    f64::from(v.0) / 65536.0
}

/// The centre and half extents of an item in world units, matching how `build_draw_list` lays it out.
fn extent(item: &DrawItem) -> (WorldPos, [f64; 2]) {
    match item {
        DrawItem::Rect { center, half, .. } | DrawItem::Sprite { center, half, .. } => {
            (*center, [fx(half.x), fx(half.y)])
        }
        DrawItem::Circle { center, radius, .. } => (*center, [fx(*radius), fx(*radius)]),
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
        DrawItem::Text { .. } => (WorldPos::default(), [0.0; 2]),
    }
}

/// A plain-text summary of a draw list: the item count, then each distinct item id with its bounds in world units,
/// to two decimal places, as `id 3: x -1.25..1.25, y 4.00..6.00`. Screen items are in virtual screen pixels and
/// marked `id 3 (screen): ..`.
pub fn describe(draw: &DrawList) -> String {
    let mut bounds: Vec<(u32, Space, [f64; 4])> = Vec::new();
    for (index, (id, _, item)) in draw.items().iter().enumerate() {
        let space = draw.space(index);
        let (center, half) = extent(item);
        let (x, y) = (units(center, 0), units(center, 1));
        let b = [x - half[0], x + half[0], y - half[1], y + half[1]];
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
    for (id, space, [x0, x1, y0, y1]) in bounds {
        let tag = if space == Space::Screen {
            " (screen)"
        } else {
            ""
        };
        // Rounding to hundredths first and adding zero turns a tiny negative into "0.00", never "-0.00".
        let r = |v: f64| format!("{:.2}", (v * 100.0).round() / 100.0 + 0.0);
        out.push_str(&format!(
            "; id {id}{tag}: x {}..{}, y {}..{}",
            r(x0),
            r(x1),
            r(y0),
            r(y1)
        ));
    }
    out
}
