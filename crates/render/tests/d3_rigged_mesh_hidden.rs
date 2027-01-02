//! A rigged mesh that is out of view stays on the graphics card for as long as the game draws it.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, GeneratedMesh3d, Material3d, MeshData3d, Pose3d,
    Projection3d, RiggedMesh3d, SkinWeights3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::generated::GeneratedStats3d;

fn triangle(size: i32) -> RiggedMesh3d {
    let at = |x, y| Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::ZERO);
    let data = MeshData3d {
        positions: vec![at(-size, -size), at(size, -size), at(0, size)],
        indices: vec![0, 1, 2],
        ..MeshData3d::default()
    };
    let skin = vec![SkinWeights3d::one(0); 3];
    RiggedMesh3d::new(GeneratedMesh3d::new(data).unwrap(), skin).unwrap()
}

/// Draws the meshes in front of the camera, or behind it, and returns what the graphics card has.
fn draw(cap: &mut Capturer, meshes: &[RiggedMesh3d], behind: bool) -> GeneratedStats3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let along = |z| WorldPos3::ORIGIN.offset(Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(z)));
    list.set_camera(Camera3d::look_at(
        along(0),
        along(-1),
        Vec3Fx::Y,
        projection,
    ));
    for mesh in meshes {
        let skin_pose = list.alloc_skin_pose(&[]);
        let item = DrawItem3d::RiggedMesh {
            pose: Pose3d {
                pos: along(if behind { 50 } else { -10 }),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: mesh.clone(),
            skin_pose,
            material: Material3d::pbr(Color::White),
            textures: None,
            cast_shadows: false,
        };
        list.push(1, item);
    }
    cap.capture_3d(&list, &DrawList::default(), [64, 64])
        .unwrap();
    cap.composer().d3().generated_stats()
}

/// One pose and several go different ways in the renderer.
#[test]
fn hidden_meshes_are_not_uploaded_again() {
    let all = [triangle(1), triangle(2)];
    for count in [1, 2] {
        let (mut cap, meshes) = (Capturer::new().unwrap(), &all[..count]);
        let first = draw(&mut cap, meshes, false);
        assert_eq!((first.meshes, first.uploads), (count, count as u64));
        for frame in 0..6 {
            let hidden = draw(&mut cap, meshes, true);
            assert_eq!(hidden, first, "{count} meshes, hidden frame {frame}");
        }
        assert_eq!(draw(&mut cap, meshes, false), first, "{count} meshes");
    }
}

#[test]
fn meshes_that_are_not_drawn_any_more_are_given_back() {
    let mut cap = Capturer::new().unwrap();
    let meshes = [triangle(1), triangle(2)];
    draw(&mut cap, &meshes, false);
    for _ in 0..3 {
        draw(&mut cap, &meshes[..1], true);
    }
    assert_eq!(draw(&mut cap, &meshes[..1], true).meshes, 1);
}
