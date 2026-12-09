//! What the composer draws each camera with: a frame of chosen items (the same instances, batches and lights as a
//! list holding only those items), drawn into a rectangle of a larger target over what is there, lit inside it.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, Space, View};
use render::compare::{Class, check};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame, build_frame_items};
use render::gpu::Gpu;
use render::pipeline::{OFFSCREEN_FORMAT, SpriteRenderer, render_frame_offscreen};
use render::readback::{Readback, RgbaImage};

const SIZE: [u32; 2] = [320, 180];
const BACKGROUND: [f64; 4] = [0.02, 0.03, 0.1, 1.0];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn rect(x: i32, y: i32, hx: i32, hy: i32, color: Color) -> DrawItem {
    DrawItem::Rect {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy)),
        color,
    }
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

/// World shapes and a light, shifted by `dx`, with a screen rectangle; ids follow list order.
fn scene(dx: i32) -> DrawList {
    let mut list = DrawList::default();
    list.push(1, false, rect(dx, 0, 20, 10, Color::White));
    list.push(2, false, rect(dx - 6, 2, 3, 2, Color::Red));
    list.push_in(Space::Screen, 3, false, rect(100, 60, 80, 30, Color::Cyan));
    list.push(4, false, rect(dx + 5, -3, 2, 4, Color::Blue));
    // A third of a unit off the grid, so no pixel centre samples the disc exactly on a texel edge, where nearest
    // sampling is a tie that a viewport offset may break either way.
    let third = Fx(21627);
    let center = WorldPos::from_units(Fx::from_int(dx + 2) + third, Fx::from_int(3) + third);
    let disc = DrawItem::Circle {
        center,
        radius: Fx::from_int(2),
        color: Color::Green,
    };
    list.push(5, false, disc);
    let light = DrawItem::Light {
        center: pos(dx - 4, 1),
        radius: Fx::from_int(6),
        color: Color::Orange,
        intensity: 255,
    };
    list.push(6, false, light);
    list
}

fn same(a: &Frame, b: &Frame) {
    assert_eq!(a.shapes, b.shapes);
    assert_eq!(a.sprites, b.sprites);
    assert_eq!(a.batches, b.batches);
    assert_eq!(a.lights, b.lights);
}

#[test]
fn a_frame_of_chosen_items_matches_a_list_of_only_those_items() {
    let (prev, curr) = (scene(-2), scene(0));
    let camera = camera_for_view(&view(), 16.0 / 9.0);
    let picked = [1usize, 3, 4, 5];
    let mut only = DrawList::default();
    for &i in &picked {
        let (id, snap, item) = curr.items()[i].clone();
        only.push_in(curr.space(i), id, snap, item);
    }
    for t in [0.0, 0.5, 1.0] {
        let mut a = Frame::default();
        build_frame_items(&prev, &curr, &picked, t, &camera, &mut a);
        let mut b = Frame::default();
        build_frame(&prev, &only, t, &camera, &mut b);
        same(&a, &b);
        assert_eq!(a.batches.len(), 1, "world shapes only");
        assert_eq!(a.lights.len(), 1);
    }
    let mut every = Frame::default();
    build_frame_items(&prev, &curr, &[0, 1, 3, 4, 5, 2], 0.5, &camera, &mut every);
    let mut whole = Frame::default();
    build_frame(&prev, &curr, 0.5, &camera, &mut whole);
    same(&every, &whole);
}

fn target(gpu: &Gpu, size: [u32; 2]) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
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
    })
}

#[test]
fn items_draw_and_light_only_inside_their_rectangle() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut renderer = SpriteRenderer::new(&gpu, OFFSCREEN_FORMAT);
    let list = scene(0);
    let world = [0usize, 1, 3, 4, 5];
    let half = [SIZE[0] / 2, SIZE[1]];
    let camera = camera_for_view(&view(), half[0] as f32 / half[1] as f32);
    let empty = Frame::default();
    let plain = render_frame_offscreen(&gpu, &mut renderer, [1, 1], &camera, &empty, BACKGROUND);
    let background = plain.unwrap().pixel(0, 0);
    for ambient in [255, 90] {
        let mut frame = Frame::default();
        build_frame_items(&list, &list, &world, 1.0, &camera, &mut frame);
        frame.ambient = ambient;
        let alone =
            render_frame_offscreen(&gpu, &mut renderer, half, &camera, &frame, BACKGROUND).unwrap();
        let texture = target(&gpu, SIZE);
        let view = texture.create_view(&Default::default());
        renderer.target_size = SIZE;
        let full = [0, 0, SIZE[0], SIZE[1]];
        let right = [half[0], 0, half[0], half[1]];
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let clear = Some(BACKGROUND);
        renderer.draw_in(&gpu, &mut encoder, &view, &camera, &empty, clear, [full; 2]);
        gpu.queue.submit([encoder.finish()]);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        renderer.draw_in(&gpu, &mut encoder, &view, &camera, &frame, None, [right; 2]);
        let readback = Readback::new(&gpu, SIZE);
        readback.encode_copy(&mut encoder, &texture);
        gpu.queue.submit([encoder.finish()]);
        let split = readback.finish(&gpu).unwrap();
        let mut inside = RgbaImage {
            width: half[0],
            height: half[1],
            pixels: Vec::new(),
        };
        for y in 0..SIZE[1] {
            for x in 0..SIZE[0] {
                if x < half[0] {
                    assert_eq!(split.pixel(x, y), background, "({x}, {y}) is outside");
                } else {
                    inside.pixels.extend_from_slice(&split.pixel(x, y));
                }
            }
        }
        check(&inside, &alone, Class::Near).unwrap_or_else(|e| panic!("ambient {ambient}: {e}"));
        assert_ne!(alone.pixel(50, 80), alone.pixel(0, 0), "the scene shows");
    }
}
