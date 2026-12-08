//! Render contract conformance test 15, window half (Fixed rule 14): a frame with targets, cameras and a fixed
//! resolution drawn by a composer for a `Bgra8UnormSrgb` surface writes the same bytes, after channel order, as the
//! readback `capture_frame` returns. Only the final copy differs between the two.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, HudResolution, RenderPlan, Resolution, Scale, TargetDesc, TargetId,
    Viewport,
};
use game::{Color, DrawItem, DrawList, Rgba, Space, View};
use render::capture::Capturer;
use render::compose::{Composer, GameFrame};
use render::gpu::Gpu;
use render::readback::Readback;

const SIZE: [u32; 2] = [400, 240];
const THIRD: Fx = Fx(21627);

fn view(x: i32) -> View {
    View {
        center: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
        half_height: Fx::from_int(9),
    }
}

fn scene() -> DrawList {
    let mut list = DrawList::default();
    for (i, c) in [Color::Red, Color::Green, Color::Blue]
        .into_iter()
        .enumerate()
    {
        let i = i as i32;
        let disc = DrawItem::Circle {
            center: WorldPos::from_units(
                Fx::from_int(-8 + 8 * i) + THIRD,
                Fx::from_int(3 - 3 * i) + THIRD,
            ),
            radius: Fx::from_int(3),
            color: c,
        };
        list.push(i as u32 + 1, false, disc);
    }
    let light = DrawItem::Light {
        center: WorldPos::from_units(THIRD, THIRD),
        radius: Fx::from_int(8),
        color: Color::Orange,
        intensity: 200,
    };
    list.push(5, false, light);
    let mirror = DrawItem::Target {
        center: WorldPos::from_units(Fx::from_int(30) + THIRD, THIRD),
        half: Vec2Fx::new(Fx::from_int(6), Fx::from_int(4)),
        target: TargetId(1),
        source: None,
        angle: Angle::from_degrees(30),
        flip_x: false,
        flip_y: true,
        tint: Rgba::new(255, 200, 200, 220),
        layer: 5,
    };
    list.push(6, false, mirror);
    let bar = DrawItem::Rect {
        center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(60)),
        half: Vec2Fx::new(Fx::from_int(200), Fx::from_int(20)),
        color: Color::Yellow,
    };
    list.push_in(Space::Screen, 7, false, bar);
    list
}

fn plan() -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.camera(
        CameraId(0),
        CameraDesc::new(view(0))
            .viewport(Viewport::LEFT_HALF)
            .ambient(120),
    );
    let right = CameraDesc::new(view(30))
        .viewport(Viewport::RIGHT_HALF)
        .clear(Rgba::rgb(30, 40, 50));
    plan.camera(CameraId(1), right);
    plan.target(
        TargetId(1),
        TargetDesc::new([96, 64], view(0)).layers(0..=0).ambient(90),
    );
    plan.resolution(Resolution::Fixed {
        size: [200, 120],
        scale: Scale::Integer,
        hud: HudResolution::Native,
    });
    plan
}

#[test]
fn the_surface_copy_equals_the_readback() {
    let (list, plan) = (scene(), plan());
    let frame = GameFrame::still(&list, &plan, view(0), Some(Color::Black), 160, 4, 60);
    let (readback, report) = Capturer::new()
        .unwrap()
        .capture_frame(&frame, SIZE)
        .unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert!(!report.legacy_path);

    let gpu = Gpu::new_headless().expect("gpu");
    let format = wgpu::TextureFormat::Bgra8UnormSrgb;
    let mut composer = Composer::new(&gpu, format, &[], None);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("surface"),
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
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
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    composer.draw(&gpu, &mut encoder, &view, SIZE, &frame);
    let copy = Readback::new(&gpu, SIZE);
    copy.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    let mut surface = copy.finish(&gpu).unwrap();
    for p in surface.pixels.chunks_mut(4) {
        p.swap(0, 2);
    }
    assert!(
        surface == readback,
        "the surface bytes differ from the readback"
    );
}
