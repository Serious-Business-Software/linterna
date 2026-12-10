//! Conformance test 24 of the UI toolkit contract (Fixed rule 19): a screen item pushed with a clip draws only inside
//! the clip, converted to output pixels through the letterbox with render rule 5's edge rule; rows partly outside
//! are cut exactly at the clip's edge, every pixel outside is what the list draws without them, batches split where
//! the clip changes, and a list without clips draws as before.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan};
use game::{ClipRect, DrawItem, DrawList, FillShape, Rgba, Space, View};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::{Composer, GameFrame};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame, letterbox};
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use render::pipeline::clip_scissor;
use render::readback::Readback;
use render::readback::RgbaImage;

const SIZES: [[u32; 2]; 2] = [[1280, 720], [1366, 768]];

/// The list's viewport: rows scroll inside it.
const VIEWPORT: ClipRect = ClipRect::new(400, 300, 480, 100);

fn view() -> View {
    View {
        center: WorldPos::default(),
        half_height: Fx::from_int(360),
    }
}

fn rect(x: i32, y: i32, w: i32, h: i32, color: Rgba, layer: i8) -> DrawItem {
    let half = Vec2Fx::new(Fx(w << 15), Fx(h << 15));
    DrawItem::Fill {
        center: WorldPos::from_units(Fx(x << 16).add(half.x), Fx(y << 16).add(half.y)),
        half,
        shape: FillShape::Rect,
        color,
        layer,
    }
}

/// A panel behind the list and a title above it, unclipped.
fn backdrop(list: &mut DrawList) {
    let panel = rect(360, 240, 560, 200, Rgba::rgb(40, 50, 60), 100);
    list.push_in(Space::Screen, 1, true, panel);
    let title = rect(400, 250, 200, 30, Rgba::rgb(200, 200, 90), 100);
    list.push_in(Space::Screen, 2, true, title);
}

/// Rows 32 high scrolled up by `scroll`, the first and last partly outside the viewport, pushed with `clip`.
fn rows(list: &mut DrawList, scroll: i32, clip: Option<ClipRect>) {
    for k in 0..5 {
        let shade = 120 + 25 * k as u8;
        let row = rect(
            380,
            300 + k * 32 - scroll,
            520,
            28,
            Rgba::rgb(shade, 80, 200),
            101,
        );
        let id = 10 + k as u32;
        match clip {
            Some(clip) => list.push_clipped(id, true, row, clip),
            None => list.push_in(Space::Screen, id, true, row),
        }
    }
    // A label over the rows, still in the list, and the list's scroll bar at its right edge.
    let label = rect(390, 290, 300, 14, Rgba::rgb(250, 250, 250), 101);
    let bar = rect(874, 300, 6, 40, Rgba::rgb(10, 10, 10), 101);
    for (id, item) in [(20, label), (21, bar)] {
        match clip {
            Some(clip) => list.push_clipped(id, true, item, clip),
            None => list.push_in(Space::Screen, id, true, item),
        }
    }
}

fn list(scroll: i32, clip: Option<ClipRect>) -> DrawList {
    let mut list = DrawList::default();
    backdrop(&mut list);
    rows(&mut list, scroll, clip);
    list
}

/// The list with only its backdrop: what lies under the rows.
fn bare() -> DrawList {
    let mut list = DrawList::default();
    backdrop(&mut list);
    list
}

fn capture(list: &DrawList, size: [u32; 2], ambient: u8) -> RgbaImage {
    let clear = [0.0, 0.0, 0.0, 1.0];
    let mut c = Capturer::new().expect("gpu");
    c.capture_with_ambient(list, &view(), size, clear, ambient)
        .unwrap()
}

fn pixel(img: &RgbaImage, x: u32, y: u32) -> &[u8] {
    let i = ((y * img.width + x) * 4) as usize;
    &img.pixels[i..i + 4]
}

#[test]
fn clips_convert_through_the_letterbox_with_the_edge_rule() {
    assert_eq!(
        clip_scissor(VIEWPORT, [0, 0, 1280, 720]),
        [400, 300, 480, 100]
    );
    // 1366 by 768 letterboxes to 1365 by 768: each edge floors on its own.
    assert_eq!(letterbox([1366, 768]), [0, 0, 1365, 768]);
    let x0 = 400 * 1365 / 1280;
    let x1 = 880 * 1365 / 1280;
    let y0 = 300 * 768 / 720;
    let y1 = 400 * 768 / 720;
    let want = [x0, y0, x1 - x0, y1 - y0];
    assert_eq!(clip_scissor(VIEWPORT, [0, 0, 1365, 768]), want);
    // Pillarboxed, the area's offset is added; a clip past the screen stops at its edge, and one off it is empty.
    let wide = clip_scissor(ClipRect::new(-50, 700, 2000, 100), [100, 0, 1280, 720]);
    assert_eq!(wide, [100, 700, 1280, 20]);
    let off = clip_scissor(ClipRect::new(1300, 0, 50, 50), [0, 0, 1280, 720]);
    assert_eq!([off[2], off[3]], [0, 50]);
}

#[test]
fn batches_split_where_the_clip_changes() {
    let camera = camera_for_view(&view(), 16.0 / 9.0);
    let mut plain = Frame::default();
    build_frame(&list(10, None), &list(10, None), 1.0, &camera, &mut plain);
    assert_eq!(plain.batches.len(), 1);
    assert!(plain.clips.is_empty());
    let mut cut = Frame::default();
    let clipped = list(10, Some(VIEWPORT));
    build_frame(&clipped, &clipped, 1.0, &camera, &mut cut);
    // The backdrop, then the clipped rows: the same instances in the same order, in two batches.
    assert_eq!(cut.sprites.len(), plain.sprites.len());
    assert_eq!(cut.batches.len(), 2);
    assert_eq!((cut.clip(0), cut.clip(1)), (None, Some(VIEWPORT)));
    assert_eq!(cut.batches[0].range.end, cut.batches[1].range.start);
    // A clipped item between unclipped ones of the same kind splits the run in three.
    let mut mixed = DrawList::default();
    let item = |x| rect(x, 10, 10, 10, Rgba::rgb(1, 2, 3), 100);
    mixed.push_in(Space::Screen, 1, true, item(0));
    mixed.push_clipped(2, true, item(20), VIEWPORT);
    mixed.push_in(Space::Screen, 3, true, item(40));
    let mut f = Frame::default();
    build_frame(&mixed, &mixed, 1.0, &camera, &mut f);
    assert_eq!(f.batches.len(), 3);
    assert_eq!(f.clips, vec![(1, VIEWPORT)]);
    f.clear();
    assert!(f.clips.is_empty());
}

#[test]
fn scrolled_rows_are_cut_exactly_at_the_clip() {
    for size in SIZES {
        for ambient in [255, 128] {
            let without = capture(&bare(), size, ambient);
            let unclipped = capture(&list(10, None), size, ambient);
            let clipped = capture(&list(10, Some(VIEWPORT)), size, ambient);
            let [x, y, w, h] = clip_scissor(VIEWPORT, letterbox(size));
            let inside = |px: u32, py: u32| px >= x && px < x + w && py >= y && py < y + h;
            let mut cut = 0;
            for py in 0..size[1] {
                for px in 0..size[0] {
                    let got = pixel(&clipped, px, py);
                    let want = match inside(px, py) {
                        true => pixel(&unclipped, px, py),
                        false => pixel(&without, px, py),
                    };
                    assert_eq!(got, want, "{size:?} ambient {ambient} at {px}, {py}");
                    let row = pixel(&unclipped, px, py) != pixel(&without, px, py);
                    cut += usize::from(!inside(px, py) && row);
                }
            }
            // The first row, the last row and the label reach past the viewport, so pixels were cut.
            assert!(cut > 1000, "{size:?}: {cut}");
            // Just inside the top edge the first row shows; just above it the backdrop does.
            let mid = x + w / 2;
            assert_eq!(pixel(&clipped, mid, y), pixel(&unclipped, mid, y));
            assert_eq!(pixel(&clipped, mid, y - 1), pixel(&without, mid, y - 1));
            assert_ne!(pixel(&clipped, mid, y), pixel(&clipped, mid, y - 1));
        }
    }
}

#[test]
fn a_list_without_clips_draws_as_before() {
    for size in SIZES {
        // A clip covering the whole screen cuts nothing: the same pixels as no clip at all.
        let whole = ClipRect::new(0, 0, 1280, 720);
        let plain = capture(&list(10, None), size, 255);
        assert_eq!(
            capture(&list(10, Some(whole)), size, 255),
            plain,
            "{size:?}"
        );
        // Unclipped items after clipped ones draw in the whole screen again.
        let mut after = list(10, Some(VIEWPORT));
        let late = rect(0, 600, 1280, 40, Rgba::rgb(90, 200, 90), 102);
        after.push_in(Space::Screen, 30, true, late.clone());
        let img = capture(&after, size, 255);
        let mut alone = bare();
        alone.push_in(Space::Screen, 30, true, late);
        let band = capture(&alone, size, 255);
        let y = letterbox(size)[3] * 620 / 720;
        for px in [0, size[0] / 2, size[0] - 2] {
            assert_eq!(pixel(&img, px, y), pixel(&band, px, y), "{size:?} at {px}");
        }
    }
}

/// `list` drawn by the composer under `plan` at `size`.
fn compose(gpu: &Gpu, list: &DrawList, plan: &RenderPlan, size: [u32; 2]) -> RgbaImage {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let output = texture.create_view(&Default::default());
    let mut composer = Composer::new(gpu, OFFSCREEN_FORMAT, &[], None);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let frame = GameFrame::still(list, plan, view(), None, 255, 30, 60);
    composer.draw(gpu, &mut encoder, &output, size, &frame);
    let readback = Readback::new(gpu, size);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    readback.finish(gpu).unwrap()
}

#[test]
fn the_composer_cuts_screen_items_as_the_legacy_path_does() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view()));
    for size in SIZES {
        let clipped = list(10, Some(VIEWPORT));
        let legacy = compose(&gpu, &clipped, &RenderPlan::default(), size);
        let composed = compose(&gpu, &clipped, &plan, size);
        check(&composed, &legacy, Class::Exact).unwrap_or_else(|e| panic!("{size:?}: {e}"));
        let unclipped = compose(&gpu, &list(10, None), &plan, size);
        assert_ne!(
            composed, unclipped,
            "{size:?}: the clip cuts the composed rows"
        );
    }
}
