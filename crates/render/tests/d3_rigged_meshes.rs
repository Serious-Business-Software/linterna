//! Meshes with a skeleton that a game makes while it runs: they look like the same mesh bent by hand, another body shows
//! at once, and what is not drawn any more is given back.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Environment3d, GeneratedMesh3d, Light3dKind,
    Lighting3d, Material3d, MeshData3d, Pose3d, Primitive3d, Projection3d, RiggedMesh3d,
    SkinWeights3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::rigged::skinned_corners;
use render::readback::RgbaImage;
use render_core::mesh3d_gen::generate_primitive_mesh;

const SIZE: [u32; 2] = [160, 120];
/// Bones out of order, and one past the 64 that the graphics card has at a time.
const JOINTS: [u16; 3] = [70, 3, 9];

/// Tenths of a unit.
fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

/// A standing strip of three boxes, each on a bone of its own, and a box that all three pull at.
fn strip() -> (MeshData3d, Vec<SkinWeights3d>) {
    let (mut data, mut skin) = (MeshData3d::default(), Vec::new());
    let cube = generate_primitive_mesh(Primitive3d::Box);
    let vec3 = |v: [f32; 3]| v.map(|n| Fx((n * 65_536.0) as i32));
    let [a, b, c] = JOINTS;
    let mixed = SkinWeights3d {
        joints: [b, a, 5, c],
        weights: [Fx::from_int(2), Fx::ONE, Fx::ZERO, Fx::ratio(1, 2)],
    };
    let ones = JOINTS.map(SkinWeights3d::one);
    for (i, weights) in ones.into_iter().chain([mixed]).enumerate() {
        let first = data.positions.len() as u32;
        let up = v(0, 12 * i as i32 - 15, 0);
        for vertex in &cube.vertices {
            let ([x, y, z], [nx, ny, nz]) = (vec3(vertex.pos), vec3(vertex.normal));
            data.positions.push(Vec3Fx::new(x, y, z) + up);
            data.normals.push(Vec3Fx::new(nx, ny, nz));
            skin.push(weights);
        }
        data.indices
            .extend(cube.indices.iter().map(|n| first + u32::from(*n)));
    }
    (data, skin)
}

fn rigged() -> RiggedMesh3d {
    let (data, skin) = strip();
    RiggedMesh3d::new(GeneratedMesh3d::new(data).unwrap(), skin).unwrap()
}

/// 71 bones, of which only the three of the strip move, each in its own way.
fn bent() -> Vec<Affine3> {
    let bone = |by, degrees| {
        let turn = QuatFx::from_axis_angle(v(3, 2, 10), Angle::from_degrees(degrees));
        Affine3::from_trs(by, turn, Vec3Fx::ONE)
    };
    // The others would throw the strip out of the picture.
    let mut pose = vec![bone(v(900, 0, 0), 0); 71];
    let ways = [
        bone(v(-6, 0, 0), 10),
        bone(v(4, 1, 5), -25),
        bone(v(8, 0, 0), 40),
    ];
    for (joint, way) in JOINTS.into_iter().zip(ways) {
        pose[usize::from(joint)] = way;
    }
    pose
}

/// The strip with every corner moved here, as the shader is to move it.
fn by_hand(pose: &[Affine3]) -> GeneratedMesh3d {
    let (mut data, skin) = strip();
    let mix = |skin: &SkinWeights3d, moved: &dyn Fn(Affine3) -> Vec3Fx| {
        let sum: f64 = skin.weights.iter().map(|w| f64::from(w.0)).sum();
        let mut there = [0.0; 3];
        for (joint, weight) in skin.joints.iter().zip(skin.weights) {
            let to = moved(pose[usize::from(*joint)]);
            for (t, p) in there.iter_mut().zip([to.x, to.y, to.z]) {
                *t += f64::from(p.0) * f64::from(weight.0) / sum;
            }
        }
        let [x, y, z] = there.map(|t| Fx(t as i32));
        Vec3Fx::new(x, y, z)
    };
    for ((p, n), skin) in data.positions.iter_mut().zip(&mut data.normals).zip(&skin) {
        let (from, facing) = (*p, *n);
        *p = mix(skin, &|bone| bone.apply(from));
        *n = mix(skin, &|bone| bone.apply_vector(facing));
    }
    GeneratedMesh3d::new(data).unwrap()
}

/// A floor, a sun with shadows, and a camera that looks at a place.
fn stage(target: Vec3Fx) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let target = WorldPos3::ORIGIN.offset(target);
    let eye = target.offset(v(20, 30, 90));
    list.set_camera(Camera3d::look_at(eye, target, Vec3Fx::Y, projection));
    list.set_environment(Environment3d::default());
    let sun = DrawItem3d::Light {
        kind: Light3dKind::Directional {
            direction: v(-5, -10, -5),
        },
        color: Color::White,
        intensity: Fx::from_int(3),
        shadows: true,
    };
    list.push(1, sun);
    let floor = DrawItem3d::Primitive {
        pose: Pose3d {
            pos: target.offset(v(0, -30, 0)),
            rot: QuatFx::IDENTITY,
        },
        scale: v(200, 10, 200),
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::White),
        cast_shadows: false,
    };
    list.push(2, floor);
    list
}

fn paint(alpha_mode: AlphaMode3d) -> Material3d {
    Material3d {
        alpha_mode,
        metallic: 60,
        ..Material3d::pbr(Color::Rgba(Rgba::new(230, 120, 60, 160)))
    }
}

const STILL: Pose3d = Pose3d {
    pos: WorldPos3::ORIGIN,
    rot: QuatFx::IDENTITY,
};

fn put_rigged(list: &mut DrawList3d, mesh: &RiggedMesh3d, pose: &[Affine3], paint: Material3d) {
    // Not the first bones of the list.
    list.alloc_skin_pose(&pose[..pose.len().min(2)]);
    let skin_pose = list.alloc_skin_pose(pose);
    let item = DrawItem3d::RiggedMesh {
        pose: STILL,
        scale: v(10, 12, 8),
        mesh: mesh.clone(),
        skin_pose,
        material: paint,
        textures: None,
        cast_shadows: true,
    };
    list.push(9, item);
}

fn put_plain(list: &mut DrawList3d, mesh: &GeneratedMesh3d, paint: Material3d) {
    let item = DrawItem3d::GeneratedMesh {
        pose: STILL,
        scale: v(10, 12, 8),
        mesh: mesh.clone(),
        material: paint,
        textures: None,
        cast_shadows: true,
    };
    list.push(9, item);
}

fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// How many pixels differ by more than rounding does.
fn apart(a: &RgbaImage, b: &RgbaImage) -> usize {
    let pairs = a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4));
    let far = |(a, b): &(&[u8], &[u8])| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 6);
    pairs.filter(far).count()
}

#[test]
fn it_bends_like_the_same_mesh_bent_by_hand() {
    let mut cap = Capturer::new().unwrap();
    let (mesh, pose) = (rigged(), bent());
    let hand = by_hand(&pose);
    let ways = [
        AlphaMode3d::Opaque,
        AlphaMode3d::Blend,
        AlphaMode3d::Mask { cutoff: 90 },
    ];
    for alpha in ways {
        for lighting in [None, Some(Lighting3d::default())] {
            let scene = |put: &dyn Fn(&mut DrawList3d)| {
                let mut list = stage(Vec3Fx::ZERO);
                if let Some(lighting) = lighting {
                    list.set_lighting(lighting);
                }
                put(&mut list);
                list
            };
            let bare = picture(&mut cap, &scene(&|_| ()));
            let posed = scene(&|list| put_rigged(list, &mesh, &pose, paint(alpha)));
            let posed = picture(&mut cap, &posed);
            let rest = scene(&|list| put_rigged(list, &mesh, &[], paint(alpha)));
            let rest = picture(&mut cap, &rest);
            let wanted = scene(&|list| put_plain(list, &hand, paint(alpha)));
            let wanted = picture(&mut cap, &wanted);
            let straight = GeneratedMesh3d::new(strip().0).unwrap();
            let straight = scene(&|list| put_plain(list, &straight, paint(alpha)));
            let straight = picture(&mut cap, &straight);
            assert!(apart(&bare, &posed) > 1_000 && apart(&rest, &posed) > 700);
            // Edges can fall on the other side of the middle of a pixel.
            let off = [apart(&posed, &wanted), apart(&rest, &straight)];
            assert!(
                off[0] <= 25 && off[1] <= 25,
                "{alpha:?} {lighting:?} {off:?}"
            );
        }
    }
}

#[test]
fn each_body_is_uploaded_once_and_given_back() {
    let mut cap = Capturer::new().unwrap();
    let (data, mut skin) = strip();
    let first = rigged();
    skin.iter_mut().for_each(|s| *s = SkinWeights3d::one(3));
    let second = RiggedMesh3d::new(first.mesh().clone(), skin).unwrap();
    let stats = |cap: &mut Capturer| cap.composer().d3().generated_stats();
    let solid = paint(AlphaMode3d::Opaque);
    let mut all = stage(Vec3Fx::ZERO);
    put_plain(&mut all, first.mesh(), solid);
    put_rigged(&mut all, &first, &bent(), solid);
    put_rigged(&mut all, &second, &bent(), solid);
    picture(&mut cap, &all);
    let held = stats(&mut cap);
    assert_eq!((held.meshes, held.uploads), (3, 3));
    // Vertices of 44, 44 and 32 bytes and short indices.
    let (vertices, indices) = (data.positions.len() as u64, data.indices.len() as u64);
    assert_eq!(held.bytes, vertices * 120 + indices * 6);
    let show = |cap: &mut Capturer, mesh: &RiggedMesh3d| {
        let mut list = stage(Vec3Fx::ZERO);
        put_rigged(&mut list, mesh, &bent(), solid);
        picture(cap, &list)
    };
    let one = show(&mut cap, &first);
    let other = show(&mut cap, &second);
    let mut plain = stage(Vec3Fx::ZERO);
    put_plain(&mut plain, first.mesh(), solid);
    let plain = picture(&mut cap, &plain);
    assert!(apart(&one, &other) > 500, "the new body shows at once");
    assert!(apart(&plain, &one) > 500 && apart(&plain, &other) > 500);
    let before = stats(&mut cap).uploads;
    for _ in 0..3 {
        // Made again from the same numbers.
        assert_eq!(apart(&show(&mut cap, &rigged()), &one), 0);
    }
    let held = stats(&mut cap);
    assert_eq!((held.meshes, held.uploads), (1, before + 1));
    for _ in 0..3 {
        picture(&mut cap, &stage(Vec3Fx::ZERO));
    }
    assert_eq!(stats(&mut cap).meshes, 0);
}

/// The pose takes the strip 40 units away from where it was made.
#[test]
fn it_is_seen_and_casts_its_shadow_where_the_pose_puts_it() {
    let mut cap = Capturer::new().unwrap();
    let far = v(400, 0, 0);
    let away = Affine3::from_trs(far, QuatFx::IDENTITY, Vec3Fx::ONE);
    let pose: Vec<_> = bent().iter().map(|bone| away.then(*bone)).collect();
    let mut list = stage(far);
    put_rigged(&mut list, &rigged(), &pose, paint(AlphaMode3d::Opaque));
    let posed = picture(&mut cap, &list);
    let mut list = stage(far);
    put_plain(&mut list, &by_hand(&pose), paint(AlphaMode3d::Opaque));
    let wanted = picture(&mut cap, &list);
    assert!(apart(&picture(&mut cap, &stage(far)), &wanted) > 1_000);
    let off = apart(&posed, &wanted);
    assert!(off <= 25, "{off}");
}

#[test]
fn odd_poses_and_meshes_do_no_harm() {
    let mut cap = Capturer::new().unwrap();
    let bare = picture(&mut cap, &stage(Vec3Fx::ZERO));
    let mut list = stage(Vec3Fx::ZERO);
    let none = RiggedMesh3d::new(GeneratedMesh3d::default(), Vec::new()).unwrap();
    put_rigged(&mut list, &none, &bent(), paint(AlphaMode3d::Opaque));
    assert_eq!(apart(&picture(&mut cap, &list), &bare), 0);
    let flat = Affine3::from_trs(Vec3Fx::ZERO, QuatFx::IDENTITY, Vec3Fx::ZERO);
    let huge = Vec3Fx::splat(Fx(i32::MAX));
    let huge = Affine3::from_trs(huge, QuatFx::IDENTITY, huge);
    for pose in [vec![flat; 71], vec![huge; 71], bent()[..4].to_vec()] {
        let mut list = stage(Vec3Fx::ZERO);
        put_rigged(&mut list, &rigged(), &pose, paint(AlphaMode3d::Opaque));
        picture(&mut cap, &list);
    }
    assert_eq!(apart(&picture(&mut cap, &stage(Vec3Fx::ZERO)), &bare), 0);
}

#[test]
fn weights_are_shared_out_in_full() {
    let most = Fx(i32::MAX);
    let skin = |weights: [Fx; 4]| SkinWeights3d {
        joints: [70, 3, 9, 1_000],
        weights,
    };
    let corner = MeshData3d {
        positions: vec![Vec3Fx::ZERO; 3],
        indices: vec![0, 1, 2],
        ..MeshData3d::default()
    };
    let third = Fx::ratio(1, 3);
    let weights = vec![
        skin([most; 4]),
        skin([third, third, third, Fx::ZERO]),
        skin([Fx::ZERO, Fx(1), Fx::ZERO, Fx::ZERO]),
    ];
    let mesh = RiggedMesh3d::new(GeneratedMesh3d::new(corner).unwrap(), weights).unwrap();
    let found = skinned_corners(&mesh);
    for vertex in &found {
        let sum: u32 = vertex.weights.iter().map(|w| u32::from(*w)).sum();
        assert_eq!(sum, 65_535, "{vertex:?}");
    }
    // The places in the list 3, 9, 70, 1000.
    assert_eq!(found[0].joints, [2, 0, 1, 3]);
    assert!(
        found[0]
            .weights
            .iter()
            .all(|w| (16_383..=16_386).contains(w))
    );
    assert_eq!(found[1].weights, [21_845, 21_845, 21_845, 0]);
    assert_eq!(found[2].weights, [0, 65_535, 0, 0]);
}
