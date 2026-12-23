#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d, Projection3d};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::SHADERS_3D_WGSL;

#[test]
fn portable_3d_shader_occludes_by_hardware_depth_regardless_of_push_order() {
    let violations = render::shader::portable_violations(SHADERS_3D_WGSL);
    assert!(violations.is_empty(), "violations: {violations:?}");
    let mut cap = Capturer::new().unwrap();
    let mut list = DrawList3d::default();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::default(),
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-1)),
        Vec3Fx::Y,
        proj,
    ));
    let box_item = |z: i32, scale: Vec3Fx, color: Color| DrawItem3d::Primitive {
        pose: Pose3d {
            pos: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(z)),
            rot: QuatFx::IDENTITY,
        },
        scale,
        shape: Primitive3d::Box,
        material: Material3d::pbr(color),
        cast_shadows: false,
    };
    // Near red box pushed FIRST; larger far blue box pushed SECOND.
    list.push(1, box_item(-4, Vec3Fx::ONE, Color::Red));
    list.push(2, box_item(-8, Vec3Fx::splat(Fx::from_int(4)), Color::Blue));
    let img = cap
        .capture_3d(&list, &DrawList::default(), [320, 180])
        .unwrap();
    let center = img.pixel(160, 90);
    let edge = img.pixel(120, 90);
    assert!(center[0] > 150 && center[2] < 60, "center={center:?}");
    assert!(edge[2] > 150 && edge[0] < 60, "edge={edge:?}");
}
