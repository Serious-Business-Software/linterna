//! Light between surfaces costs less at lower detail, and a device that cannot do it draws the picture without it.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Lighting3d, Material3d, Pose3d, Primitive3d,
    Projection3d, Sky3d, Tonemap3d,
};
use game::render::{Detail, RenderPlan};
use game::{Color, DrawList, View};
use render::capture::Capturer;
use render::d3::Renderer3d;
use render::d3::near::{near_cost, surveys_run};
use render::gpu::Gpu;
use render_core::game_frame::GameFrame;
use wgpu::{TextureFormatFeatures, TextureUsages};

const SIZE: [u32; 2] = [160, 120];

/// A white floor and a wall under an even sky.
fn corner(lighting: Lighting3d) -> DrawList3d {
    let mut list = DrawList3d::new();
    let at = |y, z| WorldPos3::from_units(Fx::ZERO, Fx::ratio(y, 10), Fx::ratio(z, 10));
    list.set_camera(Camera3d::look_at(
        at(40, 60),
        at(0, 0),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(50),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::White),
        ambient_intensity: Fx::ratio(1, 2),
        fog: None,
        tonemap: Tonemap3d::None,
    });
    for (id, pos, [w, h, d]) in [(1, at(-5, 0), [20, 1, 20]), (2, at(10, -10), [20, 2, 1])] {
        list.push(
            id,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos,
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::new(Fx::from_int(w), Fx::from_int(h), Fx::from_int(d)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::White),
                cast_shadows: false,
            },
        );
    }
    list.set_lighting(lighting);
    list
}

#[test]
fn lower_detail_looks_in_fewer_places() {
    let levels = [Detail::Full, Detail::High, Detail::Medium, Detail::Low];
    let work = |detail, reduced| {
        let cost = near_cost(detail, reduced);
        cost.lines * cost.places * 1000 / cost.divisor.pow(2)
    };
    for pair in levels.windows(2) {
        assert!(work(pair[1], false) < work(pair[0], false), "{pair:?}");
    }
    for detail in levels {
        assert!(work(detail, true) <= work(Detail::Medium, false));
        assert!(work(detail, true) <= work(detail, false));
    }
}

#[test]
fn the_foot_of_a_wall_is_darker_at_every_level_and_the_textures_shrink() {
    let mut cap = Capturer::new().unwrap();
    let mut last = u64::MAX;
    // Without bounce, since a white wall hands back as much light as it keeps out.
    let contact = Lighting3d {
        bounce: Fx::ZERO,
        ..Lighting3d::default()
    };
    for detail in [Detail::Full, Detail::High, Detail::Medium, Detail::Low] {
        cap.composer().set_detail(detail);
        let mut foot = |lighting| {
            let img = cap
                .capture_3d(&corner(lighting), &DrawList::default(), SIZE)
                .unwrap();
            let around = (0..75).map(|i| i32::from(img.pixel(70 + i % 15, 55 + i / 15)[1]));
            around.sum::<i32>() / 75
        };
        let dark = foot(Lighting3d::LIGHTS_ONLY) - foot(contact);
        assert!(dark > 3, "{detail:?}: {dark}");
        let bytes = cap.composer().d3().lighting_stats().texture_bytes;
        assert!(bytes < last, "{detail:?}: {bytes}");
        last = bytes;
    }
}

#[test]
fn a_device_that_cannot_survey_draws_the_picture_without_and_says_so_once() {
    let gpu = Gpu::new_headless().unwrap();
    let mut d3 = Renderer3d::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    d3.assume_near_light(false);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let mut stats = |lighting| {
        let list = corner(lighting);
        let flat = DrawList::default();
        let view = View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::ONE,
        };
        let plan = RenderPlan::default();
        let mut frame = GameFrame::still(&flat, &plan, view, None, 255, 0, 60);
        (frame.prev_3d, frame.curr_3d) = (&list, &list);
        d3.render_game_frame(
            &gpu,
            &target.create_view(&Default::default()),
            SIZE,
            &frame,
            false,
        );
        (d3.lighting_stats(), d3.take_lighting_messages())
    };
    let (without, silent) = stats(Lighting3d::LIGHTS_ONLY);
    assert!(silent.is_empty(), "{silent:?}");
    let (first, said) = stats(Lighting3d::default());
    assert_eq!(first, without);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("render: "), "{said:?}");
    assert!(stats(Lighting3d::default()).1.is_empty());
}

#[test]
fn a_survey_needs_a_texture_that_can_be_drawn_to_and_read() {
    let with = |allowed_usages| {
        surveys_run(&TextureFormatFeatures {
            allowed_usages,
            flags: wgpu::TextureFormatFeatureFlags::empty(),
        })
    };
    let (draw, read) = (
        TextureUsages::RENDER_ATTACHMENT,
        TextureUsages::TEXTURE_BINDING,
    );
    assert!(with(draw | read));
    assert!(!with(draw) && !with(read) && !with(TextureUsages::empty()));
}
