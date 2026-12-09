//! Snapped screen items (the UI's, Fixed rule 17 of the UI toolkit contract) rasterise the same on every conforming
//! GPU. At 640 by 360 one virtual pixel is half an output pixel, so an odd virtual edge lands exactly on a pixel
//! centre and a 1:1 glyph's samples land exactly between texels: ties that GPUs break by their own rounding. The
//! screen pass rounds a snapped item's corners to whole pixels and leans its samples off texel boundaries, so moving
//! every instance a small fraction of a pixel either way (what a different GPU's rounding does) changes nothing.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space, View};
use render::draw_list::camera_for_view;
use render::frame::{Frame, SNAP_BIT, build_frame};
use render::gpu::Gpu;
use render::pipeline::{OFFSCREEN_FORMAT, SpriteRenderer};
use render::present::Camera;
use render::readback::{Readback, RgbaImage};

/// A sixty-fourth of an output pixel at 640 by 360, in virtual pixels: far above any GPU's rounding error.
const NUDGE: f32 = 1.0 / 128.0;

fn view() -> View {
    View {
        center: WorldPos::default(),
        half_height: Fx::from_int(360),
    }
}

/// Text and boxes at odd virtual pixels, as a UI screen has them.
fn screen(snap: bool) -> DrawList {
    let mut list = DrawList::default();
    let at = |x: i32, y: i32| WorldPos::from_units(Fx::from_int(x), Fx::from_int(y));
    for (n, (x, y, w, h)) in [(101, 61, 301, 77), (433, 211, 97, 33), (5, 5, 3, 3)]
        .into_iter()
        .enumerate()
    {
        let half = Vec2Fx::new(Fx(w << 15), Fx(h << 15));
        let fill = DrawItem::Fill {
            center: WorldPos::from_units(Fx(x << 16).add(half.x), Fx(y << 16).add(half.y)),
            half,
            shape: FillShape::Rect,
            color: Rgba::rgb(200, 120, 40),
            layer: 100,
        };
        list.push_in(Space::Screen, n as u32, snap, fill);
    }
    for (n, (x, y, px)) in [(111, 71, 24), (437, 215, 20), (263, 301, 24)]
        .into_iter()
        .enumerate()
    {
        let text = DrawItem::Text {
            pos: at(x, y),
            text: "Settings, Video and Play 0123".to_string(),
            font: FontId::DEFAULT,
            px,
            color: Color::White,
            align: Align::Left,
            max_width: None,
            layer: 101,
        };
        list.push_in(Space::Screen, 10 + n as u32, snap, text);
    }
    list
}

fn render(gpu: &Gpu, frame: &Frame, size: [u32; 2]) -> RgbaImage {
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
    let mut renderer = SpriteRenderer::new(gpu, OFFSCREEN_FORMAT);
    renderer.target_size = size;
    let camera: Camera = camera_for_view(&view(), 16.0 / 9.0);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    renderer.draw_frame(
        gpu,
        &mut encoder,
        &output,
        &camera,
        frame,
        [0.0, 0.0, 0.0, 1.0],
    );
    let readback = Readback::new(gpu, size);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    readback.finish(gpu).unwrap()
}

/// The frame of `list`, every atlas instance moved by `[dx, dy]` virtual pixels.
fn nudged(list: &DrawList, [dx, dy]: [f32; 2]) -> Frame {
    let camera = camera_for_view(&view(), 16.0 / 9.0);
    let mut frame = Frame::default();
    build_frame(list, list, 1.0, &camera, &mut frame);
    for s in &mut frame.sprites {
        s.pos[0] += dx;
        s.pos[1] += dy;
    }
    frame
}

fn differing(a: &RgbaImage, b: &RgbaImage) -> usize {
    let pairs = a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4));
    pairs.filter(|(p, q)| p != q).count()
}

#[test]
fn only_snapped_screen_items_carry_the_snap_bit() {
    let camera = camera_for_view(&view(), 16.0 / 9.0);
    let mut frame = Frame::default();
    let mut list = screen(true);
    list.push(
        30,
        true,
        DrawItem::Fill {
            center: WorldPos::default(),
            half: Vec2Fx::new(Fx::ONE, Fx::ONE),
            shape: FillShape::Rect,
            color: Rgba::rgb(1, 2, 3),
            layer: 0,
        },
    );
    build_frame(&list, &list, 1.0, &camera, &mut frame);
    let snapped = frame.sprites.iter().filter(|s| s.packed & SNAP_BIT != 0);
    assert_eq!(
        snapped.count(),
        frame.sprites.len() - 1,
        "all but the world fill"
    );
    build_frame(&screen(false), &screen(false), 1.0, &camera, &mut frame);
    assert!(frame.sprites.iter().all(|s| s.packed & SNAP_BIT == 0));
}

#[test]
fn snapped_items_ignore_sub_pixel_nudges_at_every_size() {
    let gpu = Gpu::new_headless().expect("gpu");
    let offsets = [
        [NUDGE, NUDGE],
        [-NUDGE, -NUDGE],
        [NUDGE, -NUDGE],
        [-NUDGE, NUDGE],
    ];
    for size in [[640, 360], [1280, 720], [320, 180]] {
        let list = screen(true);
        let base = render(&gpu, &nudged(&list, [0.0; 2]), size);
        assert!(differing(&base, &render(&gpu, &Frame::default(), size)) > 100);
        for d in offsets {
            let moved = render(&gpu, &nudged(&list, d), size);
            assert_eq!(differing(&base, &moved), 0, "{size:?} nudged by {d:?}");
        }
    }
}

#[test]
fn unsnapped_items_still_show_the_ties() {
    // The same items without snap: the nudges move edges and samples across the ties, so the check above is not
    // passing for want of ties to break.
    let gpu = Gpu::new_headless().expect("gpu");
    let list = screen(false);
    let up = render(&gpu, &nudged(&list, [NUDGE, NUDGE]), [640, 360]);
    let down = render(&gpu, &nudged(&list, [-NUDGE, -NUDGE]), [640, 360]);
    assert!(differing(&up, &down) > 100, "{}", differing(&up, &down));
}
