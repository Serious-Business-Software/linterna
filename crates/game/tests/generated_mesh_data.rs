//! Meshes made while a game runs: what is refused and how, what a mesh is equal to, and how it hashes and saves.

use fixed::{Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos3};
use game::d3::{GeneratedMesh3d, MeshData3d, MeshError3d};
use game::{Rgba, StateHasher};

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

/// Two triangles that share a side.
fn sheet() -> MeshData3d {
    MeshData3d {
        positions: vec![v(-1, 0, 3), v(4, 0, 3), v(4, 2, 3), v(-1, 2, 3)],
        normals: vec![Vec3Fx::Z; 4],
        colors: vec![Rgba::rgb(10, 20, 30); 4],
        uvs: vec![Vec2Fx::ZERO; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

fn refused(change: impl FnOnce(&mut MeshData3d)) -> String {
    let mut data = sheet();
    change(&mut data);
    GeneratedMesh3d::new(data).unwrap_err().to_string()
}

fn hash(mesh: &GeneratedMesh3d) -> String {
    let mut h = StateHasher::new();
    h.write(mesh);
    format!("{:?}", h.finish())
}

#[test]
fn bad_input_is_refused_and_the_message_says_where() {
    let found = [
        refused(|d| d.normals.truncate(3)),
        refused(|d| d.colors.push(Rgba::rgb(0, 0, 0))),
        refused(|d| d.uvs.truncate(1)),
        refused(|d| d.indices.truncate(5)),
        refused(|d| d.indices[4] = 4),
        refused(|d| d.indices[1] = u32::MAX),
        refused(|d| d.normals[2] = Vec3Fx::ZERO),
        refused(|d| d.positions.clear()),
    ];
    let wanted = [
        "3 normals for 4 positions: give one for each position, or none",
        "5 colors for 4 positions: give one for each position, or none",
        "1 uvs for 4 positions: give one for each position, or none",
        "5 indices: a triangle takes three, so their number has to divide by 3",
        "index 4 is 4, but there are 4 positions, counted from 0",
        "index 1 is 4294967295, but there are 4 positions, counted from 0",
        "normal 2 has no length",
        "4 normals for 0 positions: give one for each position, or none",
    ];
    assert_eq!(found, wanted);
}

#[test]
fn a_mesh_past_the_limits_is_refused_and_one_at_the_limit_is_not() {
    let most = GeneratedMesh3d::MAX_VERTICES;
    let points = |count| MeshData3d {
        positions: vec![Vec3Fx::ZERO; count],
        ..MeshData3d::default()
    };
    assert!(GeneratedMesh3d::new(points(most)).is_ok());
    let error = GeneratedMesh3d::new(points(most + 1)).unwrap_err();
    assert_eq!(
        error,
        MeshError3d::TooMany {
            what: "positions",
            count: most + 1,
            most
        }
    );
    assert_eq!(
        error.to_string(),
        "1048577 positions, and a mesh has at most 1048576: split it into several meshes"
    );
    let mut data = sheet();
    data.indices = vec![0; GeneratedMesh3d::MAX_INDICES + 3];
    let error = GeneratedMesh3d::new(data).unwrap_err().to_string();
    assert_eq!(
        error,
        "6291459 indices, and a mesh has at most 6291456: split it into several meshes"
    );
}

#[test]
fn a_mesh_knows_the_box_around_it() {
    let mesh = GeneratedMesh3d::new(sheet()).unwrap();
    assert_eq!(mesh.bounds(), Some([v(-1, 0, 3), v(4, 2, 3)]));
    assert_eq!(mesh.data(), &sheet());
    // A quarter turn about y takes x to -z and z to x.
    let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(90));
    let place = WorldPos3::ORIGIN.offset(v(10, 0, 0));
    let (middle, half) = mesh.box_at(place, turn, v(2, 1, 1)).expect("a box");
    let middle = WorldPos3::ORIGIN.delta_to(middle);
    let halves = |v: Vec3Fx| [v.x, v.y, v.z].map(|n| (n.0 + (1 << 14)) >> 15);
    assert_eq!([halves(middle), halves(half)], [[26, 2, -6], [0, 2, 10]]);
    let empty = GeneratedMesh3d::new(MeshData3d::default()).unwrap();
    assert_eq!(empty.bounds(), None);
    assert_eq!(empty.box_at(place, turn, Vec3Fx::ONE), None);
    assert_eq!(empty, GeneratedMesh3d::default());
}

#[test]
fn meshes_are_the_same_when_their_numbers_are() {
    let mesh = GeneratedMesh3d::new(sheet()).unwrap();
    let again = GeneratedMesh3d::new(sheet()).unwrap();
    assert_eq!(mesh, mesh.clone());
    assert_eq!(mesh, again);
    assert_eq!((mesh.id(), hash(&mesh)), (again.id(), hash(&again)));
    let changes: [fn(&mut MeshData3d); 6] = [
        |d| d.positions[3].x = Fx(1),
        |d| d.normals[0] = Vec3Fx::Y,
        |d| d.normals.clear(),
        |d| d.colors[1].a = 254,
        |d| d.uvs[2].y = Fx(-1),
        |d| d.indices.swap(0, 1),
    ];
    for change in changes {
        let mut data = sheet();
        change(&mut data);
        let other = GeneratedMesh3d::new(data).unwrap();
        assert_ne!(mesh, other);
        assert_ne!((mesh.id(), hash(&mesh)), (other.id(), hash(&other)));
    }
}

/// A replay recorded on one machine is checked on another, so this number may never change by itself.
#[test]
fn the_hash_is_the_same_on_every_machine() {
    let mesh = GeneratedMesh3d::new(sheet()).unwrap();
    assert_eq!(hash(&mesh), "StateHash { a: 1015521295, b: 3405052194 }");
}

#[test]
fn a_saved_mesh_loads_and_a_damaged_one_is_refused() {
    let mesh = GeneratedMesh3d::new(sheet()).unwrap();
    let text = serde_json::to_string(&mesh).unwrap();
    assert_eq!(
        serde_json::from_str::<GeneratedMesh3d>(&text).unwrap(),
        mesh
    );
    let damaged = text.replace("[0,1,2,0,2,3]", "[0,1,2,0,2,9]");
    assert_ne!(damaged, text);
    let error = serde_json::from_str::<GeneratedMesh3d>(&damaged).unwrap_err();
    assert!(
        error.to_string().contains("index 5 is 9"),
        "unexpected message: {error}"
    );
}
