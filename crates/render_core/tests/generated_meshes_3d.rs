//! Meshes a game makes while it runs move between ticks like every other item, and their shape changes at once.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, GeneratedMesh3d, Material3d, MeshData3d, Pose3d,
    Projection3d,
};
use render_core::frame3d::{DrawKind3d, build_frame_3d};

fn at(x: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::from_int(z))
}

fn triangle(size: i32) -> GeneratedMesh3d {
    let size = Fx::from_int(size);
    let corner = |x, y| Vec3Fx::new(x, y, Fx::ZERO);
    GeneratedMesh3d::new(MeshData3d {
        positions: vec![Vec3Fx::ZERO, corner(size, Fx::ZERO), corner(Fx::ZERO, size)],
        indices: vec![0, 1, 2],
        ..MeshData3d::default()
    })
    .unwrap()
}

fn list(x: i32, scale: i32, mesh: GeneratedMesh3d, alpha_mode: AlphaMode3d) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    list.set_camera(Camera3d::look_at(
        at(0, 0),
        at(0, -10),
        Vec3Fx::Y,
        projection,
    ));
    let item = DrawItem3d::GeneratedMesh {
        pose: Pose3d {
            pos: at(x, -5),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::splat(Fx::from_int(scale)),
        mesh,
        material: Material3d {
            alpha_mode,
            ..Material3d::pbr(Color::Red)
        },
        textures: None,
        cast_shadows: true,
    };
    list.push(7, item);
    list
}

#[test]
fn a_mesh_slides_between_ticks_even_as_its_shape_changes() {
    let before = list(0, 1, triangle(1), AlphaMode3d::Opaque);
    let now = list(2, 3, triangle(2), AlphaMode3d::Opaque);
    let frame = build_frame_3d(&before, &now, 0.5, 1.0).unwrap();
    let [found] = frame.opaque_draws[..] else {
        panic!("one mesh")
    };
    assert_eq!(found.kind, DrawKind3d::GeneratedMesh);
    assert_eq!((found.draw_id, found.item_index), (7, 0));
    assert_eq!(found.cam_rel_pos, [1.0, 0.0, -5.0]);
    assert_eq!(found.scale, [2.0; 3]);
    assert!(found.cast_shadows);
}

#[test]
fn a_see_through_mesh_is_sorted_with_the_see_through_items() {
    let glass = list(0, 1, triangle(1), AlphaMode3d::Blend);
    let frame = build_frame_3d(&glass, &glass, 1.0, 1.0).unwrap();
    assert!(frame.opaque_draws.is_empty());
    assert_eq!(frame.transparent_draws[0].cam_space_z, -5.0);
}
