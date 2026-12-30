//! The passes that name, measure and outline what is in a 3D picture show a mesh with a skeleton in its pose.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, GeneratedMesh3d, Material3d, MeshData3d, Pose3d, Primitive3d,
    Projection3d, RiggedMesh3d, SkinWeights3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::CapturePass3d;
use render::readback::RgbaImage;
use render_core::mesh3d_gen::generate_primitive_mesh;

const SIZE: [u32; 2] = [128, 96];

fn vec3(v: [f32; 3]) -> Vec3Fx {
    let [x, y, z] = v.map(|n| Fx((n * 65536.0) as i32));
    Vec3Fx::new(x, y, z)
}

fn cube() -> GeneratedMesh3d {
    let own = generate_primitive_mesh(Primitive3d::Box);
    GeneratedMesh3d::new(MeshData3d {
        positions: own.vertices.iter().map(|v| vec3(v.pos)).collect(),
        normals: own.vertices.iter().map(|v| vec3(v.normal)).collect(),
        indices: own.indices.iter().map(|&i| u32::from(i)).collect(),
        ..MeshData3d::default()
    })
    .unwrap()
}

/// Where the cube is and how it is turned.
fn place() -> (Vec3Fx, QuatFx) {
    let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(25));
    (vec3([12.0, 0.5, 0.0]), turn)
}

/// The cube at its place, put there by a bone or by the item itself.
fn scene(by_bone: Option<bool>) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ONE,
        far: Fx::from_int(21),
    };
    let target = WorldPos3::ORIGIN.offset(vec3([12.0, 0.0, 0.0]));
    let eye = target.offset(vec3([0.0, 1.5, 4.0]));
    list.add_camera(Camera3d::look_at(eye, target, Vec3Fx::Y, projection));
    let (pos, rot) = place();
    let skin_pose = list.alloc_skin_pose(&[Affine3::from_trs(pos, rot, Vec3Fx::ONE)]);
    let (scale, material) = (Vec3Fx::ONE, Material3d::pbr(Color::White));
    let item = match by_bone {
        None => return list,
        Some(true) => DrawItem3d::RiggedMesh {
            pose: Pose3d {
                pos: WorldPos3::ORIGIN,
                rot: QuatFx::IDENTITY,
            },
            scale,
            mesh: RiggedMesh3d::new(cube(), vec![SkinWeights3d::one(0); 24]).unwrap(),
            skin_pose,
            material,
            textures: None,
            cast_shadows: true,
        },
        Some(false) => DrawItem3d::GeneratedMesh {
            pose: Pose3d {
                pos: WorldPos3::ORIGIN.offset(pos),
                rot,
            },
            scale,
            mesh: cube(),
            material,
            textures: None,
            cast_shadows: true,
        },
    };
    list.push(77, item);
    list
}

fn apart(a: &RgbaImage, b: &RgbaImage) -> usize {
    let pairs = a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4));
    let far = |(a, b): &(&[u8], &[u8])| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 2);
    pairs.filter(far).count()
}

#[test]
fn every_pass_shows_it_where_its_bones_put_it() {
    let passes = [
        CapturePass3d::WorldNormal,
        CapturePass3d::ObjectId,
        CapturePass3d::Wireframe,
        CapturePass3d::Clusters,
        CapturePass3d::DetailLevels,
    ];
    for pass in passes {
        // Each as the first thing that a renderer does.
        let mut cap = Capturer::new().unwrap();
        let mut shot = |by_bone| {
            let list = scene(by_bone);
            cap.capture_pass_3d(&list, &DrawList::default(), SIZE, pass)
                .unwrap()
        };
        let [posed, placed, empty] = [Some(true), Some(false), None].map(&mut shot);
        assert!(apart(&placed, &empty) > 150, "{pass:?}");
        let off = apart(&posed, &placed);
        assert!(off <= 8, "{pass:?}: {off}");
    }
    let mut cap = Capturer::new().unwrap();
    // Depth is spread over the colors of its picture, so compare the distances.
    let mut depth = |by_bone| {
        let found = cap.capture_depth_3d(&scene(Some(by_bone)), SIZE).unwrap();
        found.depth_metres
    };
    let (posed, placed) = (depth(true), depth(false));
    let near = |(a, b): &(&f32, &f32)| (*a - *b).abs() < 0.01;
    let same = posed.iter().zip(&placed).filter(near).count();
    assert!(same + 8 >= posed.len(), "{same}");
    assert!((2.0..5.0).contains(&posed[40 * 128 + 64]));
    let ids = cap.capture_ids_3d(&scene(Some(true)), SIZE).unwrap().ids;
    assert_eq!(ids[40 * 128 + 64], Some(77));
}
