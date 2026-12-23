#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Fog3d, Light3dKind, Material3d, Pose3d,
    Primitive3d, Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::{SHADERS_3D_WGSL, TONEMAP_3D_WGSL};

fn render_env_scene(cap: &mut Capturer, tonemap: Tonemap3d) -> render::readback::RgbaImage {
    let mut list = DrawList3d::default();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(120),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::default(),
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-1)),
        Vec3Fx::Y,
        proj,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Gradient {
            zenith: Color::Blue,
            horizon: Color::White,
            nadir: Color::Dim,
        },
        ambient_intensity: Fx::ratio(1, 5),
        fog: Some(Fog3d {
            color: Color::Cyan,
            density: Fx::ratio(1, 10),
            start_dist: Fx::from_int(5),
            height_falloff: Fx::ZERO,
        }),
        tonemap,
    });
    // Overbright foreground orange-red sphere at z = -3.
    let mut sph_mat = Material3d::pbr(Color::Rgba(Rgba::new(255, 60, 10, 255)));
    sph_mat.roughness = 80;
    list.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-3)),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::splat(Fx::from_int(2)),
            shape: Primitive3d::Sphere,
            material: sph_mat,
            cast_shadows: false,
        },
    );
    // Far dark slate box at z = -40 off to the right (well clear of top sky and center sphere).
    list.push(
        2,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::from_units(Fx::from_int(12), Fx::from_int(-2), Fx::from_int(-40)),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::splat(Fx::from_int(12)),
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::Dim),
            cast_shadows: false,
        },
    );
    list.push(
        3,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 3), Fx::from_int(-1))
                    .normalize_or_zero(),
            },
            color: Color::White,
            intensity: Fx::from_int(8),
            shadows: false,
        },
    );
    cap.capture_3d(&list, &DrawList::default(), [320, 180])
        .unwrap()
}

#[test]
fn sky_gradient_exponential_fog_and_filmic_tonemap_work_portably() {
    let v_main = render::shader::portable_violations(SHADERS_3D_WGSL);
    assert!(v_main.is_empty(), "shaders.wgsl violations: {v_main:?}");
    let v_tm = render::shader::portable_violations(TONEMAP_3D_WGSL);
    assert!(v_tm.is_empty(), "tonemap.wgsl violations: {v_tm:?}");

    let mut cap = Capturer::new().unwrap();
    let agx_img = render_env_scene(&mut cap, Tonemap3d::Agx);

    // 1. Top-row sky pixel matches zenith blue and transitions from brighter horizon sky.
    let top_sky = agx_img.pixel(40, 2);
    let horizon_sky = agx_img.pixel(40, 88);
    assert!(
        top_sky[2] > top_sky[0] + 40 && top_sky[2] > 110,
        "top_sky={top_sky:?}"
    );
    assert!(
        horizon_sky[0] > top_sky[0] + 20 && horizon_sky[1] > top_sky[1] + 20,
        "horizon={horizon_sky:?} vs top={top_sky:?}"
    );

    // 2. Far Color::Dim box at z = -40 blends heavily toward bright cyan fog.
    let far_box = agx_img.pixel(225, 98);
    assert!(
        far_box[2] > 120 && far_box[1] > 110,
        "far_box should blend toward cyan fog, got {far_box:?}"
    );

    // 3. Overbright red-orange sphere highlight desaturates smoothly under AgX (no [255, 0, 0] clipping).
    let mut peak = [0u8; 4];
    let mut best_sum = 0u32;
    for y in 65..115 {
        for x in 135..185 {
            let p = agx_img.pixel(x, y);
            let s = u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]);
            if s > best_sum {
                best_sum = s;
                peak = p;
            }
        }
    }
    assert!(
        peak[0] > 200 && peak[1] > 100 && peak[2] > 50,
        "AgX overbright highlight should desaturate toward warm white, got {peak:?}"
    );

    // 4. ACES and None also render cleanly without errors.
    let aces_img = render_env_scene(&mut cap, Tonemap3d::Aces);
    let none_img = render_env_scene(&mut cap, Tonemap3d::None);
    assert!(aces_img.pixel(40, 2)[2] > 100);
    assert!(none_img.pixel(40, 2)[2] > 100);
}
