//! The sprite renderer draws `DrawItem::Target` items (render contract, R-2) from the textures `set_targets` names:
//! sampled with the target's filter, the source rectangle clamped to the texture, flipped, turned and tinted. A
//! 4 by 2 texel texture drawn 40 by 20 pixels shows each texel as a 10 by 10 block; an id with no texture draws
//! nothing.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{Filter, TargetId};
use game::{DrawItem, DrawList, Rgba, SourceRect, View};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame};
use render::gpu::Gpu;
use render::pipeline::{CLEAR_COLOR, OFFSCREEN_FORMAT, SpriteRenderer, render_frame_offscreen};
use render::readback::RgbaImage;
use wgpu::util::DeviceExt;

const SIZE: [u32; 2] = [160, 90];

/// The colour of texel `(i, j)`.
fn texel(i: u32, j: u32) -> [u8; 4] {
    [
        40 + 50 * i as u8,
        200 - 120 * j as u8,
        90 + 30 * i as u8,
        255,
    ]
}

fn texture(gpu: &Gpu) -> wgpu::TextureView {
    let bytes: Vec<u8> = (0..2)
        .flat_map(|j| (0..4).flat_map(move |i| texel(i, j)))
        .collect();
    let texture = gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 4,
                height: 2,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &bytes,
    );
    texture.create_view(&Default::default())
}

fn item(half: [i32; 2], edit: impl Fn(&mut DrawItem)) -> DrawItem {
    let mut item = DrawItem::Target {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx::from_int(half[0]), Fx::from_int(half[1])),
        target: TargetId(3),
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::rgb(255, 255, 255),
        layer: 0,
    };
    edit(&mut item);
    item
}

/// Draws `item` at ten pixels a unit, the output centre at the world origin.
fn draw(gpu: &Gpu, renderer: &mut SpriteRenderer, item: DrawItem) -> RgbaImage {
    let mut list = DrawList::default();
    list.push(1, false, item);
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx(9 * 32768),
    };
    let camera = camera_for_view(&view, 16.0 / 9.0);
    let mut frame = Frame::default();
    build_frame(&list, &list, 1.0, &camera, &mut frame);
    render_frame_offscreen(gpu, renderer, SIZE, &camera, &frame, CLEAR_COLOR).unwrap()
}

/// Asserts the block of texels at output block `(bx, by)` (10 pixels each, from `origin`) is `want`, within 3.
fn block(image: &RgbaImage, origin: [u32; 2], (bx, by): (u32, u32), want: [u8; 4]) {
    let got = image.pixel(origin[0] + 10 * bx + 5, origin[1] + 10 * by + 5);
    let near = got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 3);
    assert!(near, "block {bx},{by}: got {got:?}, want {want:?}");
}

#[test]
fn the_renderer_draws_target_items_from_their_textures() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut renderer = SpriteRenderer::new(&gpu, OFFSCREEN_FORMAT);
    let view = texture(&gpu);
    let background = draw(&gpu, &mut renderer, item([2, 1], |_| {})).pixel(80, 45);
    renderer.set_targets(&gpu, &[(TargetId(3), &view, Filter::Nearest)]);
    type Edit = fn(&mut DrawItem);
    type Want = fn(u32, u32) -> [u8; 4];
    let cases: [(Edit, Want); 5] = [
        (|_| {}, texel),
        (
            |i| {
                if let DrawItem::Target { flip_x, .. } = i {
                    *flip_x = true
                }
            },
            |i, j| texel(3 - i, j),
        ),
        (
            |i| {
                if let DrawItem::Target { flip_y, .. } = i {
                    *flip_y = true
                }
            },
            |i, j| texel(i, 1 - j),
        ),
        (
            |i| {
                if let DrawItem::Target { angle, .. } = i {
                    *angle = Angle::HALF_TURN
                }
            },
            |i, j| texel(3 - i, 1 - j),
        ),
        (
            |i| {
                if let DrawItem::Target { tint, .. } = i {
                    *tint = Rgba::rgb(255, 0, 0)
                }
            },
            |i, j| [texel(i, j)[0], 0, 0, 255],
        ),
    ];
    for (edit, want) in cases {
        let image = draw(&gpu, &mut renderer, item([2, 1], edit));
        assert_ne!(image.pixel(65, 40), background, "the target draws");
        for (i, j) in (0..4).flat_map(|i| (0..2).map(move |j| (i, j))) {
            block(&image, [60, 35], (i, j), want(i, j));
        }
    }

    // Texels 1 and 2 of each row, and a source past the edge clamped to the whole texture.
    let cut = item([1, 1], |i| {
        if let DrawItem::Target { source, .. } = i {
            *source = Some(SourceRect::new(1, 0, 2, 2))
        }
    });
    let image = draw(&gpu, &mut renderer, cut);
    for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        block(&image, [70, 35], (i, j), texel(1 + i, j));
    }
    let wide = item([2, 1], |i| {
        if let DrawItem::Target { source, .. } = i {
            *source = Some(SourceRect::new(0, 0, 900, 900))
        }
    });
    let image = draw(&gpu, &mut renderer, wide);
    block(&image, [60, 35], (3, 1), texel(3, 1));

    // An id with no texture draws nothing.
    let other = item([2, 1], |i| {
        if let DrawItem::Target { target, .. } = i {
            *target = TargetId(4)
        }
    });
    assert_eq!(draw(&gpu, &mut renderer, other).pixel(65, 40), background);
}
