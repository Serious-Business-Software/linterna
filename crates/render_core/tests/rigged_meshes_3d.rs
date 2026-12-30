//! Meshes with a skeleton made while the game runs bend smoothly between ticks, also when another takes the place of one.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, GeneratedMesh3d, Material3d, MeshData3d, Pose3d,
    Projection3d, RiggedMesh3d, SkinWeights3d,
};
use render_core::frame3d::{DrawKind3d, build_frame_3d};

fn body(size: i32) -> RiggedMesh3d {
    let corner = |x: i32, y: i32| Vec3Fx::new(Fx::from_int(x * size), Fx::from_int(y), Fx::ZERO);
    let data = MeshData3d {
        positions: vec![corner(0, 0), corner(1, 0), corner(0, 1)],
        indices: vec![0, 1, 2],
        ..MeshData3d::default()
    };
    let mesh = GeneratedMesh3d::new(data).unwrap();
    RiggedMesh3d::new(mesh, vec![SkinWeights3d::one(1); 3]).unwrap()
}

/// Bones that are moved up by so many units.
fn bones(up: &[i32]) -> Vec<Affine3> {
    let bone = |y: &i32| {
        let by = Vec3Fx::new(Fx::ZERO, Fx::from_int(*y), Fx::ZERO);
        Affine3::from_trs(by, QuatFx::IDENTITY, Vec3Fx::ONE)
    };
    up.iter().map(bone).collect()
}

/// A list with a camera and nothing else.
fn empty() -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let ahead = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10));
    list.set_camera(Camera3d::look_at(
        WorldPos3::ORIGIN,
        ahead,
        Vec3Fx::Y,
        projection,
    ));
    list
}

fn list(mesh: RiggedMesh3d, up: &[i32], x: i32) -> DrawList3d {
    let mut list = empty();
    // Something before it, so that its bones are not the first ones.
    list.alloc_skin_pose(&bones(&[50, 60]));
    let skin_pose = list.alloc_skin_pose(&bones(up));
    let item = DrawItem3d::RiggedMesh {
        pose: Pose3d {
            pos: WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::from_int(-5)),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        mesh,
        skin_pose,
        material: Material3d::pbr(Color::Red),
        textures: None,
        cast_shadows: true,
    };
    list.push(7, item);
    list
}

/// Where the bones have moved to, halfway between two ticks.
fn halfway(before: &DrawList3d, now: &DrawList3d) -> Vec<f32> {
    let frame = build_frame_3d(before, now, 0.5, 1.0).unwrap();
    let [found] = frame.opaque_draws[..] else {
        panic!("one mesh")
    };
    let DrawKind3d::RiggedMesh(palette) = found.kind else {
        panic!("{:?}", found.kind)
    };
    assert!(found.cast_shadows && found.draw_id == 7);
    let bones = &frame.skin_palettes[palette as usize];
    bones.iter().map(|rows| rows[1][3]).collect()
}

#[test]
fn it_bends_between_ticks_even_as_the_body_changes() {
    let before = list(body(1), &[0, 2], 0);
    assert_eq!(halfway(&before, &list(body(1), &[4, 4], 2)), [2.0, 3.0]);
    assert_eq!(halfway(&before, &list(body(3), &[4, 4], 2)), [2.0, 3.0]);
    // With another number of bones there is nothing to go on from.
    assert_eq!(halfway(&before, &list(body(1), &[4], 2)), [4.0]);
    assert_eq!(halfway(&list(body(1), &[], 0), &before), [0.0, 2.0]);
    let mut snapped = empty();
    let skin_pose = snapped.alloc_skin_pose(&bones(&[4, 4]));
    let DrawItem3d::RiggedMesh { pose, mesh, .. } = before.items()[0].2.clone() else {
        panic!("a rigged mesh")
    };
    let see_through = Material3d {
        alpha_mode: AlphaMode3d::Blend,
        ..Material3d::pbr(Color::Red)
    };
    snapped.push_snapped(
        7,
        DrawItem3d::RiggedMesh {
            pose,
            scale: Vec3Fx::ONE,
            mesh,
            skin_pose,
            material: see_through,
            textures: None,
            cast_shadows: false,
        },
    );
    let frame = build_frame_3d(&before, &snapped, 0.5, 1.0).unwrap();
    assert!(frame.opaque_draws.is_empty() && frame.transparent_draws.len() == 1);
    assert_eq!(frame.skin_palettes[0][1][1][3], 4.0);
}
