#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Pose3d, Primitive3d,
    Projection3d, Shading3d, Sky3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::SHADERS_3D_WGSL;
use std::collections::BTreeSet;

fn render_sphere(
    cap: &mut Capturer,
    mut mat: Material3d,
    light: &DrawItem3d,
    ambient_fx: Fx,
) -> render::readback::RgbaImage {
    let mut list = DrawList3d::default();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(45),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(50),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(3)),
        WorldPos3::default(),
        Vec3Fx::Y,
        proj,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Gradient {
            zenith: Color::Cyan,
            horizon: Color::White,
            nadir: Color::Dim,
        },
        ambient_intensity: ambient_fx,
        ..Environment3d::default()
    });
    mat.base_color = Color::Gray;
    list.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::default(),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::splat(Fx::from_int(2)),
            shape: Primitive3d::Sphere,
            material: mat,
            cast_shadows: false,
        },
    );
    list.push(2, light.clone());
    cap.capture_3d(&list, &DrawList::default(), [160, 160])
        .unwrap()
}

fn luma(px: [u8; 4]) -> u32 {
    (2126 * u32::from(px[0]) + 7152 * u32::from(px[1]) + 722 * u32::from(px[2])) / 10_000
}

#[test]
fn ggx_glossy_beats_matte_and_toon_quantizes_bands() {
    let violations = render::shader::portable_violations(SHADERS_3D_WGSL);
    assert!(violations.is_empty(), "violations: {violations:?}");
    let mut cap = Capturer::new().unwrap();
    let dir_light = DrawItem3d::Light {
        kind: Light3dKind::Directional {
            direction: Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 2), Fx::from_int(-1))
                .normalize_or_zero(),
        },
        color: Color::White,
        intensity: Fx::from_int(2),
        shadows: false,
    };

    let mut glossy = Material3d::pbr(Color::Gray);
    glossy.roughness = 32;
    let glossy_img = render_sphere(&mut cap, glossy, &dir_light, Fx::ratio(1, 5));

    let mut matte = Material3d::pbr(Color::Gray);
    matte.roughness = 230;
    let matte_img = render_sphere(&mut cap, matte, &dir_light, Fx::ratio(1, 5));

    let peak = |img: &render::readback::RgbaImage| -> u32 {
        (30..130)
            .flat_map(|y| (30..130).map(move |x| luma(img.pixel(x, y))))
            .max()
            .unwrap_or(0)
    };
    let glossy_peak = peak(&glossy_img);
    let matte_peak = peak(&matte_img);
    assert!(
        glossy_peak >= matte_peak + 35,
        "expected glossy peak ({glossy_peak}) >= matte peak ({matte_peak}) + 35"
    );

    let mut toon = Material3d::pbr(Color::Gray);
    toon.shading = Shading3d::Toon;
    toon.roughness = 180;
    let toon_img = render_sphere(&mut cap, toon, &dir_light, Fx::ratio(1, 10));
    let mut lumas = BTreeSet::new();
    for y in 48..112 {
        lumas.insert(luma(toon_img.pixel(80, y)));
    }
    assert!(
        lumas.len() >= 2 && lumas.len() <= 8,
        "expected quantized toon diffuse bands across lit hemisphere, got {} distinct lumas: {lumas:?}",
        lumas.len()
    );

    // Also verify point light illuminates the sphere.
    let point_light = DrawItem3d::Light {
        kind: Light3dKind::Point {
            pos: WorldPos3::from_units(Fx::from_int(2), Fx::from_int(1), Fx::from_int(2)),
            range: Fx::from_int(10),
        },
        color: Color::White,
        intensity: Fx::from_int(4),
        shadows: false,
    };
    let pt_img = render_sphere(&mut cap, glossy, &point_light, Fx::ZERO);
    assert!(peak(&pt_img) > 80, "point light peak={}", peak(&pt_img));
}
