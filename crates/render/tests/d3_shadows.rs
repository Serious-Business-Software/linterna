#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Pose3d, Primitive3d,
    Projection3d, Sky3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::{SHADERS_3D_WGSL, SHADOW_3D_WGSL};

fn render_shadow_scene(cap: &mut Capturer, shadows: bool) -> render::readback::RgbaImage {
    let mut list = DrawList3d::default();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(80),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::from_int(4), Fx::from_int(7)),
        WorldPos3::default(),
        Vec3Fx::Y,
        proj,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Dim),
        ambient_intensity: Fx::ratio(1, 8),
        ..Environment3d::default()
    });
    // Ground plane at y = 0.
    list.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::default(),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(16), Fx::ONE, Fx::from_int(16)),
            shape: Primitive3d::Plane,
            material: Material3d::pbr(Color::White),
            cast_shadows: false,
        },
    );
    // Tall shadow-casting pillar at origin (y = 0..4).
    list.push(
        2,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::ONE, Fx::from_int(4), Fx::ONE),
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::Gray),
            cast_shadows: true,
        },
    );
    // Angled ramp on the left facing the light to check acne resistance.
    list.push(
        3,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::from_units(Fx::from_int(-3), Fx::ONE, Fx::ZERO),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::splat(Fx::from_int(2)),
            shape: Primitive3d::Ramp,
            material: Material3d::pbr(Color::White),
            cast_shadows: true,
        },
    );
    list.push(
        4,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::from_int(1), Fx::from_int(-1), Fx::ZERO)
                    .normalize_or_zero(),
            },
            color: Color::White,
            intensity: Fx::from_int(3),
            shadows,
        },
    );
    cap.capture_3d(&list, &DrawList::default(), [320, 180])
        .unwrap()
}

fn luma(px: [u8; 4]) -> u32 {
    (2126 * u32::from(px[0]) + 7152 * u32::from(px[1]) + 722 * u32::from(px[2])) / 10_000
}

#[test]
fn directional_shadow_darkens_ground_behind_pillar_without_ramp_acne() {
    let v_sh = render::shader::portable_violations(SHADOW_3D_WGSL);
    assert!(v_sh.is_empty(), "shadow.wgsl violations: {v_sh:?}");
    let v_main = render::shader::portable_violations(SHADERS_3D_WGSL);
    assert!(v_main.is_empty(), "shaders.wgsl violations: {v_main:?}");

    let mut cap = Capturer::new().unwrap();
    let shadowed = render_shadow_scene(&mut cap, true);
    let unshadowed = render_shadow_scene(&mut cap, false);

    // Ground to the right of the pillar (+X side) falls inside its shadow along +X (z = 0 projects near y = 90).
    let (sh, un) = (&shadowed, &unshadowed);
    let shadow_min = (84..96)
        .flat_map(|y| (178..225).map(move |x| luma(sh.pixel(x, y))))
        .min()
        .unwrap_or(255);
    let unshadowed_same = (84..96)
        .flat_map(|y| (178..225).map(move |x| luma(un.pixel(x, y))))
        .min()
        .unwrap_or(0);
    let lit_ground = luma(shadowed.pixel(160, 148));
    assert!(
        unshadowed_same >= shadow_min + 50,
        "expected pillar shadow ({shadow_min}) darker than unshadowed ({unshadowed_same})"
    );
    assert!(
        lit_ground >= shadow_min + 50,
        "expected lit ground ({lit_ground}) brighter than shadow ({shadow_min})"
    );

    // Angled ramp on the left must remain evenly lit without dark shadow acne speckles.
    let ramp_min = (76..92)
        .flat_map(|x| (62..76).map(move |y| luma(sh.pixel(x, y))))
        .min()
        .unwrap_or(0);
    assert!(
        ramp_min > 80,
        "unexpected dark acne on angled ramp face: ramp_min={ramp_min}"
    );
}
