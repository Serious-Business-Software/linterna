//! Render contract conformance test 17: a scene rendered into a target and drawn at 1:1 with `Nearest` matches
//! drawing it straight into that rectangle, and the drawn target's `source`, flips, angle and tint do what they say.
//! The output is 320 by 180 at ten pixels a unit; the target is 160 by 90 at the same scale, drawn over pixels 80 to
//! 240 by 45 to 135.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, TargetDesc, TargetId};
use game::{Color, DrawItem, DrawList, Rgba, SourceRect, View};
use render::compare::{Class, check};
use render::compose::{Composer, GameFrame};
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use render::readback::{Readback, RgbaImage};

const SIZE: [u32; 2] = [320, 180];
/// A third of a unit, so no pixel centre samples a shape exactly on a texel edge.
const THIRD: Fx = Fx(21627);

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x) + THIRD, Fx::from_int(y) + THIRD)
}

fn view(half_height: Fx) -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height,
    }
}

/// Shapes on layer 0, all inside the target's view of 16 by 9 units.
fn scene(list: &mut DrawList) {
    let rect = |x, y, hx: i32, hy: i32, color| DrawItem::Rect {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy)),
        color,
    };
    list.push(1, false, rect(-5, 1, 2, 2, Color::Red));
    list.push(2, false, rect(3, -3, 3, 1, Color::Blue));
    list.push(3, false, rect(-2, -3, 1, 1, Color::White));
    let disc = DrawItem::Circle {
        center: pos(4, 1),
        radius: Fx::from_int(2),
        color: Color::Green,
    };
    list.push(4, false, disc);
}

/// The target drawn on layer 5 at the centre of the world, `size` units across, with `edit` applied.
fn drawn(size: [i32; 2], edit: impl Fn(&mut DrawItem)) -> DrawList {
    let mut list = DrawList::default();
    scene(&mut list);
    let mut item = DrawItem::Target {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx(size[0] * 32768), Fx(size[1] * 32768)),
        target: TargetId(1),
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::rgb(255, 255, 255),
        layer: 5,
    };
    edit(&mut item);
    list.push(9, false, item);
    list
}

fn draw(gpu: &Gpu, composer: &mut Composer, list: &DrawList, plan: &RenderPlan) -> RgbaImage {
    let frame = GameFrame::still(
        list,
        plan,
        view(Fx::from_int(9)),
        Some(Color::Black),
        255,
        1,
        60,
    );
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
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
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let report = composer.draw(gpu, &mut encoder, &output, SIZE, &frame);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let readback = Readback::new(gpu, SIZE);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    readback.finish(gpu).unwrap()
}

/// The main camera shows layer 5 only, and target 1 (opaque, the background's colour) shows layer 0.
fn target_plan() -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.camera(
        CameraId(0),
        CameraDesc::new(view(Fx::from_int(9))).layers(5..=5),
    );
    let desc = TargetDesc::new([160, 90], view(Fx(9 * 32768)))
        .layers(0..=0)
        .clear(Rgba::rgb(10, 10, 12));
    plan.target(TargetId(1), desc);
    plan
}

/// `direct` with each pixel of the target's rectangle replaced by `f(x, y)`.
fn expect(direct: &RgbaImage, f: impl Fn(u32, u32) -> Option<[u8; 4]>) -> RgbaImage {
    let mut out = direct.clone();
    for y in 0..SIZE[1] {
        for x in 0..SIZE[0] {
            if let Some(p) = f(x, y) {
                let i = ((y * SIZE[0] + x) * 4) as usize;
                out.pixels[i..i + 4].copy_from_slice(&p);
            }
        }
    }
    out
}

fn inside(x: u32, y: u32, r: [u32; 4]) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

#[test]
fn a_target_drawn_one_to_one_matches_a_direct_draw() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, &[], None);
    let mut direct_plan = RenderPlan::default();
    direct_plan.camera(
        CameraId(0),
        CameraDesc::new(view(Fx::from_int(9))).layers(0..=0),
    );
    let direct = draw(&gpu, &mut composer, &drawn([16, 9], |_| {}), &direct_plan);
    let one_to_one = draw(&gpu, &mut composer, &drawn([16, 9], |_| {}), &target_plan());
    check(&one_to_one, &direct, Class::Near).unwrap();

    let area = [80, 45, 160, 90];
    let d = &direct;
    let mirror = |fx: bool, fy: bool| {
        expect(d, move |x, y| {
            let sx = if fx { 80 + 239 - x } else { x };
            let sy = if fy { 45 + 134 - y } else { y };
            inside(x, y, area).then(|| d.pixel(sx, sy))
        })
    };
    for (fx, fy) in [(true, false), (false, true), (true, true)] {
        let flipped = drawn([16, 9], |i| {
            if let DrawItem::Target { flip_x, flip_y, .. } = i {
                (*flip_x, *flip_y) = (fx, fy);
            }
        });
        let image = draw(&gpu, &mut composer, &flipped, &target_plan());
        check(&image, &mirror(fx, fy), Class::Near)
            .unwrap_or_else(|e| panic!("flips {fx} {fy}: {e}"));
    }

    let turned = drawn([16, 9], |i| {
        if let DrawItem::Target { angle, .. } = i {
            *angle = Angle::HALF_TURN;
        }
    });
    let image = draw(&gpu, &mut composer, &turned, &target_plan());
    check(&image, &mirror(true, true), Class::Near).unwrap();

    // Target pixels 40..120 by 20..60 drawn 8 by 4 units at the centre, over output pixels 120..200 by 70..110.
    let cut = drawn([8, 4], |i| {
        if let DrawItem::Target { source, .. } = i {
            *source = Some(SourceRect::new(40, 20, 80, 40));
        }
    });
    let image = draw(&gpu, &mut composer, &cut, &target_plan());
    let mut background = direct.clone();
    for p in background.pixels.chunks_mut(4) {
        p.copy_from_slice(&direct.pixel(0, 0));
    }
    let cut_expected = expect(&background, |x, y| {
        inside(x, y, [120, 70, 80, 40]).then(|| direct.pixel(x, y - 5))
    });
    check(&image, &cut_expected, Class::Near).unwrap();

    // A source past the target's edge is clamped to it: the whole target again.
    let clamped = drawn([16, 9], |i| {
        if let DrawItem::Target { source, .. } = i {
            *source = Some(SourceRect::new(0, 0, 4000, 4000));
        }
    });
    check(
        &draw(&gpu, &mut composer, &clamped, &target_plan()),
        &direct,
        Class::Near,
    )
    .unwrap();

    let red = drawn([16, 9], |i| {
        if let DrawItem::Target { tint, .. } = i {
            *tint = Rgba::rgb(255, 0, 0);
        }
    });
    let image = draw(&gpu, &mut composer, &red, &target_plan());
    let tinted = expect(&direct, |x, y| {
        inside(x, y, area).then(|| {
            let [r, _, _, a] = direct.pixel(x, y);
            [r, 0, 0, a]
        })
    });
    check(&image, &tinted, Class::Near).unwrap();
}
