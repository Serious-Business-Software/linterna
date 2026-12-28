//! The passes that name, measure and outline what is in a 3D picture include the meshes that a game makes.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, GeneratedMesh3d, Material3d, MeshData3d, Pose3d, Primitive3d,
    Projection3d,
};
use game::render::Viewport;
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::CapturePass3d;
use render::readback::RgbaImage;
use render_core::mesh3d_gen::generate_primitive_mesh;

const SIZE: [u32; 2] = [128, 96];
const PASSES: [CapturePass3d; 4] = [
    CapturePass3d::Depth,
    CapturePass3d::WorldNormal,
    CapturePass3d::ObjectId,
    CapturePass3d::Wireframe,
];

fn vec3(v: [f32; 3]) -> Vec3Fx {
    let [x, y, z] = v.map(|n| Fx((n * 65536.0) as i32));
    Vec3Fx::new(x, y, z)
}

/// The engine's own box, as a game would make it.
fn box_data() -> MeshData3d {
    let own = generate_primitive_mesh(Primitive3d::Box);
    MeshData3d {
        positions: own.vertices.iter().map(|v| vec3(v.pos)).collect(),
        normals: own.vertices.iter().map(|v| vec3(v.normal)).collect(),
        indices: own.indices.iter().map(|&i| u32::from(i)).collect(),
        ..MeshData3d::default()
    }
}

/// Two cameras side by side that look at one box, the engine's own or a generated one.
fn scene(mesh: Option<GeneratedMesh3d>, double_sided: bool) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ONE,
        far: Fx::from_int(21),
    };
    for (i, x) in [-3, 4].into_iter().enumerate() {
        let eye = WorldPos3::from_units(Fx::from_int(x), Fx::from_int(2), Fx::from_int(5));
        let mut camera = Camera3d::look_at(eye, WorldPos3::ORIGIN, Vec3Fx::Y, projection);
        camera.viewport = Viewport {
            x: Fx::ratio(i as i32, 2),
            w: Fx::ratio(1, 2),
            ..Viewport::FULL
        };
        list.add_camera(camera);
    }
    let pose = Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(25)),
    };
    let scale = Vec3Fx::new(Fx::from_int(2), Fx::ONE, Fx::ratio(3, 2));
    let material = Material3d {
        double_sided,
        ..Material3d::pbr(Color::White)
    };
    let item = match mesh {
        None => DrawItem3d::Primitive {
            pose,
            scale,
            shape: Primitive3d::Box,
            material,
            cast_shadows: true,
        },
        Some(mesh) => DrawItem3d::GeneratedMesh {
            pose,
            scale,
            mesh,
            material,
            textures: None,
            cast_shadows: true,
        },
    };
    list.push(77, item);
    list
}

fn capture(cap: &mut Capturer, list: &DrawList3d, pass: CapturePass3d) -> RgbaImage {
    cap.capture_pass_3d(list, &DrawList::default(), SIZE, pass)
        .unwrap()
}

/// How many pixels are not those of an empty picture.
fn seen(image: &RgbaImage, empty: &RgbaImage) -> usize {
    let pairs = image
        .pixels
        .chunks_exact(4)
        .zip(empty.pixels.chunks_exact(4));
    pairs.filter(|(a, b)| a != b).count()
}

#[test]
fn a_mesh_is_in_every_pass_like_the_same_shape_of_the_engine() {
    let mut cap = Capturer::new().unwrap();
    let mesh = GeneratedMesh3d::new(box_data()).unwrap();
    for double_sided in [false, true] {
        let (own, made) = (
            scene(None, double_sided),
            scene(Some(mesh.clone()), double_sided),
        );
        let empty = scene(Some(GeneratedMesh3d::default()), double_sided);
        for pass in PASSES {
            let [own, made, empty] =
                [&own, &made, &empty].map(|list| capture(&mut cap, list, pass));
            assert!(seen(&made, &empty) > 200, "{pass:?}");
            if pass == CapturePass3d::WorldNormal {
                // A model's normals are packed into fewer bits.
                let pairs = own.pixels.iter().zip(&made.pixels);
                let most = pairs.map(|(a, b)| a.abs_diff(*b)).max();
                assert!(most <= Some(1), "{most:?}");
            } else {
                assert_eq!(seen(&made, &own), 0, "{pass:?}");
            }
        }
        let ids = cap.capture_ids_3d(&made, SIZE).unwrap().ids;
        let middle = 48 * 128 + 32;
        assert_eq!([ids[middle], ids[middle + 64]], [Some(77); 2]);
    }
}

/// Turned inside out, the near faces are missing from a one-sided mesh and there in a two-sided one.
#[test]
fn a_two_sided_mesh_is_measured_from_behind() {
    let mut cap = Capturer::new().unwrap();
    let mut data = box_data();
    data.indices.reverse();
    let mesh = GeneratedMesh3d::new(data).unwrap();
    let mut middle = |double_sided| {
        let list = scene(Some(mesh.clone()), double_sided);
        let depth = cap.capture_depth_3d(&list, SIZE).unwrap().depth_metres;
        depth[48 * 128 + 32]
    };
    let (far, near) = (middle(false), middle(true));
    assert!(near + 1.0 < far && far < 9.0, "{near} {far}");
}

#[test]
fn a_mesh_of_many_corners_has_an_id_and_edges() {
    let mut cap = Capturer::new().unwrap();
    let mut data = box_data();
    // Corners that no triangle uses push the box beyond what short indices reach.
    let unused = 70_000;
    let mut positions = vec![Vec3Fx::ZERO; unused];
    let mut normals = vec![Vec3Fx::Y; unused];
    positions.append(&mut data.positions);
    normals.append(&mut data.normals);
    let long = GeneratedMesh3d::new(MeshData3d {
        positions,
        normals,
        indices: data.indices.iter().map(|i| i + unused as u32).collect(),
        ..MeshData3d::default()
    })
    .unwrap();
    let short = GeneratedMesh3d::new(box_data()).unwrap();
    for pass in [CapturePass3d::ObjectId, CapturePass3d::Wireframe] {
        let [long, short] =
            [&long, &short].map(|mesh| capture(&mut cap, &scene(Some(mesh.clone()), false), pass));
        assert_eq!(seen(&long, &short), 0, "{pass:?}");
    }
}
